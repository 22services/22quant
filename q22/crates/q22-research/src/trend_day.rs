//! The trend of the day (Addendum BC). A market that has moved away from its open by no more than it usually does by that hour is making
//! noise. Once outside, it is followed, until it comes back inside or closes: Zarattini, Aziz & Barbon 2024, "Beat the Market"
//! (https://ideas.repec.org/p/chf/rpseri/rp2497.html).
//! The price is looked at every half-hour only.

use std::collections::VecDeque;

use chrono::NaiveDate;

use crate::clock::{at, City::*, Hour, Series};
use crate::payer_days::{gain, Position};

#[derive(Clone, Copy, Debug)]
pub struct Market {
    pub name: &'static str,
    /// index of its prices
    pub pair: usize,
    pub open: Hour,
    pub close: Hour,
    /// from this day on the close comes at another hour
    pub since: Option<(NaiveDate, Hour)>,
}
const fn market(name: &'static str, pair: usize, open: Hour, close: Hour) -> Market {
    Market { name, pair, open, close, since: None }
}

/// Hours of the underlying market, as in Baltussen, Da, Lammers & Martens 2021, table 1 (https://doi.org/10.1016/j.jfineco.2021.04.029);
/// the currencies in the hours of Chicago's old trading floor, 7:20 to 14:00 there.
pub const MARKETS: [Market; 12] = [
    market("US500", 0, at(NewYork, 9, 30), at(NewYork, 16, 0)),
    market("US100", 1, at(NewYork, 9, 30), at(NewYork, 16, 0)),
    market("GER40", 2, at(Frankfurt, 9, 0), at(Frankfurt, 17, 30)),
    market("UK100", 3, at(London, 8, 0), at(London, 16, 30)),
    // Tokyo closes half an hour later since 5 November 2024 (https://www.jpx.co.jp/english/corporate/news/news-releases/1030/20241105-01.html)
    Market { since: Some((NaiveDate::from_ymd_opt(2024, 11, 5).unwrap(), at(Tokyo, 15, 30))), ..market("JP225", 4, at(Tokyo, 9, 0), at(Tokyo, 15, 0)) },
    market("XAUUSD", 5, at(NewYork, 8, 20), at(NewYork, 13, 30)),
    market("AUS200", 6, at(Sydney, 10, 0), at(Sydney, 16, 0)),
    market("XAGUSD", 7, at(NewYork, 8, 25), at(NewYork, 13, 25)),
    market("USOIL", 8, at(NewYork, 9, 0), at(NewYork, 14, 30)),
    market("EURUSD", 9, at(NewYork, 8, 20), at(NewYork, 15, 0)),
    market("GBPUSD", 10, at(NewYork, 8, 20), at(NewYork, 15, 0)),
    market("USDJPY", 11, at(NewYork, 8, 20), at(NewYork, 15, 0)),
];

/// Minutes.
const HALF_HOUR: u32 = 30;
/// Days that make the usual noise.
pub const PAST: usize = 14;

impl Market {
    pub fn close_on(&self, d: NaiveDate) -> Hour {
        self.since.filter(|x| d >= x.0).map_or(self.close, |x| x.1)
    }
    /// The open, every half-hour until half an hour before the close, and the close.
    pub fn looks(&self, d: NaiveDate) -> Vec<Hour> {
        let z = self.close_on(d);
        let (a, end) = (self.open.h * 60 + self.open.m, z.h * 60 + z.m);
        (a..=end - HALF_HOUR).step_by(HALF_HOUR as usize).map(|m| at(self.open.city, m / 60, m % 60)).chain([z]).collect()
    }
    pub fn moments(&self, d: NaiveDate) -> Vec<i64> {
        self.looks(d).iter().map(|h| h.on(d)).collect()
    }
}

/// A day as it is looked at.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub ts: Vec<i64>,
    pub p: Vec<f64>,
    /// average price since the open, every five minutes counting the same (these prices come without volumes)
    pub mean: Vec<f64>,
}

