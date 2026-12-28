//! Pieces that somebody pays for (Addendum AV): rebalancing pension funds, hedgers at the close, currencies pulled back to their
//! purchasing power, shelter currencies, calendar months. Each gives the daily result of one unit of risk.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, NaiveDate, Timelike};
use chrono_tz::America::New_York;

use crate::macro_book::{blend, month, riskmetrics, unit, Class, Costs, Day, Financing, Months, Plan, Prices, Question, Risk, Source, World, AS_REGISTERED, MARKETS, N};

/// Return over `days` calendar days of a ten-year bond bought at par, yields in % a year paid twice a year.
pub fn bond(y0: f64, y1: f64, days: f64) -> f64 {
    let (c, y) = (y0 / 200.0, y1 / 200.0);
    let v = (1.0 + y).powi(-20);
    let price = if y.abs() < 1e-9 { 20.0 * c + 1.0 } else { c * (1.0 - v) / y + v };
    price * (1.0 + y).powf(2.0 * days / 365.0) - 1.0
}

/// One trading day of a 60/40 fund that is rebalanced by band and by calendar (Harvey, Mazzoleni & Melone 2025, Appendix B).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    /// excess of shares over 60%, averaged over bands of 0, 0.1 … 2.5%
    pub threshold: f64,
    /// the same, rebalanced on the last business day of the month
    pub calendar: f64,
    /// ½(−threshold ÷ 1.5% + calendar bet)
    pub w: f64,
}

const TARGET: f64 = 0.6;
/// How much of `w` is usual: Table C.1 of the paper gives the threshold signal a daily deviation of 0.08/√252; the calendar bet is ±1 on
/// six days of 21. ½√((0.504%/1.5%)² + 6/21).
pub const USUAL_W: f64 = 0.32;

/// `r`: returns of shares and of the bond by trading day; `left[t]`: trading days left in the month after day t (0 on the last one).
pub fn drifts(r: &[(f64, f64)], left: &[usize]) -> Vec<Drift> {
    let next = |w: f64, (s, b): (f64, f64)| w * (1.0 + s) / (w * (1.0 + s) + (1.0 - w) * (1.0 + b));
    let mut band = [TARGET; 26];
    let mut cal = TARGET;
    let mut first_of_five = 0.0;
    let mut out = vec![Drift::default(); r.len()];
    for t in 0..r.len() {
        let mut d = Drift::default();
        for (k, w) in band.iter_mut().enumerate() {
            let moved = next(*w, r[t]);
            d.threshold += (moved - TARGET) / 26.0;
            // a fund that ends the day out of its band comes back at that close. The formula of Appendix B can be read as "the day after";
            // this reading is the one that gives the paper's own Table C.1 (persistence 0.60 against 0.61 there; 0.73 the other way)
            *w = if (moved - TARGET).abs() >= k as f64 / 1000.0 - 1e-12 { TARGET } else { moved };
        }
        let moved = next(cal, r[t]);
        d.calendar = moved - TARGET;
        cal = if left[t] == 0 { TARGET } else { moved };
        if left[t] == 4 {
            first_of_five = d.calendar;
        }
        let bet = if left[t] <= 4 {
            -sgn(d.calendar)
        } else if t > 0 && left[t - 1] == 0 {
            sgn(first_of_five)
        } else {
            0.0
        };
        d.w = 0.5 * (-d.threshold / 0.015 + bet);
        out[t] = d;
    }
    out
}

fn sgn(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x.signum()
    }
}

/// Trading days left in the month after each day; for the last month of the data, by weekday.
pub fn left_in_month(days: &[NaiveDate]) -> Vec<usize> {
    let mut out = vec![0; days.len()];
    let mut n = 0;
    if let Some(&last) = days.last() {
        n = last.iter_days().skip(1).take_while(|d| d.month() == last.month()).filter(|d| d.weekday().number_from_monday() < 6).count();
    }
    for t in (0..days.len()).rev() {
        if t + 1 < days.len() {
            n = if month(days[t]) == month(days[t + 1]) { n + 1 } else { 0 };
        }
        out[t] = n;
    }
    out
}

