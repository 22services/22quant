//! Divergences at a swing between two markets that usually move together, or in opposite directions (Addendum BF): one of them breaks its last
//! swing low or high, the other does not. The definition is that of Addendum T (`smt.rs`, reference `Swing`), for any two markets.

use chrono::{Days, NaiveDate, Offset, TimeZone};
use chrono_tz::{America::New_York, Europe::Berlin};

use crate::clock::Series;

/// How many candles back a swing may lie.
pub const BACK: usize = 64;
/// Candles that make the usual range of one.
pub const USUAL: usize = 14;
/// Weekdays over which the link between two markets is measured.
pub const LINK_DAYS: usize = 60;

/// A candle of both markets on the same clock. The second market is upside down when the two usually move in opposite directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candle {
    /// second at which it is finished
    pub end: i64,
    pub o: [f64; 2],
    pub h: [f64; 2],
    pub l: [f64; 2],
    pub c: [f64; 2],
}

impl Candle {
    /// Lowest price, or the highest one with its sign changed, so that a break always goes down.
    fn far(&self, side: f64, x: usize) -> f64 {
        if side < 0.0 { self.l[x] } else { -self.h[x] }
    }
}

/// Candles in which both markets have a price.
pub fn candles(a: &Series, b: &Series, opposite: bool, minutes: i64) -> Vec<Candle> {
    let key = |t: i64| t.div_euclid(60 * minutes);
    let one = |s: &Series, mut i: usize, k: i64| {
        let (o, mut h, mut l, mut c) = ((s.v[i][0] + s.v[i][1]) / 2.0, f64::MIN, f64::MAX, 0.0);
        while i < s.t.len() && key(s.t[i]) == k {
            let v = &s.v[i];
            (h, l, c) = (h.max(v[3]), l.min(v[2]), (v[4] + v[5]) / 2.0);
            i += 1;
        }
        ([o, h, l, c], i)
    };
    let (mut out, mut i, mut j) = (vec![], 0, 0);
    while i < a.t.len() && j < b.t.len() {
        let (k, kb) = (key(a.t[i]), key(b.t[j]));
        if k < kb {
            i += 1;
        } else if kb < k {
            j += 1;
        } else {
            let (x, y) = (one(a, i, k), one(b, j, k));
            (i, j) = (x.1, y.1);
            let (x, y) = (x.0, if opposite { [-y.0[0], -y.0[2], -y.0[1], -y.0[3]] } else { y.0 });
            out.push(Candle { end: (k + 1) * 60 * minutes, o: [x[0], y[0]], h: [x[1], y[1]], l: [x[2], y[2]], c: [x[3], y[3]] });
        }
    }
    out
}

/// Average height of the last candles of market `x`, this one included.
pub fn ranges(v: &[Candle], x: usize) -> Vec<f64> {
    let mut sum = 0.0;
    (0..v.len())
        .map(|k| {
            sum += v[k].h[x] - v[k].l[x];
            if k >= USUAL {
                sum -= v[k - USUAL].h[x] - v[k - USUAL].l[x];
            }
            if k + 1 >= USUAL { sum / USUAL as f64 } else { f64::NAN }
        })
        .collect()
}

/// One market goes through its last swing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Break {
    /// the candle in which it happens; it is known when this candle is finished
    pub k: usize,
    /// −1 under a low, +1 over a high
    pub side: f64,
    /// which of the two breaks
    pub who: usize,
    /// the other one has not gone through its own price of that moment: a divergence
    pub alone: bool,
    /// the candle of the swing
    pub swing: usize,
    /// the other one's price of that moment; with its sign changed after a break upwards
    pub level: f64,
    /// the breaking candle closes back on the near side of the level
    pub back: bool,
    /// the level was also the furthest price of the last 24 hours
    pub day: bool,
}

