//! Addendum AB: constant-risk books on BTC and ETH perpetuals, followed minute by minute, with a stop
//! that keeps the account inside a prop firm's daily limit. Directions: trend, always long, or random.

use chrono::NaiveDate;

use crate::crypto_arb::Series;
use crate::crypto_trend::{date, ensemble, idx, Coin, Day, Rng, DEFAULT_FUNDING};

const DAY: usize = 1440;

/// Minute opens and closes of every UTC day, carried forward over minutes without a trade.
pub struct Minutes {
    first: usize,
    o: Vec<f32>,
    c: Vec<f32>,
}

impl Minutes {
    pub fn new(s: &Series, from: NaiveDate, to: NaiveDate) -> Minutes {
        let base = from.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let n = ((to - from).num_days() as usize + 1) * DAY;
        let (mut o, mut c) = (vec![f32::NAN; n], vec![f32::NAN; n]);
        for i in 0..s.ts.len() {
            if let Ok(k) = usize::try_from((s.ts[i] - base).div_euclid(60)) {
                if k < n {
                    (o[k], c[k]) = (s.o[i] as f32, s.c[i] as f32);
                }
            }
        }
        let mut last = c.iter().copied().find(|x| x.is_finite()).unwrap_or(f32::NAN);
        for k in 0..n {
            if c[k].is_finite() { last = c[k] } else { (o[k], c[k]) = (last, last) }
        }
        Minutes { first: idx(from), o, c }
    }
    fn day(&self, t: usize) -> (&[f32], &[f32]) {
        let a = (t - self.first) * DAY;
        (&self.o[a..a + DAY], &self.c[a..a + DAY])
    }
}

/// RiskMetrics daily volatility: λ = 0.94, started on the first 30 returns.
pub fn riskmetrics(c: &[f64], age: &[u32]) -> Vec<f64> {
    let mut out = vec![f64::NAN; c.len()];
    let mut var = f64::NAN;
    for t in 1..c.len() {
        if age[t] < 31 {
            continue;
        }
        let r = |k: usize| c[k] / c[k - 1] - 1.0;
        var = if age[t] == 31 || !var.is_finite() { (t - 29..=t).map(|k| r(k).powi(2)).sum::<f64>() / 30.0 } else { 0.94 * var + 0.06 * r(t).powi(2) };
        out[t] = var.sqrt();
    }
    out
}

pub struct Market<'a> {
    pub coins: Vec<&'a Coin>,
    pub minutes: Vec<Minutes>,
    pub vol: Vec<Vec<f64>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    /// long while at least five of the nine models are long
    Trend,
    /// sign of long models minus their mirror images
    LongShort,
    Long,
}

pub fn directions(m: &Market, d: Dir) -> Vec<Vec<i8>> {
    m.coins
        .iter()
        .map(|x| match d {
            Dir::Long => vec![1; x.c.len()],
            Dir::Trend => x.on.iter().map(|&n| (n >= 5) as i8).collect(),
            Dir::LongShort => {
                let short = ensemble(&x.c.iter().map(|p| -p).collect::<Vec<_>>(), &x.age);
                x.on.iter().zip(short).map(|(&l, s)| (l as i8 - s as i8).signum()).collect()
            }
        })
        .collect()
}

/// Changes of direction per day of the first coin.
pub fn switching(d: &[Vec<i8>], from: usize, to: usize) -> f64 {
    (from..=to).filter(|&t| d[0][t] != d[0][t - 1]).count() as f64 / (to - from + 1) as f64
}

/// One random direction for all coins, changing with probability `p` a day.
pub fn placebo(n: usize, days: usize, p: f64, rng: &mut Rng) -> Vec<Vec<i8>> {
    let mut s = if rng.below(2) == 0 { 1i8 } else { -1 };
    let v: Vec<i8> = (0..days)
        .map(|_| {
            if (rng.below(1_000_000) as f64) < p * 1e6 {
                s = -s;
            }
            s
        })
        .collect();
    vec![v; n]
}