pub struct Funds {
    pub days: Vec<NaiveDate>,
    pub shares: Vec<f64>,
    pub bond: Vec<f64>,
    pub drift: Vec<Drift>,
    /// usual day of the S&P 500 known at each close
    pub vol: Vec<f64>,
    /// dollar short rate, % a year (0 until `financed` sets it)
    pub rate: Vec<f64>,
}

impl Funds {
    pub fn new(spx: &BTreeMap<NaiveDate, f64>, y10: &BTreeMap<NaiveDate, f64>, from: NaiveDate) -> Funds {
        let days: Vec<NaiveDate> = spx.range(from..).map(|x| *x.0).collect();
        let y = |d: NaiveDate| y10.range(..=d).next_back().map_or(f64::NAN, |x| *x.1);
        let mut r = vec![(0.0, 0.0)];
        for w in days.windows(2) {
            r.push((spx[&w[1]] / spx[&w[0]] - 1.0, bond(y(w[0]), y(w[1]), (w[1] - w[0]).num_days() as f64)));
        }
        let shares: Vec<f64> = r.iter().map(|x| x.0).collect();
        let mut s = shares.clone();
        s[0] = f64::NAN;
        Funds { drift: drifts(&r, &left_in_month(&days)), vol: riskmetrics(&s), rate: vec![0.0; days.len()], bond: r.iter().map(|x| x.1).collect(), shares, days }
    }

    /// The same signals on part of the days.
    pub fn within(&self, from: NaiveDate, to: NaiveDate) -> Funds {
        let r = self.days.partition_point(|d| *d < from)..self.days.partition_point(|d| *d <= to);
        Funds { days: self.days[r.clone()].to_vec(), shares: self.shares[r.clone()].to_vec(), bond: self.bond[r.clone()].to_vec(), drift: self.drift[r.clone()].to_vec(), vol: self.vol[r.clone()].to_vec(), rate: self.rate[r].to_vec() }
    }

    pub fn financed(mut self, rate: impl Fn(NaiveDate) -> f64) -> Funds {
        self.rate = self.days.iter().map(|d| rate(*d)).collect();
        self
    }

    /// The strategy as published: w × (shares − bond), no costs, no scaling.
    pub fn published(&self) -> Vec<(NaiveDate, f64)> {
        (1..self.days.len()).map(|t| (self.days[t], self.drift[t - 1].w * (self.shares[t] - self.bond[t]))).collect()
    }

    /// Shares only, at constant risk: position w ÷ 0.32 ÷ usual day, from close to close. `shift`: the signal of that many days before
    /// (going round), for the placebo. `price`: other returns than those of the closes (same days).
    pub fn paid(&self, c: &Costs, shift: usize, price: Option<&BTreeMap<NaiveDate, f64>>) -> Vec<Day> {
        let n = self.days.len();
        let mut held = 0.0;
        let mut out = vec![];
        for t in 1..n {
            if !self.vol[t - 1].is_finite() {
                continue;
            }
            let r = match price {
                None => self.shares[t],
                Some(p) => match p.get(&self.days[t]) {
                    Some(r) => *r,
                    None => continue,
                },
            };
            let want = self.drift[(t - 1 + n - shift) % n].w / USUAL_W / self.vol[t - 1];
            let cost = (want - held).abs() * MARKETS[0].cost * c.times;
            held = want;
            let fair = MARKETS[0].dividend - self.rate[t] / 100.0;
            let carry = match c.financing {
                Financing::Free => -(-held).max(0.0) * MARKETS[0].dividend,
                Financing::Fair => held * fair,
                Financing::Dealer(x) => held * fair - held.abs() * x,
            } / 252.0;
            out.push(Day { date: self.days[t], net: held * r + carry - cost, cost, carry, gross: held.abs(), turn: 2.0 * held.abs() * MARKETS[0].cost * c.times });
        }
        out
    }
}

/// Prices of a future at the minutes that matter (New York): 15:30, 16:00 and 16:10.
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    pub p1530: f64,
    pub p1600: f64,
    pub p1610: f64,
    /// what to take off a price of the joined series to get the contract's own
    pub offset: f64,
}