/// Every break of a swing. A swing low is lower than the two candles before it and not higher than the two after it; the last one that nothing
/// has gone through since counts, `BACK` candles back at most. The other market's level is its own furthest price in the swing's candle, the
/// one before and the one after.
pub fn breaks(v: &[Candle], minutes: i64) -> Vec<Break> {
    let mut out = vec![];
    let a_day = (1440 / minutes) as usize;
    for t in USUAL..v.len() {
        for side in [-1.0, 1.0] {
            for who in 0..2 {
                let far = |u: usize| v[u].far(side, who);
                let mut since = far(t - 1).min(far(t - 2));
                let mut found = None;
                for s in (t.saturating_sub(BACK).max(2)..=t - 3).rev() {
                    let p = far(s);
                    if since >= p && p < far(s - 1) && p < far(s - 2) && p <= far(s + 1) && p <= far(s + 2) {
                        found = Some((s, p));
                        break;
                    }
                    since = since.min(p);
                }
                let Some((s, p)) = found.filter(|x| far(t) < x.1) else { continue };
                let other = |u: usize| v[u].far(side, 1 - who);
                let level = other(s - 1).min(other(s)).min(other(s + 1));
                let close = if side < 0.0 { v[t].c[who] } else { -v[t].c[who] };
                out.push(Break { k: t, side, who, alone: (s + 2..=t).all(|u| other(u) >= level), swing: s, level, back: close > p, day: (t.saturating_sub(a_day)..t).all(|u| far(u) >= p) });
            }
        }
    }
    out
}

/// The first of the next three candles of the first market that engulfs the one before it against the break — that one went the other way, this
/// one closes beyond its open — while the other market still holds its level.
pub fn engulfing(v: &[Candle], b: &Break) -> Option<usize> {
    let up = -b.side;
    (b.k + 1..(b.k + 4).min(v.len())).take_while(|j| v[*j].far(b.side, 1 - b.who) >= b.level).find(|j| {
        let (x, y) = (&v[j - 1], &v[*j]);
        up * (x.c[0] - x.o[0]) < 0.0 && up * (y.c[0] - y.o[0]) > 0.0 && up * (y.c[0] - x.o[0]) > 0.0
    })
}

/// Distance of the stop of a trade on the first market against the break, taken after candle `k`: just beyond its furthest price since the
/// swing, at least half the usual height of a candle. `None` when the price is there already.
pub fn stop(v: &[Candle], b: &Break, k: usize, price: f64, range: f64) -> Option<f64> {
    let far = (b.swing - 1..=k).map(|u| v[u].far(b.side, 0)).fold(f64::MAX, f64::min);
    let d = if b.side < 0.0 { price - far } else { -price - far };
    (d > 0.0 && range > 0.0).then(|| d.max(0.5 * range))
}

/// Results with the target at one, two and three times the stop's distance, and without one, in units of that distance.
pub const TARGETS: [f64; 4] = [1.0, 2.0, 3.0, f64::INFINITY];

/// A trade from the first price of step `i` on, `dir` +1 bought, −1 sold, its stop `d` away, closed at `until` at the latest. Results before
/// costs, and when the one with the second target was over. When a step touches both the stop and a target, the stop counts.
pub fn outcome(s: &Series, i: usize, until: i64, dir: f64, d: f64) -> ([f64; 4], i64) {
    let mid = |k: usize, end: bool| if end { (s.v[k][4] + s.v[k][5]) / 2.0 } else { (s.v[k][0] + s.v[k][1]) / 2.0 };
    let p = mid(i, false);
    let r = |x: f64| dir * (x - p) / d;
    let (mut out, mut over, mut last) = ([f64::NAN; 4], s.t[i], 0.0);
    let mut k = i;
    while k < s.t.len() && s.t[k] < until {
        let (open, worst, best) = (r(mid(k, false)), r(if dir > 0.0 { s.v[k][2] } else { s.v[k][3] }), r(if dir > 0.0 { s.v[k][3] } else { s.v[k][2] }));
        let stopped = (k > i && open <= -1.0).then_some(open).or((worst <= -1.0).then_some(-1.0));
        for (x, g) in out.iter_mut().zip(TARGETS).filter(|x| x.0.is_nan()) {
            if let Some(q) = stopped {
                *x = q;
            } else if best >= g {
                *x = g;
            }
        }
        last = r(mid(k, true));
        if !out[1].is_nan() && over == s.t[i] {
            over = s.t[k] + crate::clock::STEP;
        }
        if out.iter().all(|x| !x.is_nan()) {
            return (out, over);
        }
        k += 1;
    }
    if out[1].is_nan() {
        over = until;
    }
    (out.map(|x| if x.is_nan() { last } else { x }), over)
}

