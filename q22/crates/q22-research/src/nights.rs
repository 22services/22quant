//! Shares and gold bought only while their home market sleeps (Addendum BB), inside the hours of FTMO's Instant account: nothing is held
//! through the evening pause of 22:50 to 00:05 in Paris, nor over a weekend.
//! Documented by Liu & Tse 2017 (https://doi.org/10.1016/j.iref.2017.01.005) for index futures and Blose & Gondhalekar 2014
//! (https://doi.org/10.1080/13504851.2014.922661) for gold.

use std::io::BufRead;
use std::path::Path;

use anyhow::{Context, Result};

use crate::clock::{at, City, Hour, Leg, Series, Trade, Usual, STEP};
use crate::payer_days::Position;

pub const INSTRUMENTS: [&str; 6] = ["US500", "US100", "GER40", "UK100", "JP225", "XAUUSD"];
pub const GOLD: usize = 5;

use City::*;
const fn buy(name: &'static str, pair: usize, from: Hour, to: Hour) -> Trade {
    Trade { name, pair, side: 1.0, from, to }
}
/// The market reopens at 18:05 in New York, 00:05 in Paris.
const REOPEN: Hour = Hour { city: NewYork, h: 18, m: 5, eve: true };
const CLOSE: Hour = at(NewYork, 16, 45);
/// 21:55 in Frankfurt, 20:55 in London; an hour earlier in the few weeks a year when only America has changed its clocks, for FTMO's pause
/// then begins at 21:50 in Frankfurt. From April 2020 to June 2023 Exness itself closed these indices at 16:00 in New York.
const EVENING: Hour = at(NewYork, 15, 55);

/// Every stretch of two hours and more in which the home market is closed, FTMO's is open and the spread has its usual size.
pub const NIGHTS: [Trade; 8] = [
    buy("U1 US500 while New York sleeps", 0, REOPEN, at(NewYork, 9, 25)),
    buy("U2 US100 while New York sleeps", 1, REOPEN, at(NewYork, 9, 25)),
    buy("D1 GER40 in the evening", 2, at(Frankfurt, 17, 35), EVENING),
    buy("D2 GER40 before Frankfurt opens", 2, at(Frankfurt, 2, 35), at(Frankfurt, 8, 55)),
    buy("K1 UK100 in the evening", 3, at(London, 16, 35), EVENING),
    buy("J1 JP225 while Tokyo sleeps", 4, at(Tokyo, 15, 35), EVENING),
    buy("X1 gold until America's morning", GOLD, REOPEN, at(NewYork, 8, 10)),
    buy("X2 gold after the floor closes", GOLD, at(NewYork, 13, 35), CLOSE),
];
/// The legs of the indices whose hours had never been looked at.
pub const NEW: [usize; 4] = [2, 3, 4, 5];

/// The same instruments while their home market is open.
pub const HOME: [Trade; 6] = [
    buy("US500, New York's hours", 0, at(NewYork, 9, 25), at(NewYork, 16, 5)),
    buy("US100, New York's hours", 1, at(NewYork, 9, 25), at(NewYork, 16, 5)),
    buy("GER40, Frankfurt's hours", 2, at(Frankfurt, 8, 55), at(Frankfurt, 17, 35)),
    buy("UK100, London's hours", 3, at(London, 7, 55), at(London, 16, 35)),
    buy("JP225, Tokyo's hours", 4, at(Tokyo, 8, 55), at(Tokyo, 15, 35)),
    buy("gold, the floor's hours", GOLD, at(NewYork, 8, 10), at(NewYork, 13, 35)),
];

/// The same instruments held all day, one trade each.
pub const ALL_DAY: [Trade; 6] = [
    buy("US500 all day", 0, REOPEN, CLOSE),
    buy("US100 all day", 1, REOPEN, CLOSE),
    buy("GER40 all day", 2, at(Frankfurt, 2, 35), EVENING),
    buy("UK100 all day", 3, at(London, 7, 5), EVENING),
    buy("JP225 all day", 4, at(Tokyo, 8, 55), EVENING),
    buy("gold all day", GOLD, REOPEN, CLOSE),
];

