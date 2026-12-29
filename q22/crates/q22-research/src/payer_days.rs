//! Forex on the days when somebody must trade (Addendum BA): Japanese importers on payment days, holders of currencies over the decisions of
//! two central banks, funds that adjust their hedges at the last London fixing of a month.
//!
//! Every leg is worked out for *every* weekday as if it were its day; the calendars then say which days count. Other days serve to check
//! that it is the day that matters.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate, Weekday};

use crate::clock::{at, City, Hour, Series, STEP};
use crate::ftmo::Session;

pub const LEGS: [&str; 7] = [
    "P1 buy USD/JPY until the fixing, payment days",
    "P2 sell USD/JPY after it, if it rose",
    "P3 buy USD/JPY until the fixing, other Fridays",
    "F  sell the dollar before the Fed's decision",
    "B  sell the yen over the Bank of Japan's day",
    "M1 last London fixing of the month",
    "M2 the way back after it",
];

/// An amount of one pair held from one moment to another, for a day of one unit of risk.
#[derive(Clone, Copy, Debug)]
pub struct Position {
    pub pair: usize,
    /// above zero: bought
    pub amount: f64,
    pub from: i64,
    pub to: i64,
    /// middle price in and out
    pub p: [f64; 2],
    /// costs in and out, a share of the amount
    pub cost: [f64; 2],
}

/// Result of one unit of a pair bought at `a` and worth `b` now, in dollars per dollar of amount. `dollar_first`: "dollar/currency".
pub fn gain(a: f64, b: f64, dollar_first: bool) -> f64 {
    if dollar_first { 1.0 - a / b } else { b / a - 1.0 }
}

impl Position {
    pub fn gross(&self, dollar_first: bool) -> f64 {
        self.amount * gain(self.p[0], self.p[1], dollar_first)
    }
    pub fn costs(&self) -> f64 {
        self.amount.abs() * (self.cost[0] + self.cost[1])
    }
}

/// Positions of one day as an account sees them, five minutes after five minutes, all costs counted from the first moment.
pub fn path(s: &[Series], v: &[Position], dollar_first: &[bool]) -> Session {
    let mut o = Session::default();
    let (Some(first), Some(last)) = (v.iter().map(|x| x.from).min(), v.iter().map(|x| x.to).max()) else { return o };
    // place in the series, last price
    let mut at: Vec<(usize, f64)> = v.iter().map(|x| (s[x.pair].t.partition_point(|t| *t < x.from), x.p[0])).collect();
    let (mut closed, mut ts) = (0.0, first);
    while ts <= last {
        for x in v.iter().filter(|x| x.to == ts) {
            closed += x.gross(dollar_first[x.pair]) - x.costs();
        }
        o.peak = o.peak.max(closed);
        let (mut now, mut worst, mut leave) = (closed, closed, 0.0);
        for (x, a) in v.iter().zip(&mut at).filter(|(x, _)| x.from <= ts && ts < x.to) {
            let q = &s[x.pair];
            let (mut open, mut bad) = (a.1, a.1);
            if q.t.get(a.0) == Some(&ts) {
                let p = q.v[a.0];
                open = (p[0] + p[1]) / 2.0;
                bad = if x.amount > 0.0 { p[2] } else { p[3] };
                *a = (a.0 + 1, (p[4] + p[5]) / 2.0);
            }
            let f = dollar_first[x.pair];
            now += x.amount * gain(x.p[0], open, f) - x.costs();
            worst += x.amount * gain(x.p[0], bad, f) - x.costs();
            leave += x.amount.abs() * x.cost[1];
        }
        if worst < o.low {
            (o.low, o.out) = (worst, leave);
        }
        o.jump = o.jump.max(now - worst);
        ts += STEP;
    }
    o.net = closed;
    o.low = o.low.min(closed);
    o
}

/// Nights charged between two moments: each passage of 17:00 in New York, three times on Wednesdays, none on Saturdays and Sundays.
pub fn nights(from: i64, to: i64) -> f64 {
    let day = |ts: i64| chrono::DateTime::from_timestamp(ts, 0).unwrap().date_naive();
    let mut d = day(from).pred_opt().unwrap();
    let mut n = 0.0;
    while d <= day(to) {
        let cut = at(City::NewYork, 17, 0).on(d);
        if from < cut && cut <= to {
            n += match d.weekday() {
                Weekday::Sat | Weekday::Sun => 0.0,
                Weekday::Wed => 3.0,
                _ => 1.0,
            };
        }
        d = d.succ_opt().unwrap();
    }
    n
}