/// How two markets have moved together: for each UTC day number, the correlation of their 15-minute moves from 7:00 to 21:00 UTC over the last
/// sixty weekdays *before* that day, and the usual size of a move of each candle length asked for.
pub struct Link {
    first: i64,
    rho: Vec<f64>,
}

pub fn day_of(ts: i64) -> i64 {
    ts.div_euclid(86_400)
}

/// Sums over the days before each day: `(day, terms)` in order of time; `None` until `LINK_DAYS` days are known.
fn before<const N: usize>(days: &[(i64, [f64; N])], first: i64, last: i64) -> Vec<Option<[f64; N]>> {
    let mut i = 0;
    (first..=last)
        .map(|d| {
            while i < days.len() && days[i].0 < d {
                i += 1;
            }
            (i >= LINK_DAYS).then(|| days[i - LINK_DAYS..i].iter().fold([0.0; N], |s, x| std::array::from_fn(|j| s[j] + x.1[j])))
        })
        .collect()
}

/// Moves from one candle to the next, inside 7:00 to 21:00 UTC, added up by day.
fn by_day<const N: usize>(v: &[Candle], terms: impl Fn(f64, f64) -> [f64; N]) -> Vec<(i64, [f64; N])> {
    let mut out: Vec<(i64, [f64; N])> = vec![];
    let step = v.windows(2).map(|w| w[1].end - w[0].end).min().unwrap_or(0);
    for w in v.windows(2).filter(|w| w[1].end - w[0].end == step) {
        let at = w[1].end.rem_euclid(86_400);
        if !(7 * 3600 + 1..=21 * 3600).contains(&at) {
            continue;
        }
        let d = day_of(w[1].end);
        let x = terms(w[1].c[0] - w[0].c[0], w[1].c[1] - w[0].c[1]);
        match out.last_mut().filter(|l| l.0 == d) {
            Some(l) => l.1.iter_mut().zip(x).for_each(|(a, b)| *a += b),
            None => out.push((d, x)),
        }
    }
    out
}

impl Link {
    /// From 15-minute candles, none upside down.
    pub fn new(v: &[Candle]) -> Link {
        let days = by_day(v, |a, b| [1.0, a, b, a * a, b * b, a * b]);
        let (first, last) = (days.first().map_or(0, |x| x.0), days.last().map_or(-1, |x| x.0));
        let rho = before(&days, first, last).into_iter().map(|x| x.map_or(f64::NAN, |[n, a, b, aa, bb, ab]| (n * ab - a * b) / ((n * aa - a * a) * (n * bb - b * b)).sqrt())).collect();
        Link { first, rho }
    }
    /// Known before the day begins.
    pub fn on(&self, day: i64) -> Option<f64> {
        self.rho.get(usize::try_from(day - self.first).ok()?).copied().filter(|x| x.is_finite())
    }
}

/// Usual move of a candle of both markets over the sixty weekdays before each day.
pub struct Sizes {
    first: i64,
    v: Vec<[f64; 2]>,
}
impl Sizes {
    pub fn new(v: &[Candle]) -> Sizes {
        let days = by_day(v, |a, b| [1.0, a * a, b * b]);
        let (first, last) = (days.first().map_or(0, |x| x.0), days.last().map_or(-1, |x| x.0));
        Sizes { first, v: before(&days, first, last).into_iter().map(|x| x.map_or([f64::NAN; 2], |[n, a, b]| [(a / n).sqrt(), (b / n).sqrt()])).collect() }
    }
    pub fn on(&self, day: i64) -> Option<[f64; 2]> {
        self.v.get(usize::try_from(day - self.first).ok()?).copied().filter(|x| x.iter().all(|x| *x > 0.0))
    }
}

