//! Forex by the clock (Addendum AZ): the dollar rises into the fixings of Tokyo, of the ECB and of London and falls after them
//! (Krohn, Mueller & Whelan 2024, https://doi.org/10.1111/jofi.13306 ; Breedon & Ranaldo 2013). Nothing is held at night or over a
//! weekend.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate, TimeZone, Weekday};
use chrono_tz::{America::New_York, Asia, Australia, Europe};

use crate::ftmo::Session;

/// Five-minute prices of one pair (`q22 fetch-fixings`): first bid and ask, lowest and highest middle, last bid and ask.
#[derive(Default, Clone)]
pub struct Series {
    pub t: Vec<i64>,
    pub v: Vec<[f64; 6]>,
}

pub const STEP: i64 = 300;

impl Series {
    pub fn load(p: &Path) -> Result<Series> {
        let mut s = Series::default();
        for l in std::fs::read_to_string(p).with_context(|| format!("{} (run `q22 fetch-fixings`)", p.display()))?.lines().skip(1) {
            let mut f = l.split(',');
            let t: i64 = f.next().context("empty line")?.parse()?;
            let mut v = [0.0; 6];
            for x in &mut v {
                *x = f.next().context("short line")?.parse()?;
            }
            anyhow::ensure!(s.t.last().is_none_or(|x| *x < t), "times must rise");
            s.t.push(t);
            s.v.push(v);
        }
        Ok(s)
    }
    /// Steps that start in `from..to`.
    pub fn between(&self, from: i64, to: i64) -> Series {
        let (a, b) = (self.t.partition_point(|x| *x < from), self.t.partition_point(|x| *x < to));
        Series { t: self.t[a..b].to_vec(), v: self.v[a..b].to_vec() }
    }
    /// These steps, then those of `later`, which start after them.
    pub fn then(mut self, later: Series) -> Series {
        let n = later.t.partition_point(|x| self.t.last().is_some_and(|l| x <= l));
        self.t.extend(&later.t[n..]);
        self.v.extend(&later.v[n..]);
        self
    }
    /// Middle of bid and ask, and spread, at `ts`: the first price of the five minutes that start then; failing that the last one of the
    /// ten minutes before, then the first of the ten minutes after.
    pub fn at(&self, ts: i64) -> Option<(f64, f64)> {
        let i = self.t.partition_point(|x| *x < ts);
        let first = |i: usize| ((self.v[i][0] + self.v[i][1]) / 2.0, self.v[i][1] - self.v[i][0]);
        if self.t.get(i) == Some(&ts) {
            return Some(first(i));
        }
        if i > 0 && ts - self.t[i - 1] <= 2 * STEP {
            return Some(((self.v[i - 1][4] + self.v[i - 1][5]) / 2.0, self.v[i - 1][5] - self.v[i - 1][4]));
        }
        (self.t.get(i).is_some_and(|t| t - ts <= 2 * STEP)).then(|| first(i))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum City {
    /// also Paris and Prague
    Frankfurt,
    London,
    NewYork,
    Tokyo,
    Sydney,
}

/// An hour on the wall of a city; `eve`: the evening before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hour {
    pub city: City,
    pub h: u32,
    pub m: u32,
    pub eve: bool,
}
pub const fn at(city: City, h: u32, m: u32) -> Hour {
    Hour { city, h, m, eve: false }
}

impl Hour {
    /// Second of this hour on day `d`, summer time followed.
    pub fn on(&self, d: NaiveDate) -> i64 {
        let d = if self.eve { d.pred_opt().unwrap() } else { d };
        let zone = match self.city {
            City::Frankfurt => Europe::Berlin,
            City::London => Europe::London,
            City::NewYork => New_York,
            City::Tokyo => Asia::Tokyo,
            City::Sydney => Australia::Sydney,
        };
        zone.from_local_datetime(&d.and_hms_opt(self.h, self.m, 0).unwrap()).earliest().expect("no clock change at these hours").timestamp()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub name: &'static str,
    /// index of the pair
    pub pair: usize,
    /// +1 buys the pair, −1 sells it
    pub side: f64,
    pub from: Hour,
    pub to: Hour,
}

use City::*;
/// Banks take the rate at 9:55 and publish it at 10:00.
const TOKYO_FIX: Hour = at(Tokyo, 9, 55);
const LONDON_FIX: Hour = at(London, 16, 0);
const ECB: Hour = at(Frankfurt, 14, 10);
const CLOSE: Hour = at(NewYork, 16, 45);

/// The timetable of the authors' Table 6, at hours that FTMO's rules allow. Pairs: 0 EUR/USD, 1 GBP/USD, 2 USD/JPY.
pub const TIMETABLE: [Trade; 6] = [
    Trade { name: "J1 buy USD/JPY until the Tokyo fixing", pair: 2, side: 1.0, from: at(Frankfurt, 0, 5), to: TOKYO_FIX },
    Trade { name: "J2 sell USD/JPY until Europe opens", pair: 2, side: -1.0, from: TOKYO_FIX, to: at(Frankfurt, 8, 0) },
    Trade { name: "E1 sell EUR/USD until the ECB fixing", pair: 0, side: -1.0, from: at(Frankfurt, 8, 5), to: ECB },
    Trade { name: "E2 buy EUR/USD until New York closes", pair: 0, side: 1.0, from: ECB, to: CLOSE },
    Trade { name: "G1 sell GBP/USD until the London fixing", pair: 1, side: -1.0, from: at(Frankfurt, 8, 5), to: LONDON_FIX },
    Trade { name: "G2 buy GBP/USD until New York closes", pair: 1, side: 1.0, from: LONDON_FIX, to: CLOSE },
];

/// The same at the paper's own hours.
pub fn paper() -> Vec<Trade> {
    let eve = Hour { eve: true, ..at(NewYork, 17, 0) };
    let (open, ecb, close) = (at(NewYork, 2, 0), at(Frankfurt, 14, 15), at(NewYork, 17, 0));
    let tokyo = at(Tokyo, 10, 0);
    let hours = [(eve, tokyo), (tokyo, open), (open, ecb), (ecb, close), (open, LONDON_FIX), (LONDON_FIX, close)];
    TIMETABLE.iter().zip(hours).map(|(t, (from, to))| Trade { from, to, ..*t }).collect()
}

/// The authors' portfolio of currencies against the dollar: sold into each fixing, bought after it. `foreign[p]`: +1 when the pair is
/// written "currency/dollar", −1 for "dollar/currency".
pub fn against_the_dollar(foreign: &[f64]) -> Vec<Trade> {
    let windows = [("into Tokyo", -1.0, at(Frankfurt, 0, 5), TOKYO_FIX), ("after Tokyo", 1.0, TOKYO_FIX, at(Frankfurt, 8, 0)), ("into the ECB", -1.0, at(Frankfurt, 8, 5), ECB), ("after London", 1.0, LONDON_FIX, CLOSE)];
    windows.iter().flat_map(|&(name, side, from, to)| foreign.iter().enumerate().map(move |(pair, f)| Trade { name, pair, side: side * f, from, to })).collect()
}

/// One trade of one day.
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub from: i64,
    pub to: i64,
    /// middle price in and out
    pub p: [f64; 2],
    /// spread in and out, in price
    pub spread: [f64; 2],
    /// result before costs, a share of the amount traded
    pub r: f64,
}

/// Mondays to Fridays.
pub fn weekdays(from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    from.iter_days().take_while(|d| *d <= to).filter(|d| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)).collect()
}