#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// wanted daily volatility of the account, as a fraction of its initial balance
    pub sigma: f64,
    /// out for the day once the account is this far below the day's high
    pub stop: f64,
    pub cap: f64,
    pub cost: f64,
    pub stop_cost: f64,
    /// share of the funding due to the book that the firm really credits (what the book owes is always paid)
    pub credit: f64,
}

pub const PLAN: Plan = Plan { sigma: 0.01, stop: 0.03, cap: 1.0, cost: 0.001, stop_cost: 0.002, credit: 1.0 };

impl Plan {
    /// a funding payment as the account feels it (positive = paid)
    pub fn owed(&self, x: f64) -> f64 {
        if x < 0.0 { x * self.credit } else { x }
    }
}

/// `set`: indices of the coins used; `dir[i][t]`: direction decided at the close of day `t`.
pub fn run(m: &Market, set: &[usize], dir: &[Vec<i8>], p: &Plan, from: NaiveDate, to: NaiveDate) -> (Vec<Day>, u32) {
    let (from, to) = (idx(from), idx(to));
    let mut q = vec![0.0f64; set.len()];
    let (mut out, mut setup, mut stops) = (Vec::with_capacity(to - from + 1), 0.0, 0u32);
    for t in from - 1..=to {
        let (mut gain, mut fund, mut cost, mut worst, mut drop) = (0.0, 0.0, 0.0, 0.0f64, 0.0f64);
        if t >= from && q.iter().any(|x| *x != 0.0) {
            // longs pay an unknown funding at the default rate; shorts receive only what is known
            let day_fund: f64 = set.iter().zip(&q).map(|(&i, &q)| p.owed(q * Some(m.coins[i].fund[t]).filter(|f| f.is_finite()).unwrap_or(if q > 0.0 { DEFAULT_FUNDING } else { 0.0 }))).sum();
            // value per unit of price for each coin, so that the account is Σ w·price − Σ q
            let w: Vec<f64> = set.iter().zip(&q).map(|(&i, &q)| q / m.coins[i].c[t - 1]).collect();
            let q0: f64 = q.iter().sum();
            let paths: Vec<(&[f32], &[f32])> = set.iter().map(|&i| m.minutes[i].day(t)).collect();
            let at = |side: usize, k: usize| paths.iter().zip(&w).map(|(p, w)| w * if side == 0 { p.0[k] } else { p.1[k] } as f64).sum::<f64>() - q0;
            let (mut high, mut out_at) = (0.0f64, None);
            for k in 0..DAY {
                let e = at(1, k);
                high = high.max(e);
                worst = worst.min(e);
                drop = drop.max(high - e);
                if high - e >= p.stop && k + 1 < DAY {
                    out_at = Some(k + 1);
                    break;
                }
            }
            if let Some(k) = out_at {
                gain = at(0, k);
                cost = p.stop_cost * paths.iter().zip(&w).map(|(p, w)| (w * p.0[k] as f64).abs()).sum::<f64>();
                fund = day_fund * k as f64 / DAY as f64;
                (worst, drop) = (worst.min(gain - cost), drop.max(high - gain + cost));
                q.iter_mut().for_each(|x| *x = 0.0);
                stops += 1;
            } else {
                fund = day_fund;
                for (x, &i) in q.iter_mut().zip(set) {
                    let r = m.coins[i].c[t] / m.coins[i].c[t - 1] - 1.0;
                    gain += *x * r;
                    *x *= 1.0 + r;
                }
            }
        }
        let mut target: Vec<f64> = set.iter().map(|&i| if m.vol[i][t] > 0.0 { dir[i][t] as f64 * p.sigma / set.len() as f64 / m.vol[i][t] } else { 0.0 }).collect();
        let scale = (p.cap / target.iter().map(|x| x.abs()).sum::<f64>().max(1e-12)).min(1.0);
        target.iter_mut().for_each(|x| *x *= scale);
        for (x, &tg) in q.iter_mut().zip(&target) {
            if x.signum() * tg.signum() < 0.0 || (*x == 0.0) != (tg == 0.0) || (*x - tg).abs() > 0.2 * tg.abs() {
                cost += p.cost * (tg - *x).abs();
                *x = tg;
            }
        }
        if t < from {
            setup = cost;
            continue;
        }
        cost += std::mem::take(&mut setup);
        let f = fund.max(0.0);
        out.push(Day { date: date(t), net: gain - fund - cost, worst: worst - f, drop: drop + f, gross: q.iter().map(|x| x.abs()).sum(), coins: q.iter().filter(|x| **x != 0.0).count() as u32, fund, cost });
    }
    (out, stops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_trend::day0;

    /// 100 quiet days, then the given minute path on day 100.
    fn market(path: impl Fn(usize) -> f64) -> (Coin, Minutes) {
        let first = day0() + chrono::Duration::days(100);
        let mut rows: Vec<_> = (0..100).map(|i| (i, 100.0 + (i % 2) as f64, 100.0, 1e9)).collect();
        rows.push((100, path(DAY - 1), 90.0, 1e9));
        let mut x = Coin::new("BTC", &rows, 101);
        x.fund = vec![0.0; 101];
        let base = first.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let s = Series { ts: (0..DAY as i64).map(|k| base + 60 * k).collect(), o: (0..DAY).map(|k| path(k.saturating_sub(1))).collect(), c: (0..DAY).map(&path).collect(), v: vec![1.0; DAY] };
        (x, Minutes::new(&s, first, first))
    }

    fn one(path: impl Fn(usize) -> f64, dir: i8, plan: Plan) -> (Day, u32) {
        let (x, mi) = market(path);
        let m = Market { vol: vec![vec![0.02; 101]], coins: vec![&x], minutes: vec![mi] };
        let d = date(100);
        let (v, stops) = run(&m, &[0], &[vec![dir; 101]], &plan, d, d);
        (v[0], stops)
    }

    #[test]
    fn the_stop_closes_at_the_next_open_and_the_day_is_over() {
        // day 99 closes at 101; half of the balance long. Falls 1 a minute to 90, then recovers to 120
        let path = |k: usize| if k < 11 { 101.0 - k as f64 } else { (91.0 + (k - 11) as f64).min(120.0) };
        let plan = Plan { cost: 0.0, stop_cost: 0.0, ..PLAN };
        let (d, stops) = one(path, 1, plan);
        // −3% of the balance needs −6.06 on the price: first close at or below 94.94 is 94 (minute 7),
        // filled at the next open, which is that close
        assert_eq!(stops, 1);
        assert!((d.net - 0.5 * (94.0 / 101.0 - 1.0)).abs() < 1e-6, "{}", d.net);
        assert!((d.worst - d.net).abs() < 1e-9 && (d.drop + d.net).abs() < 1e-9);
        // short: the same day is stopped on the way up, measured from the day's best point
        let (d, stops) = one(path, -1, plan);
        assert_eq!(stops, 1);
        assert!(d.drop >= 0.03 && d.drop < 0.036 && d.net > 0.0, "{d:?}");
    }

    #[test]
    fn a_quiet_day_pays_costs_and_funding_only() {
        let (x, mi) = market(|_| 101.0);
        let mut x = x;
        x.fund = vec![0.0004; 101];
        let m = Market { vol: vec![vec![0.02; 101]], coins: vec![&x], minutes: vec![mi] };
        let d = date(100);
        let (v, _) = run(&m, &[0], &[vec![1; 101]], &PLAN, d, d);
        assert!((v[0].fund - 0.0002).abs() < 1e-12 && (v[0].cost - 0.0005).abs() < 1e-12);
        assert!((v[0].net + 0.0007).abs() < 1e-6);
        let (v, _) = run(&m, &[0], &[vec![-1; 101]], &PLAN, d, d);
        assert!((v[0].fund + 0.0002).abs() < 1e-12);
    }

    #[test]
    fn the_mirror_ensemble_is_long_when_the_price_falls() {
        let c: Vec<f64> = (0..60).map(|i| 100.0 * 0.99f64.powi(i)).collect();
        let age: Vec<u32> = (1..=60).collect();
        assert_eq!(ensemble(&c, &age)[59], 0);
        assert_eq!(ensemble(&c.iter().map(|x| -x).collect::<Vec<_>>(), &age)[59], 5); // 5, 10, 20, 30 and 60 days
    }
}