/// Days on which the payers come.
pub struct Calendar {
    /// Japan's holidays, weekends and the banks' new year not included
    pub japan: BTreeSet<NaiveDate>,
    pub fed: BTreeSet<NaiveDate>,
    pub boj: BTreeSet<NaiveDate>,
    /// last day of each month on which London and New York are both open
    pub month_ends: BTreeSet<NaiveDate>,
}

impl Calendar {
    pub fn business_day_in_japan(&self, d: NaiveDate) -> bool {
        let new_year = matches!((d.month(), d.day()), (12, 31) | (1, 1..=3));
        !(matches!(d.weekday(), Weekday::Sat | Weekday::Sun) || new_year || self.japan.contains(&d))
    }
    /// The 5th, 10th, 15th, 20th, 25th and 30th; the business day before when it is none.
    pub fn payment_days(&self, from: i32, to: i32) -> BTreeSet<NaiveDate> {
        (from..=to)
            .flat_map(|y| (1..=12).flat_map(move |m| [5, 10, 15, 20, 25, 30].into_iter().filter_map(move |d| NaiveDate::from_ymd_opt(y, m, d))))
            .map(|mut d| {
                while !self.business_day_in_japan(d) {
                    d = d.pred_opt().unwrap();
                }
                d
            })
            .collect()
    }
}

/// Last day of each month found in both lists.
pub fn month_ends(a: &BTreeSet<NaiveDate>, b: &BTreeSet<NaiveDate>) -> BTreeSet<NaiveDate> {
    let mut last = BTreeMap::new();
    for d in a.intersection(b) {
        last.insert((d.year(), d.month()), *d);
    }
    // the month that is not over does not count
    if let Some(k) = last.keys().next_back().copied() {
        last.remove(&k);
    }
    last.into_values().collect()
}

/// The basket of a leg and its hours on day `d`, before its size is known: (pair, amount).
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub basket: Vec<(usize, f64)>,
    pub from: Hour,
    pub to: Hour,
    /// day on which each hour is read
    pub ends: NaiveDate,
}

/// What each leg would do on each weekday.
pub struct Book<'a> {
    pub s: &'a [Series],
    /// dollar/currency
    pub dollar_first: &'a [bool],
    pub yen: usize,
    /// share index of the dollar, then of each pair's currency: (day, close)
    pub shares: &'a [Vec<(NaiveDate, f64)>],
}

use City::*;
pub const TOKYO_FIX: Hour = at(Tokyo, 9, 55);
const EVE: Hour = at(Tokyo, 3, 0);
const AFTER_MIDNIGHT: Hour = at(Frankfurt, 0, 5);
const NY_FOUR: Hour = at(NewYork, 16, 0);
const LONDON_THREE: Hour = at(London, 15, 0);
const LONDON_FOUR: Hour = at(London, 16, 0);
const LONDON_NOON: Hour = at(London, 12, 0);
const NY_CLOSE: Hour = at(NewYork, 16, 45);

/// P1's and P3's entry, F's exit: as registered, or the two variants that are only described.
#[derive(Clone, Copy)]
pub struct Hours {
    pub tokyo_in: Hour,
    pub fed_out: Hour,
}
pub const REGISTERED: Hours = Hours { tokyo_in: EVE, fed_out: NY_FOUR };
pub const DESCRIBED: Hours = Hours { tokyo_in: AFTER_MIDNIGHT, fed_out: at(NewYork, 13, 55) };