/// From a file of `q22 databento`: days on which the market was open until 16:00.
pub fn marks(path: &Path) -> Result<BTreeMap<NaiveDate, Marks>> {
    let f = std::fs::File::open(path).with_context(|| path.display().to_string())?;
    let mut out: BTreeMap<NaiveDate, Marks> = BTreeMap::new();
    for l in std::io::BufReader::with_capacity(1 << 20, f).lines().skip(1) {
        let l = l?;
        let Some((ts, rest)) = l.split_once(',') else { continue };
        let ts: i64 = ts.parse()?;
        // 15:30 to 16:20 in New York is 19:30 to 21:20 in UTC, summer and winter
        if !(70_200..76_800).contains(&(ts % 86_400)) {
            continue;
        }
        let t = DateTime::from_timestamp(ts, 0).context("time")?.with_timezone(&New_York);
        let m = t.hour() * 60 + t.minute();
        if !(m == 930 || m == 959 || (970..980).contains(&m)) {
            continue;
        }
        let v: Vec<&str> = rest.split(',').collect();
        let e = out.entry(t.date_naive()).or_default();
        match m {
            930 => e.p1530 = v[0].parse()?,
            959 => e.p1600 = v[3].parse()?,
            _ if e.p1610 == 0.0 => e.p1610 = v[0].parse()?,
            _ => {}
        }
        e.offset = v[6].parse()?;
    }
    out.retain(|_, m| m.p1530 > 0.0 && m.p1600 > 0.0);
    Ok(out)
}

/// Returns from 16:10 to 16:10 of the next day.
pub fn at_1610(m: &BTreeMap<NaiveDate, Marks>) -> BTreeMap<NaiveDate, f64> {
    let v: Vec<_> = m.iter().filter(|x| x.1.p1610 > 0.0).collect();
    v.windows(2).map(|w| (*w[1].0, (w[1].1.p1610 - w[0].1.p1610) / (w[0].1.p1610 - w[0].1.offset))).collect()
}

pub struct Close {
    pub days: Vec<NaiveDate>,
    /// move from yesterday's 16:00 to 15:30, in usual days
    pub z: Vec<f64>,
    /// the last half-hour
    pub last: Vec<f64>,
    /// its usual size, known the day before
    pub vol: Vec<f64>,
}

impl Close {
    pub fn new(m: &BTreeMap<NaiveDate, Marks>) -> Close {
        let v: Vec<(NaiveDate, Marks)> = m.iter().map(|x| (*x.0, *x.1)).collect();
        let mut day = vec![f64::NAN];
        let mut to1530 = vec![f64::NAN];
        for w in v.windows(2) {
            let base = w[0].1.p1600 - w[0].1.offset;
            day.push((w[1].1.p1600 - w[0].1.p1600) / base);
            to1530.push((w[1].1.p1530 - w[0].1.p1600) / base);
        }
        let last: Vec<f64> = v.iter().map(|x| (x.1.p1600 - x.1.p1530) / (x.1.p1530 - x.1.offset)).collect();
        let (dv, lv) = (riskmetrics(&day), riskmetrics(&last));
        let before = |s: &[f64], t: usize| if t == 0 { f64::NAN } else { s[t - 1] };
        Close { z: (0..v.len()).map(|t| to1530[t] / before(&dv, t)).collect(), vol: (0..v.len()).map(|t| before(&lv, t)).collect(), days: v.iter().map(|x| x.0).collect(), last }
    }

    /// The same signals on part of the days.
    pub fn within(&self, from: NaiveDate, to: NaiveDate) -> Close {
        let r = self.days.partition_point(|d| *d < from)..self.days.partition_point(|d| *d <= to);
        Close { days: self.days[r.clone()].to_vec(), z: self.z[r.clone()].to_vec(), last: self.last[r.clone()].to_vec(), vol: self.vol[r].to_vec() }
    }

    /// Follows the day's move over the last half-hour. `cost` one way. `signs`: its side only, not its size.
    pub fn paid(&self, cost: f64, shift: usize, signs: bool) -> BTreeMap<NaiveDate, (f64, f64)> {
        let ok: Vec<usize> = (0..self.days.len()).filter(|&t| self.z[t].is_finite() && self.vol[t].is_finite()).collect();
        let n = ok.len();
        (0..n).map(|k| {
            let (t, s) = (ok[k], ok[(k + n - shift) % n]);
            let a = if signs { sgn(self.z[s]) } else { self.z[s].clamp(-2.0, 2.0) } / self.vol[t];
            (self.days[t], (a * self.last[t] - 2.0 * a.abs() * cost, 2.0 * a.abs() * cost))
        }).collect()
    }
}