/// Every trade of the table on every day, all hours moved by `shift` seconds; `None` without a price at one end.
pub fn legs(s: &[Series], table: &[Trade], days: &[NaiveDate], shift: i64) -> Vec<Vec<Option<Leg>>> {
    days.iter()
        .map(|&d| {
            table
                .iter()
                .map(|t| {
                    let (from, to) = (t.from.on(d) + shift, t.to.on(d) + shift);
                    let ((a, sa), (b, sb)) = (s[t.pair].at(from)?, s[t.pair].at(to)?);
                    Some(Leg { from, to, p: [a, b], spread: [sa, sb], r: t.side * (b / a - 1.0) })
                })
                .collect()
        })
        .collect()
}

/// Volatility of past days: average of the squares of the first sixty, then RiskMetrics.
#[derive(Clone, Copy)]
pub(crate) struct Usual {
    lambda: f64,
    n: u32,
    v: f64,
}
const FIRST: u32 = 60;
impl Usual {
    pub(crate) const fn new(lambda: f64) -> Usual {
        Usual { lambda, n: 0, v: 0.0 }
    }
    pub(crate) fn add(&mut self, r: f64) {
        self.n += 1;
        self.v = if self.n <= FIRST { self.v + (r * r - self.v) / self.n as f64 } else { self.lambda * self.v + (1.0 - self.lambda) * r * r };
    }
    pub(crate) fn get(&self) -> Option<f64> {
        (self.n >= FIRST && self.v > 0.0).then(|| self.v.sqrt())
    }
}