/// Shares are one class, gold the other.
pub fn classes(table: &[Trade]) -> Vec<usize> {
    table.iter().map(|t| (t.pair == GOLD) as usize).collect()
}

/// One-minute candles of `q22 databento` as five-minute steps, at the prices that were traded (the file moves old contracts up or down).
/// Also the moments at which another contract begins, and what must be added to an older price to compare it with a new one.
pub fn futures(file: &Path) -> Result<(Series, Vec<(i64, f64)>)> {
    let f = std::fs::File::open(file).with_context(|| file.display().to_string())?;
    let (mut s, mut changes, mut last) = (Series::default(), vec![], None);
    for l in std::io::BufReader::with_capacity(1 << 20, f).lines().skip(1) {
        let l = l?;
        let v: Vec<&str> = l.split(',').collect();
        anyhow::ensure!(v.len() == 8, "{l}");
        let n = |i: usize| v[i].parse::<f64>().with_context(|| l.clone());
        let (t, moved) = (v[0].parse::<i64>()? / STEP * STEP, n(7)?);
        let (o, h, low, c) = (n(1)? - moved, n(2)? - moved, n(3)? - moved, n(4)? - moved);
        if let Some(old) = last.replace(moved).filter(|x| *x != moved) {
            changes.push((t, old - moved));
        }
        match s.v.last_mut().filter(|_| s.t.last() == Some(&t)) {
            Some(x) => *x = [x[0], x[1], x[2].min(low), x[3].max(h), c, c],
            None => {
                anyhow::ensure!(s.t.last().is_none_or(|x| *x < t), "times must rise");
                s.t.push(t);
                s.v.push([o, o, low, h, c, c]);
            }
        }
    }
    Ok((s, changes))
}

/// Usual size of past results, the newest first: 250 weekdays, weights falling by 3% a day. A day without a result is passed over.
pub fn usual(past: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let (mut sum, mut weight, mut q) = (0.0, 0.0, 1.0);
    for r in past.take(250) {
        if let Some(r) = r {
            sum += q * r * r;
            weight += q;
        }
        q *= 0.97;
    }
    (sum > 0.0).then(|| (sum / weight).sqrt())
}

/// Result of a basket on a day, before costs; `None` when none of its trades took place.
fn basket(day: &[Option<f64>], w: &[f64]) -> Option<f64> {
    day.iter().zip(w).filter(|(_, w)| **w != 0.0).filter_map(|(x, w)| x.map(|x| w * x)).fold(None, |s, x| Some(s.unwrap_or(0.0) + x))
}

/// Results of the legs of each day, before costs.
pub fn results(l: &[Vec<Option<Leg>>]) -> Vec<Vec<Option<f64>>> {
    l.iter().map(|day| day.iter().map(|x| x.map(|x| x.r)).collect()).collect()
}

/// Amount of each trade for a day of one unit of risk, known before the day: the same risk in each leg of a class, the same in each class.
/// `r`: results of each leg on each day, before costs. A leg takes part when it has sixty of its own.
pub fn sizes(r: &[Vec<Option<f64>>], class: &[usize]) -> Vec<Option<Vec<f64>>> {
    let mut each = vec![Usual::new(0.94); class.len()];
    let n = class.iter().max().map_or(0, |x| x + 1);
    r.iter()
        .enumerate()
        .map(|(t, day)| {
            let a: Vec<f64> = each.iter().map(|u| u.get().map_or(0.0, |s| 1.0 / s)).collect();
            for (u, x) in each.iter_mut().zip(day) {
                if let Some(x) = x {
                    u.add(*x);
                }
            }
            let mut b = vec![0.0; a.len()];
            for c in 0..n {
                let own: Vec<f64> = a.iter().zip(class).map(|(a, k)| if *k == c { *a } else { 0.0 }).collect();
                if let Some(u) = usual(r[..t].iter().rev().map(|day| basket(day, &own))) {
                    b.iter_mut().zip(&own).for_each(|(b, x)| *b += x / u);
                }
            }
            usual(r[..t].iter().rev().map(|day| basket(day, &b))).map(|u| b.iter().map(|x| x / u).collect())
        })
        .collect()
}