/// Both indices, half each. Nothing is held at the close.
pub fn hedgers(a: &Close, b: &Close, cost: f64, shift: usize, signs: bool) -> Vec<Day> {
    let (a, b) = (a.paid(cost, shift, signs), b.paid(cost, shift, signs));
    a.iter().filter_map(|(d, x)| b.get(d).map(|y| Day { date: *d, net: (x.0 + y.0) / 2.0, cost: (x.1 + y.1) / 2.0, ..Default::default() })).collect()
}

/// Ranks among the open markets of a class; `dollar`: the dollar takes part, with this value.
fn ranked(v: Vec<(usize, f64)>, dollar: Option<f64>) -> Vec<(usize, f64)> {
    let mut o = v;
    if let Some(x) = dollar {
        o.push((usize::MAX, x));
    }
    let n = o.len();
    if n < 3 {
        return vec![];
    }
    o.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mean = (n - 1) as f64 / 2.0;
    let sd = ((0..n).map(|k| (k as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    o.iter().enumerate().filter(|x| x.1.0 != usize::MAX).map(|(k, x)| (x.0, (k as f64 - mean) / sd)).collect()
}

fn position(w: &World, e: usize, v: &[(usize, f64)]) -> Option<Risk> {
    let mut a = [0.0; N];
    for (i, x) in v {
        a[*i] = *x;
    }
    unit(&a, &w.corr[e])
}

fn open_of(w: &World, e: usize, c: Class) -> Vec<usize> {
    let open = w.open(e, &AS_REGISTERED);
    (0..N).filter(|&i| open[i] && MARKETS[i].class == c).collect()
}

/// Questions of one source in one class, as in Addendum AU.
pub fn asked(w: &World, source: Source, class: Class) -> Vec<Option<Risk>> {
    asked_at(w, source, class, |e| Some(e))
}

/// The same with the answers of another month end, `from(e)`, for the placebo.
pub fn asked_at(w: &World, source: Source, class: Class, from: impl Fn(usize) -> Option<usize>) -> Vec<Option<Risk>> {
    let plan = Plan { coins: class == Class::Coin, shift: 0 };
    (0..w.ends.len()).map(|e| {
        let open = w.open(e, &plan);
        let parts: Vec<Option<Risk>> = w.asked[from(e)?].iter().filter(|q: &&Question| q.source == source && q.class == class).map(|q| w.answer(q, e, &open)).collect();
        blend(&parts, &w.corr[e])
    }).collect()
}

/// Positions of several pieces added market by market, over the square root of their number.
pub fn netted(pieces: &[&[Option<Risk>]]) -> Vec<Option<Risk>> {
    let k = 1.0 / (pieces.len() as f64).sqrt();
    (0..pieces[0].len()).map(|e| {
        let mut a = [0.0; N];
        let mut any = false;
        for x in pieces.iter().filter_map(|p| p[e].as_ref()) {
            any = true;
            (0..N).for_each(|i| a[i] += k * x[i]);
        }
        any.then_some(a)
    }).collect()
}

/// Five-year fall of the real exchange rate: cheap currencies high (Asness, Moskowitz & Pedersen 2013).
pub fn value(w: &World, fx: &Prices) -> Vec<Option<Risk>> {
    let monthly: BTreeMap<&str, BTreeMap<usize, f64>> = fx.iter().map(|(k, s)| (k.as_str(), s.iter().map(|(d, p)| (month(*d), *p)).collect())).collect();
    let prices = |cpi: &Months, c: usize, m: usize| -> Option<f64> {
        // five one-year changes, the last one known two months later
        (0..5).map(|k| { let m = m - 12 * k; (m - 4..=m - 2).rev().find_map(|j| cpi.at(j, c)).map(|x| (1.0 + x / 100.0).ln()) }).sum()
    };
    (0..w.ends.len()).map(|e| {
        let m = w.ends[e].0;
        let us = prices(&w.eco.cpi, 0, m)?;
        let v: Vec<(usize, f64)> = open_of(w, e, Class::Currency).into_iter().filter_map(|i| {
            let s = monthly.get(&MARKETS[i].name[..3])?;
            let old: Vec<f64> = (m - 66..=m - 54).filter_map(|k| s.get(&k).copied()).collect();
            let now = s.range(..=m).next_back()?.1;
            (old.len() == 13).then(|| Some((i, (old.iter().sum::<f64>() / 13.0 / now).ln() - (prices(&w.eco.cpi, MARKETS[i].country, m)? - us))))?
        }).collect();
        position(w, e, &ranked(v, Some(0.0)))
    }).collect()
}

/// Lowest three-month rate long, highest short.
pub fn shelter(w: &World) -> Vec<Option<Risk>> {
    (0..w.ends.len()).map(|e| {
        let m = w.ends[e].0;
        let v = open_of(w, e, Class::Currency).into_iter().map(|i| (i, -w.eco.short_rate(MARKETS[i].country, m))).collect();
        position(w, e, &ranked(v, Some(-w.eco.short_rate(0, m))))
    }).collect()
}

/// Average change of each market in the coming calendar month over the last twenty years, at least ten.
pub fn season(w: &World) -> Vec<Option<Risk>> {
    // change over each month, by month end
    let change = |i: usize, e: usize| -> Option<f64> {
        let (a, b) = (w.px[i][w.ends[e.checked_sub(1)?].1], w.px[i][w.ends[e].1]);
        (a.is_finite() && b.is_finite()).then(|| (b / a).ln())
    };
    (0..w.ends.len()).map(|e| {
        let parts = [Class::Shares, Class::Currency, Class::Commodity].map(|c| {
            let v: Vec<(usize, f64)> = open_of(w, e, c).into_iter().filter_map(|i| {
                let past: Vec<f64> = (1..=20).filter_map(|k| change(i, (e + 1).checked_sub(12 * k)?)).collect();
                (past.len() >= 10).then(|| (i, past.iter().sum::<f64>() / past.len() as f64))
            }).collect();
            position(w, e, &ranked(v, (c == Class::Currency).then_some(0.0)))
        });
        blend(&parts, &w.corr[e])
    }).collect()
}

/// Results of the pieces day by day, one unit each, over the square root of their number. A piece without a result that day adds nothing.
pub fn book(days: &[NaiveDate], pieces: &[&[Day]]) -> Vec<Day> {
    let k = 1.0 / (pieces.len() as f64).sqrt();
    let maps: Vec<BTreeMap<NaiveDate, &Day>> = pieces.iter().map(|p| p.iter().map(|d| (d.date, d)).collect()).collect();
    days.iter().map(|d| {
        let mut o = Day { date: *d, ..Default::default() };
        for x in maps.iter().filter_map(|m| m.get(d)) {
            o.net += k * x.net;
            o.cost += k * x.cost;
            o.carry += k * x.carry;
            o.gross += k * x.gross;
            o.turn += k * x.turn;
        }
        o
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macro_book::{Economy, COSTS};

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn bonds() {
        // unchanged yield: a day of interest
        assert!((bond(4.0, 4.0, 365.0) - (1.02f64.powi(2) - 1.0)).abs() < 1e-12);
        // a rise of 0.1 point costs about eight times that
        assert!((bond(4.0, 4.1, 0.0) + 0.00813).abs() < 5e-5, "{}", bond(4.0, 4.1, 0.0));
    }

    #[test]
    fn the_papers_example() {
        // shares +10%, bond unchanged: the weight goes to 66/106, for every fund
        let d = drifts(&[(0.0, 0.0), (0.1, 0.0), (0.0, 0.0), (0.0, 0.0)], &[9, 8, 7, 6]);
        let over = 0.66 / 1.06 - 0.6;
        assert!((d[1].threshold - over).abs() < 1e-12 && (d[1].calendar - over).abs() < 1e-12 && (over - 0.0226).abs() < 1e-4);
        assert!((d[1].w + 0.5 * over / 0.015).abs() < 1e-12);
        // funds with a band up to 2.2% came back at that close; the three others still have too many shares
        assert!((d[2].threshold * 26.0 / over - 3.0).abs() < 1e-9 && d[3].threshold == d[2].threshold, "{}", d[2].threshold * 26.0 / over);
        // the calendar fund keeps its excess until the month ends
        assert!((d[3].calendar - over).abs() < 1e-12 && d[3].w > d[1].w);
    }

    #[test]
    fn the_calendar_bet() {
        // shares rise 2% early in the month: sold on the last five days, bought back on the first of the next
        let mut r = vec![(0.0, 0.0); 14];
        r[1] = (0.02, 0.0);
        let left = [7, 6, 5, 4, 3, 2, 1, 0, 8, 7, 6, 5, 4, 3];
        let d = drifts(&r, &left);
        let bet: Vec<f64> = d.iter().map(|x| 2.0 * x.w + x.threshold / 0.015).collect();
        let want = [0.0, 0.0, 0.0, -1.0, -1.0, -1.0, -1.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!(bet.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{bet:?}");
        assert_eq!(left_in_month(&[day(2026, 11, 27), day(2026, 11, 30), day(2026, 12, 1), day(2026, 12, 24)]), [1, 0, 1 + 5, 5]);
    }

    #[test]
    fn hedgers_follow_the_day() {
        let mut m = BTreeMap::new();
        let mut p = 100.0;
        for k in 0..200 {
            let up = if k % 2 == 0 { 1.0 } else { -1.0 };
            let a = p + up;
            // the last half-hour goes the way of the day, by a tenth
            m.insert(day(2020, 1, 1) + chrono::Duration::days(k), Marks { p1530: a, p1600: a + 0.1 * up, p1610: a, offset: 0.0 });
            p = a + 0.1 * up;
        }
        let c = Close::new(&m);
        let v = hedgers(&c, &c, 0.0, 0, false);
        assert!(v.len() == 200 - 61 && v.iter().all(|d| d.net > 0.7 && d.net < 1.2), "{} {:?}", v.len(), v[0]);
        // tomorrow's close does not change today's position
        let mut m2 = m.clone();
        m2.values_mut().last().unwrap().p1600 = 500.0;
        let v2 = hedgers(&Close::new(&m2), &Close::new(&m2), 0.0, 0, false);
        assert!(v[..v.len() - 1].iter().zip(&v2).all(|(a, b)| a.net == b.net));
    }

    #[test]
    fn signals_of_another_day_go_round() {
        let spx: BTreeMap<NaiveDate, f64> = (0..400).map(|k| (day(2020, 1, 1) + chrono::Duration::days(k), 100.0 + (k % 7) as f64)).collect();
        let y: BTreeMap<NaiveDate, f64> = spx.keys().map(|d| (*d, 4.0)).collect();
        let f = Funds::new(&spx, &y, day(2020, 1, 1));
        let a = f.paid(&COSTS, 0, None);
        assert_eq!(a.iter().map(|d| d.net).collect::<Vec<_>>(), f.paid(&COSTS, f.days.len(), None).iter().map(|d| d.net).collect::<Vec<_>>());
        assert!(f.paid(&COSTS, 100, None).iter().zip(&a).any(|(x, y)| x.net != y.net));
        let b = book(&[day(2020, 6, 1), day(1999, 1, 1)], &[&a, &a, &a, &a]);
        let x = a.iter().find(|d| d.date == day(2020, 6, 1)).unwrap();
        assert!((b[0].net - 2.0 * x.net).abs() < 1e-12 && b[1].net == 0.0);
        let _ = Economy::default();
        // interest: a rate equal to the dividend costs nothing, a higher one is paid on what is held
        let fair = Costs { times: 1.0, financing: Financing::Fair };
        let (even, dear) = (f.within(day(2020, 1, 1), day(2020, 12, 31)).financed(|_| 3.0).paid(&fair, 0, None), f.within(day(2020, 1, 1), day(2020, 12, 31)).financed(|_| 5.0).paid(&fair, 0, None));
        assert!(even.iter().all(|d| d.carry.abs() < 1e-12) && dear.iter().zip(&even).all(|(x, y)| (x.net - y.net).abs() <= x.gross * 0.02 / 252.0 + 1e-12));
    }

    #[test]
    fn opposite_pieces_cancel() {
        let mut a = [0.0; N];
        a[0] = 1.0;
        a[6] = 0.5;
        let b = a.map(|x| -x);
        let n = netted(&[&[Some(a), None, Some(a)], &[Some(b), None, None]]);
        assert!(n[0].unwrap().iter().all(|x| *x == 0.0) && n[1].is_none());
        assert!((n[2].unwrap()[0] - 0.5f64.sqrt()).abs() < 1e-12);
    }
}