impl Book<'_> {
    /// Amount of each pair that holds one unit of each currency (against the dollar).
    fn currencies(&self, w: impl Iterator<Item = f64>) -> Vec<(usize, f64)> {
        w.enumerate().map(|(i, x)| (i, if self.dollar_first[i] { -x } else { x })).collect()
    }

    /// Shares of each country since the end of last month, up to the last close before `d`; `None` when one is missing.
    fn since_last_month(&self, d: NaiveDate) -> Option<Vec<f64>> {
        let first = d.with_day(1).unwrap();
        self.shares
            .iter()
            .map(|v| {
                let last = |before: NaiveDate| v.partition_point(|x| x.0 < before).checked_sub(1).map(|i| v[i]);
                let (a, b) = (last(first)?, last(d)?);
                ((first - a.0).num_days() <= 10 && (d - b.0).num_days() <= 10).then_some(b.1 / a.1 - 1.0)
            })
            .collect()
    }

    /// What leg `k` would hold on day `d`; `None` when its own condition is not met or a price is missing.
    pub fn plan(&self, k: usize, d: NaiveDate, h: &Hours) -> Option<Plan> {
        let mid = |i: usize, t: Hour| self.s[i].at(t.on(d)).map(|x| x.0);
        let plan = |basket, from, to| Some(Plan { basket, from, to, ends: d });
        match k {
            0 | 2 => plan(vec![(self.yen, 1.0)], h.tokyo_in, TOKYO_FIX),
            1 => (mid(self.yen, at(Tokyo, 9, 0))? > mid(self.yen, EVE)?).then_some(())
                .and_then(|_| plan(vec![(self.yen, -1.0)], TOKYO_FIX, at(Tokyo, 12, 0))),
            3 => plan(self.currencies((0..self.s.len()).map(|_| 1.0)), AFTER_MIDNIGHT, h.fed_out),
            // the yen against the dollar and each other currency: dollars, and each other currency against the dollar
            4 => plan(self.currencies((0..self.s.len()).map(|i| if i == self.yen { -(self.s.len() as f64) } else { 1.0 })), AFTER_MIDNIGHT, NY_FOUR),
            5 => {
                let r = self.since_last_month(d)?;
                let m = r.iter().sum::<f64>() / r.len() as f64;
                plan(self.currencies(r[1..].iter().map(|x| m - x)), LONDON_THREE, LONDON_FOUR)
            }
            _ => {
                // the dollar did not move against itself
                let r: Vec<f64> = (0..self.s.len())
                    .map(|i| {
                        let x = gain(mid(i, LONDON_THREE)?, mid(i, LONDON_FOUR)?, self.dollar_first[i]);
                        Some(if self.dollar_first[i] { -x } else { x })
                    })
                    .collect::<Option<_>>()?;
                let m = r.iter().sum::<f64>() / (r.len() + 1) as f64;
                let next = d.succ_opt().unwrap();
                let closed = next.weekday() == Weekday::Sat || (next.month(), next.day()) == (1, 1);
                let (to, ends) = if closed { (NY_CLOSE, d) } else { (LONDON_NOON, next) };
                Some(Plan { basket: self.currencies(r.iter().map(|x| m - x)), from: LONDON_FOUR, to, ends })
            }
        }
    }

    /// Result of a plan's basket over the plan's hours, on day `d` instead of its own.
    fn result(&self, p: &Plan, d: NaiveDate, own: NaiveDate) -> Option<f64> {
        let ends = d + (p.ends - own);
        if ends.weekday() == Weekday::Sat {
            return None;
        }
        let (a, b) = (p.from.on(d), p.to.on(ends));
        p.basket.iter().map(|&(i, w)| Some(w * gain(self.s[i].at(a)?.0, self.s[i].at(b)?.0, self.dollar_first[i]))).sum()
    }

    /// Usual size of this very basket over the same hours, on up to 120 weekdays before `d`: RiskMetrics weights; at least sixty days.
    pub fn usual(&self, p: &Plan, d: NaiveDate) -> Option<f64> {
        let (mut sum, mut weight, mut n, mut w, mut x) = (0.0, 0.0, 0, 1.0, d);
        for _ in 0..120 {
            x = x.pred_opt().unwrap();
            while matches!(x.weekday(), Weekday::Sat | Weekday::Sun) {
                x = x.pred_opt().unwrap();
            }
            if let Some(r) = self.result(p, x, d) {
                (sum, weight, n) = (sum + w * r * r, weight + w, n + 1);
            }
            w *= 0.94;
        }
        (n >= 60 && sum > 0.0).then(|| (sum / weight).sqrt())
    }

    /// Positions of one unit of risk of leg `k` on day `d`, and the day on which it ends. `cost(pair, buys, price in, price out, plan)`.
    pub fn trade(&self, k: usize, d: NaiveDate, h: &Hours, cost: &dyn Fn(usize, bool, [f64; 2], &Plan, f64) -> [f64; 2]) -> Option<(NaiveDate, Vec<Position>)> {
        let p = self.plan(k, d, h)?;
        let u = self.usual(&p, d)?;
        let (from, to) = (p.from.on(d), p.to.on(p.ends));
        let n = nights(from, to);
        let v = p
            .basket
            .iter()
            .map(|&(pair, w)| {
                let q = [self.s[pair].at(from)?.0, self.s[pair].at(to)?.0];
                Some(Position { pair, amount: w / u, from, to, p: q, cost: cost(pair, w > 0.0, q, &p, n) })
            })
            .collect::<Option<Vec<_>>>()?;
        Some((p.ends, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{legs, sessions, sizes, weekdays, Trade};

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn payment_days_of_three_years() {
        // Golden Week 2019 closed Japan from 27 April to 6 May; the holidays needed for these assertions only
        let japan: BTreeSet<NaiveDate> = [day(2019, 4, 29), day(2019, 4, 30), day(2019, 5, 1), day(2019, 5, 2), day(2019, 5, 3), day(2019, 5, 4), day(2019, 5, 5), day(2019, 5, 6), day(2020, 1, 13)].into();
        let c = Calendar { japan, fed: [].into(), boj: [].into(), month_ends: [].into() };
        let v = c.payment_days(2018, 2020);
        assert!(v.contains(&day(2019, 4, 26)) && !v.contains(&day(2019, 5, 5)) && !v.contains(&day(2019, 4, 30)));
        // a Sunday and a Saturday go back to Friday; the 30th of December stays, the 5th of January 2020 (Sunday) is Friday 3rd, a bank holiday, so 30 December
        assert!(v.contains(&day(2018, 8, 3)) && v.contains(&day(2018, 9, 14)) && v.contains(&day(2019, 12, 30)) && !v.contains(&day(2020, 1, 3)));
        assert!(!c.business_day_in_japan(day(2026, 12, 31)) && c.business_day_in_japan(day(2026, 12, 30)));
        let a: BTreeSet<_> = [day(2026, 1, 29), day(2026, 1, 30), day(2026, 2, 26), day(2026, 2, 27), day(2026, 3, 2)].into();
        let b: BTreeSet<_> = [day(2026, 1, 29), day(2026, 1, 30), day(2026, 2, 26), day(2026, 3, 2)].into();
        assert_eq!(month_ends(&a, &b).into_iter().collect::<Vec<_>>(), vec![day(2026, 1, 30), day(2026, 2, 26)]);
    }

    #[test]
    fn nights_are_counted_at_five_in_new_york() {
        let ts = |d: NaiveDate, h: u32, m: u32| at(NewYork, h, m).on(d);
        // Wednesday 1 July 2026
        assert_eq!(nights(ts(day(2026, 7, 1), 16, 59), ts(day(2026, 7, 1), 17, 0)), 3.0);
        assert_eq!(nights(ts(day(2026, 7, 1), 17, 0), ts(day(2026, 7, 2), 16, 59)), 0.0);
        assert_eq!(nights(ts(day(2026, 7, 3), 11, 0), ts(day(2026, 7, 7), 11, 0)), 2.0);
        // from three in the morning in Tokyo to the fixing: one night; the Fed's day: none
        for d in [day(2026, 1, 15), day(2026, 7, 15), day(2026, 3, 18), day(2026, 10, 28)] {
            assert!(nights(EVE.on(d), TOKYO_FIX.on(d)) >= 1.0);
            assert_eq!(nights(AFTER_MIDNIGHT.on(d), NY_FOUR.on(d)), 0.0);
            assert_eq!(nights(LONDON_THREE.on(d), LONDON_FOUR.on(d)), 0.0);
        }
    }

    /// Prices that wander by a rule, every five minutes from 2025-06-01 for 300 days.
    fn wander(k: usize, p0: f64) -> Series {
        let from = day(2025, 6, 1).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let (mut p, mut s) = (p0, Series::default());
        let mut x = 0x1234_5678_9abc_def1u64.wrapping_mul(2 * k as u64 + 1);
        for i in 0..300 * 288 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let q = p * (1.0 + 4e-4 * ((x >> 11) as f64 / (1u64 << 53) as f64 - 0.5));
            let h = 0.00001 * p0;
            s.t.push(from + i * STEP);
            s.v.push([p - h, p + h, p.min(q) - h, p.max(q) + h, q - h, q + h]);
            p = q;
        }
        s
    }

    #[test]
    fn the_path_is_that_of_the_clock() {
        // the same two trades a day through the older code and through this one
        let s = [wander(0, 1.1), wander(1, 1.3)];
        let days = weekdays(day(2025, 6, 2), day(2026, 3, 20));
        let table = [Trade { name: "", pair: 0, side: 1.0, from: at(London, 8, 0), to: at(London, 15, 0) }, Trade { name: "", pair: 1, side: -1.0, from: at(London, 11, 0), to: at(London, 16, 0) }];
        let l = legs(&s, &table, &days, 0);
        let w = sizes(&l);
        let c = [[1e-5, 2e-5], [3e-5, 1e-5]];
        let old = sessions(&s, &table, &days, &l, &w, |i, _| c[i]);
        assert!(old.len() > 60);
        for (d, o) in old {
            let i = days.iter().position(|x| *x == d).unwrap();
            let v: Vec<Position> = (0..2).map(|k| { let x = l[i][k].unwrap(); Position { pair: table[k].pair, amount: table[k].side * w[i].as_ref().unwrap()[k], from: x.from, to: x.to, p: x.p, cost: c[k] } }).collect();
            let n = path(&s, &v, &[false, false]);
            assert!([(n.net, o.net), (n.low, o.low), (n.peak, o.peak), (n.jump, o.jump), (n.out, o.out)].iter().all(|(a, b)| (a - b).abs() < 1e-12), "{n:?} {o:?}");
        }
        // the dollar first: buying at 100 and selling at 125 earns a fifth of the dollars
        assert!((gain(100.0, 125.0, true) - 0.2).abs() < 1e-15 && (gain(1.0, 1.25, false) - 0.25).abs() < 1e-15);
    }

    #[test]
    fn baskets_and_sizes() {
        let s = [wander(0, 1.1), wander(1, 1.3), wander(2, 150.0)];
        let shares: Vec<Vec<(NaiveDate, f64)>> = [1.00, 1.04, 0.99, 1.01].iter().map(|g| vec![(day(2025, 12, 30), 100.0), (day(2025, 12, 31), 200.0), (day(2026, 1, 29), 200.0 * g), (day(2026, 1, 30), 1.0)]).collect();
        let b = Book { s: &s, dollar_first: &[false, false, true], yen: 2, shares: &shares };
        let d = day(2026, 1, 30);
        // the average rose 1%: the first currency's shares did 3% better, so it is sold; the second is bought; the yen's did as the average
        let m1 = b.plan(5, d, &REGISTERED).unwrap();
        let near = |a: &[(usize, f64)], w: [f64; 3]| a.iter().zip(w).all(|(x, w)| (x.1 - w).abs() < 1e-12);
        assert!(near(&m1.basket, [-0.03, 0.02, 0.0]), "{m1:?}");
        // the yen is sold: dollar/yen bought for the dollar and the two others, which are bought against the dollar
        assert!(near(&b.plan(4, d, &REGISTERED).unwrap().basket, [1.0, 1.0, 3.0]));
        assert!(near(&b.plan(3, d, &REGISTERED).unwrap().basket, [1.0, 1.0, -1.0]));
        // a Friday ends in New York, a Thursday the next day
        let m2 = |d| b.plan(6, d, &REGISTERED).unwrap();
        assert!(m2(d).ends == d && m2(d).to == NY_CLOSE && m2(day(2026, 1, 29)).ends == d && m2(day(2025, 12, 31)).to == NY_CLOSE);
        // what went up most in the last hour is sold most, and with the dollar the amounts add up to nothing
        let p = m2(day(2026, 1, 29));
        let r: Vec<f64> = (0..3).map(|i| { let f = |h: Hour| s[i].at(h.on(day(2026, 1, 29))).unwrap().0; let g = gain(f(LONDON_THREE), f(LONDON_FOUR), i == 2); if i == 2 { -g } else { g } }).collect();
        let m = r.iter().sum::<f64>() / 4.0;
        assert!(near(&p.basket, [m - r[0], m - r[1], r[2] - m]));
        // the size knows nothing of the day itself nor of later ones
        for k in 0..7 {
            let e = day(2026, 1, 29);
            let Some(p) = b.plan(k, e, &REGISTERED) else { continue };
            let u = b.usual(&p, e).unwrap();
            let mut t = s.clone();
            let cut = p.from.on(e);
            for x in t.iter_mut() {
                let i = x.t.partition_point(|t| *t < cut);
                x.v[i..].iter_mut().for_each(|v| v.iter_mut().for_each(|y| *y *= 1.5));
            }
            let c = Book { s: &t, dollar_first: &[false, false, true], yen: 2, shares: &shares };
            assert_eq!(u, c.usual(&p, e).unwrap(), "leg {k}");
            let (ends, v) = b.trade(k, e, &REGISTERED, &|_, _, _, _, _| [0.0; 2]).unwrap();
            // the day in units of risk is of the order of one
            assert!(ends >= e && v.iter().map(|x| x.gross(x.pair == 2)).sum::<f64>().abs() < 6.0);
        }
    }
}