/// `None` when a price is missing: a holiday or half a day. `shift`: seconds by which the whole timetable is moved.
pub fn seen(s: &Series, m: &Market, d: NaiveDate, shift: i64) -> Option<Seen> {
    let ts: Vec<i64> = m.moments(d).into_iter().map(|t| t + shift).collect();
    let p = ts.iter().map(|t| s.at(*t).map(|x| x.0)).collect::<Option<Vec<f64>>>()?;
    let mut i = s.t.partition_point(|t| *t < ts[0]);
    let (mut sum, mut n, mut mean) = (0.0, 0.0, vec![p[0]]);
    for t in &ts[1..] {
        while s.t.get(i).is_some_and(|x| x < t) {
            sum += (s.v[i][4] + s.v[i][5]) / 2.0;
            n += 1.0;
            i += 1;
        }
        mean.push(if n > 0.0 { sum / n } else { p[0] });
    }
    Some(Seen { ts, p, mean })
}

/// Held from one look to another: +1 bought, −1 sold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trade {
    pub side: f64,
    /// which look: 0 is the open
    pub k: [usize; 2],
    pub ts: [i64; 2],
    pub p: [f64; 2],
}

/// At each look: bought above the usual noise and above the average price of the day, sold below both, otherwise out. The noise starts from the
/// open or from the last close, whichever is further. `noise[k]`: usual distance from the open at look `k`.
pub fn follow(x: &Seen, noise: &[f64], last_close: f64) -> Vec<Trade> {
    let end = x.p.len() - 1;
    let (up, down) = (x.p[0].max(last_close), x.p[0].min(last_close));
    let mut out: Vec<Trade> = vec![];
    let mut held = 0.0;
    for k in 1..=end {
        let side = if k == end {
            0.0
        } else if x.p[k] > (up * (1.0 + noise[k])).max(x.mean[k]) {
            1.0
        } else if x.p[k] < (down * (1.0 - noise[k])).min(x.mean[k]) {
            -1.0
        } else {
            0.0
        };
        if side != held {
            if held != 0.0 {
                let t = out.last_mut().unwrap();
                (t.k[1], t.ts[1], t.p[1]) = (k, x.ts[k], x.p[k]);
            }
            if side != 0.0 {
                out.push(Trade { side, k: [k; 2], ts: [x.ts[k]; 2], p: [x.p[k]; 2] });
            }
            held = side;
        }
    }
    out
}

/// Trades of a market on each day; `None` without a full session, and until `past` sessions are known. What is remembered must be recent: the
/// last close a week old at most, the sessions within three times as many days. `changes`: moments from which the prices are those of another
/// contract, and what must be added to an older price.
pub fn trades(s: &Series, m: &Market, days: &[NaiveDate], past: usize, shift: i64, changes: &[(i64, f64)]) -> Vec<Option<Vec<Trade>>> {
    let mut moves: Vec<VecDeque<(NaiveDate, f64)>> = vec![];
    let mut last: Option<(NaiveDate, i64, f64)> = None;
    days.iter()
        .map(|d| {
            let x = seen(s, m, *d, shift)?;
            let n = x.p.len();
            moves.resize(moves.len().max(n), VecDeque::new());
            let recent = |then: NaiveDate, most: usize| (*d - then).num_days() <= most as i64;
            let noise: Option<Vec<f64>> = moves[..n - 1].iter().map(|q| (q.len() == past && recent(q[0].0, 3 * past)).then(|| q.iter().map(|x| x.1).sum::<f64>() / past as f64)).collect();
            let close = last.filter(|x| recent(x.0, 7)).map(|(_, t, p)| p + changes.iter().filter(|c| t < c.0 && c.0 <= x.ts[0]).map(|c| c.1).sum::<f64>());
            let out = noise.zip(close).map(|(noise, c)| follow(&x, &noise, c));
            for (q, p) in moves.iter_mut().zip(&x.p) {
                q.push_back((*d, (p / x.p[0] - 1.0).abs()));
                if q.len() > past {
                    q.pop_front();
                }
            }
            last = Some((*d, x.ts[n - 1], x.p[n - 1]));
            out
        })
        .collect()
}