/// What Frankfurt (also Paris) and New York add to UTC on each day, in seconds, as at noon. No clock changes on a weekday.
pub struct Clocks {
    first: i64,
    v: Vec<[i64; 2]>,
}
impl Clocks {
    pub fn new(from: NaiveDate, to: NaiveDate) -> Clocks {
        let n = (to - from).num_days().max(0) as u64;
        let noon = |d: NaiveDate| d.and_hms_opt(12, 0, 0).unwrap();
        let v = (0..=n).map(|i| {
            let t = noon(from + Days::new(i));
            [Berlin.offset_from_utc_datetime(&t).fix().local_minus_utc() as i64, New_York.offset_from_utc_datetime(&t).fix().local_minus_utc() as i64]
        }).collect();
        Clocks { first: day_of(noon(from).and_utc().timestamp()), v }
    }
    pub fn add(&self, ts: i64) -> [i64; 2] {
        self.v[(day_of(ts) - self.first).clamp(0, self.v.len() as i64 - 1) as usize]
    }
    /// Minutes since midnight in Paris and in New York.
    pub fn minutes(&self, ts: i64) -> [i64; 2] {
        self.add(ts).map(|a| (ts + a).rem_euclid(86_400) / 60)
    }
    /// Second at which it is `minutes` after midnight in New York on the UTC day of `ts`.
    pub fn new_york(&self, ts: i64, minutes: i64) -> i64 {
        day_of(ts) * 86_400 + minutes * 60 - self.add(ts)[1]
    }
    pub fn weekday(ts: i64) -> bool {
        // 1 January 1970 was a Thursday
        (day_of(ts) + 3).rem_euclid(7) < 5
    }
}

/// Average of results that come in days: number, average, and t of the average, results of the same day counting as one draw.
pub fn by_days(v: impl Iterator<Item = (i64, f64)>) -> (usize, f64, f64) {
    let mut days = std::collections::BTreeMap::<i64, (f64, f64)>::new(); // in order, so that two runs give the same last digit
    let (mut n, mut sum) = (0usize, 0.0);
    for (d, x) in v {
        let e = days.entry(d).or_default();
        (e.0, e.1) = (e.0 + 1.0, e.1 + x);
        (n, sum) = (n + 1, sum + x);
    }
    let m = sum / n as f64;
    let e = days.values().map(|(k, s)| (s - k * m).powi(2)).sum::<f64>().sqrt() / n as f64;
    (n, m, m / e)
}