/// Amount of each trade for a day of one unit of risk, known before the day: the same risk in each, then divided by the usual size of the
/// whole day. `None` until sixty and sixty days are known.
pub fn sizes(l: &[Vec<Option<Leg>>]) -> Vec<Option<Vec<f64>>> {
    let mut each = vec![Usual::new(0.94); l.first().map_or(0, |x| x.len())];
    let mut whole = Usual::new(0.97);
    l.iter()
        .map(|day| {
            let w: Option<Vec<f64>> = each.iter().map(|u| u.get().map(|s| 1.0 / s)).collect();
            let out = w.as_ref().zip(whole.get()).map(|(w, s)| w.iter().map(|x| x / s).collect());
            if day.iter().any(|x| x.is_some()) {
                if let Some(w) = &w {
                    whole.add(w.iter().zip(day).map(|(w, x)| w * x.map_or(0.0, |x| x.r)).sum());
                }
            }
            for (u, x) in each.iter_mut().zip(day) {
                if let Some(x) = x {
                    u.add(x.r);
                }
            }
            out
        })
        .collect()
}

/// What one side of a trade costs, as a share of its amount.
#[derive(Clone, Copy, Debug, Default)]
pub struct Side {
    /// $ per 100,000 of the pair's first currency
    pub commission: f64,
    /// half of the spread and the slippage, in price
    pub price: f64,
}
impl Side {
    /// `dollar_first`: the pair is written "dollar/currency".
    pub fn of(&self, p: f64, dollar_first: bool) -> f64 {
        self.commission / 1e5 / if dollar_first { 1.0 } else { p } + self.price / p
    }
}

/// Costs of a leg, in and out.
pub fn costs(l: &Leg, c: [Side; 2], dollar_first: bool) -> [f64; 2] {
    [c[0].of(l.p[0], dollar_first), c[1].of(l.p[1], dollar_first)]
}

/// The days of the book as an account sees them. `cost(trade, leg)`: in and out. Days without any trade are left out.
pub fn sessions(s: &[Series], table: &[Trade], days: &[NaiveDate], l: &[Vec<Option<Leg>>], w: &[Option<Vec<f64>>], cost: impl Fn(usize, &Leg) -> [f64; 2]) -> Vec<(NaiveDate, Session)> {
    let mut out = vec![];
    for ((&d, day), w) in days.iter().zip(l).zip(w) {
        let Some(w) = w else { continue };
        // (amount, side, leg, costs, position in the series, last price)
        let mut v: Vec<(f64, f64, Leg, [f64; 2], usize, usize, f64)> = day.iter().enumerate().filter_map(|(i, x)| x.map(|x| (w[i], table[i].side, x, cost(i, &x), table[i].pair, s[table[i].pair].t.partition_point(|t| *t < x.from), x.p[0]))).collect();
        if v.is_empty() {
            continue;
        }
        let mut o = Session::default();
        let mut closed = 0.0;
        let (first, last) = (v.iter().map(|x| x.2.from).min().unwrap(), v.iter().map(|x| x.2.to).max().unwrap());
        let mut ts = first;
        while ts <= last {
            // trades that end now are closed first
            for x in v.iter().filter(|x| x.2.to == ts) {
                closed += x.0 * (x.2.r - x.3[0] - x.3[1]);
            }
            o.peak = o.peak.max(closed);
            let (mut now, mut worst, mut leave) = (closed, closed, 0.0);
            for x in v.iter_mut().filter(|x| x.2.from <= ts && ts < x.2.to) {
                let q = &s[x.4];
                let (mut bad, mut open) = (x.6, x.6);
                if q.t.get(x.5) == Some(&ts) {
                    let p = q.v[x.5];
                    open = (p[0] + p[1]) / 2.0;
                    bad = if x.1 > 0.0 { p[2] } else { p[3] };
                    x.6 = (p[4] + p[5]) / 2.0;
                    x.5 += 1;
                }
                let fees = x.3[0] + x.3[1];
                now += x.0 * (x.1 * (open / x.2.p[0] - 1.0) - fees);
                worst += x.0 * (x.1 * (bad / x.2.p[0] - 1.0) - fees);
                leave += x.0 * x.3[1];
            }
            if worst < o.low {
                (o.low, o.out) = (worst, leave);
            }
            o.jump = o.jump.max(now - worst);
            ts += STEP;
        }
        o.net = closed;
        o.low = o.low.min(closed);
        out.push((d, o));
    }
    out
}