/// The same trades with every order `by` seconds late; where there is no price then, at the price of the look.
pub fn late(v: &[Option<Vec<Trade>>], s: &Series, by: i64) -> Vec<Option<Vec<Trade>>> {
    let one = |t: &Trade| {
        let ts = t.ts.map(|x| x + by);
        Trade { ts, p: [0, 1].map(|i| s.at(ts[i]).map_or(t.p[i], |x| x.0)), ..*t }
    };
    v.iter().map(|d| d.as_ref().map(|t| t.iter().map(one).collect())).collect()
}

/// Result of a day's trades before costs, as a share of the amount; `None` when there was none.
pub fn result(v: &[Trade], dollar_first: bool) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().map(|t| t.side * gain(t.p[0], t.p[1], dollar_first)).sum())
}

/// The day's trades in an account, `amount` each. `cost(trade)`: in and out, as shares.
pub fn positions(v: &[Trade], pair: usize, amount: f64, cost: impl Fn(&Trade) -> [f64; 2]) -> Vec<Position> {
    v.iter().map(|t| Position { pair, amount: amount * t.side, from: t.ts[0], to: t.ts[1], p: t.p, cost: cost(t) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::{weekdays, STEP};

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn looks_of_a_day() {
        let of = |i: usize, d| MARKETS[i].moments(d);
        // New York: open, 10:00 to 15:30, close
        let v = of(0, day(2026, 7, 1));
        assert_eq!((v.len(), v[0] % 86_400, v[13] - v[12]), (14, 13 * 3600 + 1800, 1800));
        // gold: the last look comes 40 minutes before the close
        let v = of(5, day(2026, 1, 15));
        assert_eq!((v.len(), v[v.len() - 1] - v[v.len() - 2]), (11, 2400));
        // Tokyo's new hours
        assert_eq!((of(4, day(2024, 11, 1)).len(), of(4, day(2024, 11, 5)).len()), (13, 14));
        // Sydney is ahead of the date line and has its own summer time
        assert_eq!((of(6, day(2026, 1, 15))[0] % 86_400, of(6, day(2026, 7, 15))[0] % 86_400), (23 * 3600, 0));
        // inside FTMO's hours, from 18:05 to 16:50 in New York, on every weekday of two years
        for d in weekdays(day(2024, 1, 1), day(2025, 12, 31)) {
            let (open, close) = (Hour { eve: true, ..at(NewYork, 18, 5) }.on(d), at(NewYork, 16, 50).on(d));
            for m in &MARKETS {
                let v = m.moments(d);
                assert!(open <= v[1] && *v.last().unwrap() < close, "{} on {d}", m.name);
            }
        }
    }

    #[test]
    fn follows_and_lets_go() {
        // usual noise of 1%, yesterday's close under the open; the average price climbs behind the price
        let noise = [0.0, 0.01, 0.01, 0.01, 0.01, 0.01, 0.01, 0.01];
        let x = Seen { ts: (0..9).collect(), p: vec![100.0, 100.5, 101.5, 102.0, 100.9, 97.0, 96.0, 99.8, 90.0], mean: vec![100.0; 9] };
        let t = |side, a: usize, b: usize| Trade { side, k: [a, b], ts: [a as i64, b as i64], p: [x.p[a], x.p[b]] };
        // 101.5 is outside, 100.9 back inside; 97 is under the last close less 1% (98.01), 99.8 back inside
        assert_eq!(follow(&x, &noise, 99.0), vec![t(1.0, 2, 4), t(-1.0, 5, 7)]);
        // after a fall at the open the upper edge starts from yesterday's close
        assert_eq!(follow(&x, &noise, 101.2), vec![t(-1.0, 5, 7)]);
        // above the noise but under the average price of the day: not followed
        let y = Seen { mean: vec![103.0; 9], ..x.clone() };
        assert_eq!(follow(&y, &noise, 99.0), vec![t(-1.0, 5, 7)]);
        // from one side to the other without a pause, and out at the close
        let z = Seen { ts: (0..5).collect(), p: vec![100.0, 102.0, 98.0, 97.0, 96.0], mean: vec![100.0; 5] };
        let v = follow(&z, &noise, 100.0);
        assert_eq!((v.len(), v[0].k, v[1].k, v[1].side), (2, [1, 2], [2, 4], -1.0));
        assert!((result(&v, false).unwrap() - ((98.0 / 102.0 - 1.0) - (96.0 / 98.0 - 1.0))).abs() < 1e-12);
        assert_eq!(result(&[], false), None);
    }

    #[test]
    fn nothing_is_known_before_its_time() {
        // a price that wanders, every five minutes for a hundred days
        let from = day(2026, 1, 5).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let (mut s, mut p, mut x) = (Series::default(), 100.0, 0x9e37_79b9_7f4a_7c15u64);
        for i in 0..100 * 288 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let q = p * (1.0 + 0.002 * ((x >> 11) as f64 / (1u64 << 53) as f64 - 0.5));
            s.t.push(from + i * STEP);
            s.v.push([p, p, p.min(q), p.max(q), q, q]);
            p = q;
        }
        let days = weekdays(day(2026, 1, 5), day(2026, 4, 10));
        let v = trades(&s, &MARKETS[0], &days, PAST, 0, &[]);
        assert!(v[..PAST].iter().all(|x| x.is_none()) && v[PAST..].iter().all(|x| x.is_some()));
        assert!(v.iter().flatten().flatten().count() > 20);
        // every price after a certain look is multiplied by three: the trades opened before it are the same
        let (cut, d) = (MARKETS[0].moments(days[60])[5], 60);
        let mut later = s.clone();
        let i = later.t.partition_point(|t| *t < cut);
        later.v[i..].iter_mut().for_each(|x| x.iter_mut().for_each(|x| *x *= 3.0));
        let w = trades(&later, &MARKETS[0], &days, PAST, 0, &[]);
        assert_eq!(v[..d], w[..d]);
        let before = |x: &Option<Vec<Trade>>| x.as_ref().unwrap().iter().filter(|t| t.k[0] < 5).map(|t| (t.side, t.k[0], t.p[0])).collect::<Vec<_>>();
        assert_eq!(before(&v[d]), before(&w[d]));

        // five minutes late: the same decisions at the next step's opening price, a trade that ends where another begins still does
        let slow = late(&v, &s, STEP);
        for (a, b) in v.iter().flatten().flatten().zip(slow.iter().flatten().flatten()) {
            let next = |t: i64| s.v[s.t.partition_point(|x| *x < t) + 1][0];
            assert!((a.side, a.k) == (b.side, b.k) && b.ts == a.ts.map(|t| t + STEP) && b.p == a.ts.map(next));
        }

        // another contract, five points dearer, from the evening before day 40: the same decisions once the last close is moved, not without
        let decisions = |v: &[Option<Vec<Trade>>]| v[d].as_ref().unwrap().iter().map(|t| (t.side, t.k)).collect::<Vec<_>>();
        let evening = MARKETS[0].close.on(days[d - 1]) + 3600;
        let mut dearer = s.clone();
        let i = dearer.t.partition_point(|t| *t < evening);
        dearer.v[i..].iter_mut().for_each(|x| x.iter_mut().for_each(|x| *x += 5.0));
        assert_eq!(decisions(&trades(&dearer, &MARKETS[0], &days, PAST, 0, &[(evening, 5.0)])), decisions(&v));
        assert_ne!(decisions(&trades(&dearer, &MARKETS[0], &days, PAST, 0, &[])), decisions(&v));

        // two weeks without prices: nothing is decided on the first day after them, then again; after seven weeks the noise is forgotten
        let hole = |weeks: i64| {
            let (a, b) = (MARKETS[0].open.on(days[20]) - 3600, MARKETS[0].open.on(days[20]) - 3600 + weeks * 7 * 86_400);
            let keep: Vec<usize> = (0..s.t.len()).filter(|i| !(a..b).contains(&s.t[*i])).collect();
            let q = Series { t: keep.iter().map(|i| s.t[*i]).collect(), v: keep.iter().map(|i| s.v[*i]).collect() };
            trades(&q, &MARKETS[0], &days, PAST, 0, &[]).iter().enumerate().filter(|x| x.0 >= 20 && x.1.is_some()).map(|x| x.0).next().unwrap() as i64
        };
        assert_eq!((hole(2), hole(7)), (31, 20 + 35 + PAST as i64));
    }
}