/// Difference between the averages of two groups of results, and its t; what falls on the same day in either group is one draw.
pub fn apart(a: &[(i64, f64)], b: &[(i64, f64)]) -> (f64, f64) {
    let mean = |v: &[(i64, f64)]| v.iter().map(|x| x.1).sum::<f64>() / v.len() as f64;
    let (ma, mb) = (mean(a), mean(b));
    let mut days = std::collections::BTreeMap::<i64, f64>::new();
    a.iter().for_each(|(d, x)| *days.entry(*d).or_default() += (x - ma) / a.len() as f64);
    b.iter().for_each(|(d, x)| *days.entry(*d).or_default() -= (x - mb) / b.len() as f64);
    (ma - mb, (ma - mb) / days.values().map(|x| x * x).sum::<f64>().sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::STEP;
    use rand::{rngs::StdRng, Rng, SeedableRng};

    /// One five-minute step per price, each step from the last price to this one.
    fn series(p: &[f64]) -> Series {
        let v = p.iter().enumerate().map(|(i, x)| { let o = if i == 0 { *x } else { p[i - 1] }; [o, o, o.min(*x), o.max(*x), *x, *x] }).collect();
        Series { t: (0..p.len() as i64).map(|i| i * STEP).collect(), v }
    }
    fn candle(k: usize, l: [f64; 2], h: [f64; 2], c: [f64; 2]) -> Candle {
        Candle { end: 900 * (k as i64 + 1), o: [10.5; 2], h, l, c }
    }
    /// Quiet candles between 10 and 11, a swing low at 16 (first 9, second 8), and what comes at 22.
    fn quiet(last: Candle) -> Vec<Candle> {
        let mut v: Vec<Candle> = (0..22).map(|k| candle(k, [10.0; 2], [11.0; 2], [10.5; 2])).collect();
        v[16] = candle(16, [9.0, 8.0], [11.0; 2], [10.5; 2]);
        v.push(Candle { end: 900 * 23, ..last });
        v
    }

    #[test]
    fn one_breaks_and_the_other_does_not() {
        // the first goes under its low of 9 and closes above it; the second stays above 8
        let v = quiet(candle(22, [8.9, 8.2], [10.5; 2], [9.4, 9.0]));
        let b = breaks(&v, 15);
        assert_eq!(b, [Break { k: 22, side: -1.0, who: 0, alone: true, swing: 16, level: 8.0, back: true, day: true }]);
        // stop beyond the lowest price of the first market since the swing, 8.9
        assert!((stop(&v, &b[0], 22, 9.4, 0.2).unwrap() - 0.5).abs() < 1e-9);
        assert_eq!(stop(&v, &b[0], 22, 9.4, 2.0), Some(1.0));
        assert_eq!(stop(&v, &b[0], 22, 8.8, 0.2), None);
        // both break: two breaks, no divergence
        let v = quiet(candle(22, [8.9, 7.9], [10.5; 2], [8.95, 9.0]));
        let b = breaks(&v, 15);
        assert!(b.len() == 2 && b.iter().all(|x| !x.alone && x.swing == 16) && !b[0].back && b[1].back);
        // the second breaks alone: the trade is on the first, whose lowest price since the swing is the one it has kept
        let v = quiet(candle(22, [9.1, 7.9], [10.5; 2], [9.4, 9.0]));
        let b = breaks(&v, 15);
        assert_eq!((b.len(), b[0].who, b[0].alone), (1, 1, true));
        assert!((stop(&v, &b[0], 22, 9.4, 0.2).unwrap() - 0.4).abs() < 1e-9);
        // the second had gone through its level before: no divergence any more
        let mut v = quiet(candle(22, [8.9, 8.2], [10.5; 2], [9.4, 9.0]));
        v[20].l[1] = 7.5;
        assert!(breaks(&v, 15).iter().filter(|x| x.k == 22 && x.who == 0).all(|x| !x.alone));
        // the breaking candle fell from 10.5 to 9.4; the next one rests, the one after closes above its open of 9.5
        let mut v = quiet(candle(22, [8.9, 8.2], [10.5; 2], [9.4, 9.0]));
        v.push(Candle { end: 900 * 24, o: [9.5, 9.0], h: [9.6; 2], l: [8.8, 8.5], c: [9.2, 9.0] });
        v.push(Candle { end: 900 * 25, o: [9.2, 9.0], h: [9.8; 2], l: [9.1, 8.5], c: [9.7, 9.0] });
        let b = breaks(&v, 15);
        assert_eq!((b[0].k, engulfing(&v, &b[0])), (22, Some(24)));
        // its stop lies under the new low
        assert!((stop(&v, &b[0], 24, 9.7, 0.2).unwrap() - 0.9).abs() < 1e-9);
        // not known one candle before; not when the other market has broken by then; not when the close stays under that open
        assert_eq!(engulfing(&v[..24], &b[0]), None);
        v[24].l[1] = 7.9;
        assert_eq!(engulfing(&v, &b[0]), None);
        (v[24].l[1], v[24].c[0]) = (8.5, 9.45);
        assert_eq!(engulfing(&v, &b[0]), None);
        // touching the level is not going through it
        assert!(breaks(&quiet(candle(22, [9.0, 8.2], [10.5; 2], [9.4, 9.0])), 15).is_empty());
    }

    fn walk(seed: u64, n: usize) -> [Vec<f64>; 2] {
        let mut r = StdRng::seed_from_u64(seed);
        let (mut a, mut b) = (100.0, 50.0);
        let mut out = [vec![], vec![]];
        for _ in 0..n {
            let common: f64 = r.gen_range(-1.0..1.0);
            a += common + 0.4 * r.gen_range(-1.0..1.0);
            b += common + 0.4 * r.gen_range(-1.0..1.0);
            out[0].push(a);
            out[1].push(b);
        }
        out
    }

    #[test]
    fn upside_down_is_the_same_thing() {
        let [a, b] = walk(1, 6_000);
        let minus = |v: &[f64]| v.iter().map(|x| -x).collect::<Vec<_>>();
        let (sa, sb, na, nb) = (series(&a), series(&b), series(&minus(&a)), series(&minus(&b)));
        let straight = breaks(&candles(&sa, &sb, false, 15), 15);
        assert!(straight.iter().filter(|x| x.alone).count() > 50 && straight.iter().any(|x| !x.alone));
        // the second market comes upside down and is turned round
        assert_eq!(straight, breaks(&candles(&sa, &nb, true, 15), 15));
        // both upside down: lows are highs
        let turned: Vec<Break> = breaks(&candles(&na, &nb, false, 15), 15);
        let v = candles(&sa, &sb, false, 15);
        let w = candles(&na, &nb, false, 15);
        assert!(straight.iter().filter_map(|x| engulfing(&v, x)).count() > 30);
        for (x, y) in straight.iter().zip(&straight) {
            let z = turned.iter().find(|z| (z.k, z.who, z.side) == (x.k, x.who, -x.side)).unwrap();
            assert_eq!(engulfing(&v, y), engulfing(&w, z));
        }
        let mut mirror: Vec<Break> = turned.iter().map(|x| Break { side: -x.side, ..*x }).collect();
        mirror.sort_by(|x, y| (x.k, x.who).cmp(&(y.k, y.who)).then(x.side.total_cmp(&y.side)));
        let mut s = straight.clone();
        s.sort_by(|x, y| (x.k, x.who).cmp(&(y.k, y.who)).then(x.side.total_cmp(&y.side)));
        assert_eq!(s, mirror);
    }

    #[test]
    fn nothing_is_known_before_its_time() {
        let [a, b] = walk(2, 3_000);
        let v = candles(&series(&a), &series(&b), false, 15);
        let all = breaks(&v, 15);
        for n in [300, 555, 801] {
            assert_eq!(breaks(&v[..n], 15), all.iter().filter(|x| x.k < n).copied().collect::<Vec<_>>());
        }
        let r = ranges(&v, 0);
        assert!(r[12].is_nan() && (r[500] - v[487..=500].iter().map(|c| c.h[0] - c.l[0]).sum::<f64>() / 14.0).abs() < 1e-9);
    }

    #[test]
    fn what_becomes_of_a_trade() {
        let run = |p: &[f64], dir: f64| outcome(&series(p), 1, STEP * p.len() as i64, dir, 1.0);
        // in at 10 (first price of step 1), up to 12.5, back to 9.5
        let (r, over) = run(&[10.0, 10.5, 12.5, 9.5, 9.6], 1.0);
        assert!(r.iter().zip([1.0, 2.0, -0.4, -0.4]).all(|(x, y)| (x - y).abs() < 1e-9) && over == 3 * STEP, "{r:?} {over}");
        // the same sold: stopped at once by the rise
        assert_eq!(run(&[10.0, 10.5, 12.5, 9.5, 9.6], -1.0).0, [-1.0; 4]);
        // a step that touches the stop and the target: the stop
        let mut s = series(&[10.0, 10.2, 10.3]);
        (s.v[1][2], s.v[1][3]) = (8.9, 12.1);
        assert_eq!(outcome(&s, 1, 9 * STEP, 1.0, 1.0).0, [-1.0; 4]);
        // a step that opens beyond the stop: at that price
        let mut s = series(&[10.0, 10.2, 8.0]);
        s.v[2] = [8.5, 8.5, 8.0, 8.5, 8.0, 8.0];
        assert_eq!(outcome(&s, 1, 9 * STEP, 1.0, 1.0).0, [-1.5; 4]);
        // time is up
        let s = series(&[10.0, 10.2, 10.4, 10.9]);
        let (r, over) = outcome(&s, 1, 3 * STEP, 1.0, 1.0);
        assert!(r.iter().all(|x| (x - 0.4).abs() < 1e-9) && over == 3 * STEP);
    }

    #[test]
    fn links_and_sizes() {
        // 5-minute steps for 100 days of 24 hours
        let [a, b] = walk(3, 288 * 100);
        let minus: Vec<f64> = b.iter().map(|x| -x).collect();
        let (x, y) = (candles(&series(&a), &series(&b), false, 15), candles(&series(&a), &series(&minus), false, 15));
        let (l, m) = (Link::new(&x), Link::new(&y));
        assert!(l.on(59).is_none() && l.on(60).is_some());
        let (p, q) = (l.on(80).unwrap(), m.on(80).unwrap());
        // variance shared: 1/3 of 1/3 + 0.16/3
        assert!((p - 1.0 / 1.16).abs() < 0.03 && (p + q).abs() < 1e-12, "{p} {q}");
        // days that come later change nothing
        assert_eq!(Link::new(&x[..96 * 80]).on(79), l.on(79));
        let s = Sizes::new(&x).on(80).unwrap();
        assert!((s[0] / s[1] - 1.0).abs() < 0.03 && (s[0] - (3.0f64 * 1.16 / 3.0).sqrt()).abs() < 0.03, "{s:?}");
    }

    #[test]
    fn clocks() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        let c = Clocks::new(d(2012, 1, 1), d(2026, 12, 31));
        let ts = |x: NaiveDate, h, m| x.and_hms_opt(h, m, 0).unwrap().and_utc().timestamp();
        assert_eq!(c.minutes(ts(d(2026, 1, 14), 13, 30)), [14 * 60 + 30, 8 * 60 + 30]);
        assert_eq!(c.minutes(ts(d(2026, 7, 14), 13, 30)), [15 * 60 + 30, 9 * 60 + 30]);
        // New York changes its clocks two weeks before Europe
        assert_eq!(c.minutes(ts(d(2026, 3, 17), 13, 30)), [14 * 60 + 30, 9 * 60 + 30]);
        assert_eq!(c.new_york(ts(d(2026, 3, 17), 9, 0), 16 * 60 + 45), ts(d(2026, 3, 17), 20, 45));
        assert!(Clocks::weekday(ts(d(2026, 7, 10), 5, 0)) && !Clocks::weekday(ts(d(2026, 7, 11), 5, 0)) && !Clocks::weekday(ts(d(2026, 7, 12), 5, 0)) && Clocks::weekday(ts(d(2026, 7, 13), 5, 0)));
    }

    #[test]
    fn averages_by_day() {
        // two results a day that are always the same: twice the numbers, not twice the evidence
        let once: Vec<(i64, f64)> = (0..100).map(|d| (d, if d % 2 == 0 { 1.2 } else { -1.0 })).collect();
        let twice: Vec<(i64, f64)> = once.iter().flat_map(|x| [*x, *x]).collect();
        let (a, b) = (by_days(once.iter().copied()), by_days(twice.iter().copied()));
        assert!((a.1 - 0.1).abs() < 1e-12 && (a.1 - b.1).abs() < 1e-12 && (a.2 - b.2).abs() < 1e-9 && b.0 == 200);
        let zero: Vec<(i64, f64)> = (100..200).map(|d| (d, if d % 2 == 0 { 1.1 } else { -1.1 })).collect();
        let (m, t) = apart(&once, &zero);
        assert!((m - 0.1).abs() < 1e-12 && (t - 0.1 / (2.0 * 1.1f64 * 1.1 / 100.0).sqrt()).abs() < 1e-9);
        // the same results on the same days: no difference at all
        assert_eq!(apart(&once, &once).0, 0.0);
    }
}