/// Middle value.
pub fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }
    fn utc(d: NaiveDate, h: u32, m: u32) -> i64 {
        d.and_hms_opt(h, m, 0).unwrap().and_utc().timestamp()
    }

    #[test]
    fn clocks_of_four_cities() {
        // winter, summer, and the two weeks of March when New York has changed its clocks and Europe has not
        let (w, s, m) = (day(2026, 1, 14), day(2026, 7, 14), day(2026, 3, 17));
        for (d, ecb, london, close, tokyo) in [(w, (13, 10), (16, 0), (21, 45), (0, 55)), (s, (12, 10), (15, 0), (20, 45), (0, 55)), (m, (13, 10), (16, 0), (20, 45), (0, 55))] {
            assert_eq!(ECB.on(d), utc(d, ecb.0, ecb.1));
            assert_eq!(LONDON_FIX.on(d), utc(d, london.0, london.1));
            assert_eq!(CLOSE.on(d), utc(d, close.0, close.1));
            assert_eq!(TOKYO_FIX.on(d), utc(d, tokyo.0, tokyo.1));
        }
        // the day starts at 00:05 in Frankfurt, the evening before in UTC
        assert_eq!(TIMETABLE[0].from.on(s), utc(day(2026, 7, 13), 22, 5));
        assert_eq!(paper()[0].from.on(w), utc(day(2026, 1, 13), 22, 0));
        // one trade follows the other, and all lie inside one day of Frankfurt except in those weeks, where they still do
        for d in [w, s, m, day(2026, 10, 28)] {
            assert!(TIMETABLE[0].to.on(d) == TIMETABLE[1].from.on(d) && TIMETABLE[1].to.on(d) < TIMETABLE[2].from.on(d));
            assert!(TIMETABLE.iter().all(|t| t.from.on(d) < t.to.on(d) && t.from.on(d) >= at(Frankfurt, 0, 0).on(d) && t.to.on(d) < at(Frankfurt, 0, 0).on(d.succ_opt().unwrap())));
        }
        assert_eq!(weekdays(day(2026, 7, 10), day(2026, 7, 14)).len(), 3);
    }

    fn flat(from: i64, n: usize, p: f64) -> Series {
        Series { t: (0..n as i64).map(|i| from + i * STEP).collect(), v: vec![[p - 0.0001, p + 0.0001, p, p, p - 0.0001, p + 0.0001]; n] }
    }

    #[test]
    fn a_price_at_an_hour() {
        let mut s = flat(0, 10, 1.0);
        s.v[4] = [1.1, 1.2, 1.0, 1.3, 1.24, 1.26];
        assert!((s.at(1200).unwrap().0 - 1.15).abs() < 1e-12 && (s.at(1200).unwrap().1 - 0.1).abs() < 1e-12);
        // step 5 missing: the last price of step 4
        s.t.remove(5);
        s.v.remove(5);
        assert!((s.at(1500).unwrap().0 - 1.25).abs() < 1e-12);
        assert!(s.at(10 * 300 + 700).is_none() && s.at(-500).is_some() && s.at(-700).is_none());
        let j = flat(0, 3, 1.0).then(flat(600, 3, 2.0));
        assert_eq!((j.t.len(), j.v[2][2], j.v[3][2]), (5, 1.0, 2.0));
        assert_eq!(j.between(300, 900).t, vec![300, 600]);
    }

    #[test]
    fn sizes_use_only_the_past() {
        let leg = |r: f64| Some(Leg { from: 0, to: 300, p: [1.0; 2], spread: [0.0; 2], r });
        let mut l: Vec<Vec<Option<Leg>>> = (0..200).map(|i| vec![leg(if i % 2 == 0 { 0.01 } else { -0.01 }), leg(if i % 4 < 2 { 0.002 } else { -0.002 })]).collect();
        let a = sizes(&l);
        assert!(a[119].is_none() && a[120].is_some());
        let w = a[150].as_ref().unwrap();
        // the same risk in both; a usual day (two independent trades of one unit, over √2) is 1
        assert!((w[0] * 0.01 - w[1] * 0.002).abs() < 1e-9 && (w[0] * 0.01 - 1.0 / 2f64.sqrt()).abs() < 0.05, "{w:?}");
        l[150][0] = leg(5.0);
        let b = sizes(&l);
        assert_eq!(a[150], b[150]);
        assert_ne!(a[151], b[151]);
    }

    #[test]
    fn the_day_of_an_account() {
        // buys at 1.00 for four steps, then sells for two; one unit each, 0.1% a side
        let d = day(2026, 1, 14);
        let start = utc(d, 9, 0);
        let mut s = flat(start, 20, 1.0);
        let set = |s: &mut Series, i: usize, open: f64, low: f64, high: f64, end: f64| s.v[i] = [open, open, low, high, end, end];
        set(&mut s, 0, 1.0, 0.99, 1.0, 0.995);
        set(&mut s, 1, 0.995, 0.97, 1.0, 1.0);
        set(&mut s, 2, 1.0, 1.0, 1.02, 1.02);
        set(&mut s, 3, 1.02, 1.02, 1.03, 1.03);
        set(&mut s, 4, 1.03, 1.03, 1.04, 1.03);
        set(&mut s, 5, 1.03, 1.0, 1.03, 1.0);
        set(&mut s, 6, 1.0, 1.0, 1.0, 1.0);
        let h = |m: u32| at(London, 9, m);
        let table = [Trade { name: "", pair: 0, side: 1.0, from: h(0), to: h(20) }, Trade { name: "", pair: 0, side: -1.0, from: h(20), to: h(30) }];
        let s = [s];
        let l = legs(&s, &table, &[d], 0);
        assert!((l[0][0].unwrap().r - 0.03).abs() < 1e-12 && (l[0][1].unwrap().r - (1.0 - 1.0 / 1.03)).abs() < 1e-12);
        let v = sessions(&s, &table, &[d], &l, &[Some(vec![1.0, 1.0])], |_, _| [0.001; 2]);
        let o = v[0].1;
        assert!((o.low - (-0.03 - 0.002)).abs() < 1e-12, "{o:?}");
        assert!((o.jump - 0.025).abs() < 1e-12, "{o:?}");
        assert!((o.net - (0.03 + (1.0 - 1.0 / 1.03) - 0.004)).abs() < 1e-12 && (o.peak - o.net).abs() < 1e-12, "{o:?}");
        assert!((o.out - 0.001).abs() < 1e-15);
        // everything an hour later finds other prices; without a price there is no trade
        assert_eq!(legs(&s, &table, &[d], 3600)[0][0].unwrap().r, 0.0);
        assert!(legs(&s, &table, &[day(2026, 1, 15)], 0)[0][0].is_none());
    }

    #[test]
    fn what_a_side_costs() {
        // $2.50 per 100,000 euros at 1.25 dollars: 0.2 basis point; half a spread of 0.2 pip and 0.1 pip of slippage: 0.16
        let c = Side { commission: 2.5, price: 0.00002 };
        assert!((c.of(1.25, false) - (0.2e-4 + 0.16e-4)).abs() < 1e-12);
        assert!((Side { commission: 2.5, price: 0.005 }.of(160.0, true) - (0.25e-4 + 0.3125e-4)).abs() < 1e-12);
        let all = against_the_dollar(&[1.0, 1.0, -1.0]);
        assert_eq!(all.len(), 12);
        // into a fixing the euro is sold and dollar/yen bought
        assert!(all[0].side == -1.0 && all[2].side == 1.0 && all[3].side == 1.0 && all[5].side == -1.0);
    }
}