/// The trades of one day as positions of an account. `cost(trade, leg)`: in and out.
pub fn positions(table: &[Trade], day: &[Option<Leg>], w: &[f64], cost: impl Fn(usize, &Leg) -> [f64; 2]) -> Vec<Position> {
    day.iter().enumerate().filter(|(i, _)| w[*i] != 0.0).filter_map(|(i, x)| x.map(|x| Position { pair: table[i].pair, amount: w[i] * table[i].side, from: x.from, to: x.to, p: x.p, cost: cost(i, &x) })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::weekdays;
    use chrono::NaiveDate;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn flat_through_every_pause_and_weekend() {
        // two winters, two summers, and the weeks in which America and Europe do not change their clocks together
        for d in weekdays(day(2024, 1, 1), day(2025, 12, 31)) {
            // FTMO's indices and gold: from 18:05 to 16:50 in New York
            let (open, close) = (REOPEN.on(d), at(NewYork, 16, 50).on(d));
            for t in NIGHTS.iter().chain(&HOME).chain(&ALL_DAY) {
                let (a, b) = (t.from.on(d), t.to.on(d));
                assert!(open <= a && a < b && b < close, "{} on {d}", t.name);
            }
            // a night is where the home hours are not
            for (n, h) in [(0, 0), (1, 1), (2, 2), (3, 2), (4, 3), (5, 4), (6, 5), (7, 5)] {
                let (n, h) = (&NIGHTS[n], &HOME[h]);
                assert!(n.pair == h.pair && (n.to.on(d) <= h.from.on(d) || h.to.on(d) <= n.from.on(d)), "{} on {d}", n.name);
            }
        }
    }

    #[test]
    fn minutes_become_five_at_traded_prices() {
        let p = std::env::temp_dir().join(format!("q22_nights_{}.csv", std::process::id()));
        std::fs::write(&p, "unix_timestamp,open,high,low,close,volume,contract,offset\n600,110,112,109,111,1,A,10\n660,111,115,108,114,1,A,10\n900,50,51,49,50,1,B,0\n").unwrap();
        let (s, changes) = futures(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        // the old contract ended at 104, which is 114 in the file: ten more than its price
        assert_eq!(changes, vec![(900, 10.0)]);
        assert_eq!((s.t, s.v), (vec![600, 900], vec![[100.0, 100.0, 98.0, 105.0, 104.0, 104.0], [50.0, 50.0, 49.0, 51.0, 50.0, 50.0]]));
    }

    #[test]
    fn same_risk_in_each_class_and_one_unit_in_all() {
        // three legs of very different size, the last one alone in its class and starting late; results never on the same day of three
        let sign = |k: usize| if k % 2 == 0 { 1.0 } else { -1.0 };
        let l: Vec<Vec<Option<f64>>> = (0..900).map(|t| vec![(t % 3 == 0).then(|| 0.01 * sign(t / 3)), (t % 3 == 1).then(|| 0.03 * sign(t / 3)), (t % 3 == 2 && t > 300).then(|| 0.002 * sign(t / 3))]).collect();
        let w = sizes(&l, &[0, 0, 1]);
        // the sixtieth result of the first leg falls on day 177
        assert!(w[177].is_none() && w[178].is_some());
        // before the third one is known the first two carry it all, with the same risk
        let x = w[250].as_ref().unwrap();
        assert!(x[2] == 0.0 && (x[0] * 0.01 - x[1] * 0.03).abs() < 1e-9);
        let x = w[899].as_ref().unwrap();
        assert!((x[0] * 0.01 - x[1] * 0.03).abs() < 1e-9);
        // a day on which a class trades weighs the same in each class
        assert!((x[2] * 0.002 - x[0] * 0.01).abs() < 1e-9);
        // the size of a day known before it does not hang on that day
        let mut m = l.clone();
        m[899] = vec![Some(9.0), None, None];
        assert_eq!(sizes(&m, &[0, 0, 1])[899], w[899]);
        // one unit: the usual day of the whole is 1
        assert!((usual(l[..899].iter().rev().map(|day| basket(day, x))).unwrap() - 1.0).abs() < 1e-12);
    }
}
