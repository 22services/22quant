//! A two-step evaluation whose floor never moves, and the risk policy inside it (Addendum AU). Everything is a share of the account's
//! first balance; days are weekdays, two weeks are ten of them.

use crate::crypto_trend::{resample, Rng};

#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub name: &'static str,
    pub size: f64,
    /// $
    pub fee: f64,
    pub targets: [f64; 2],
    /// the account is lost this far under its first balance
    pub floor: f64,
    /// or this far under the start of the day
    pub daily: f64,
    /// a phase needs this many days of at least `good`
    pub good_days: u32,
    pub good: f64,
    /// weekdays from the first funded trade to the first payout, then between two
    pub first_pay: u32,
    pub every: u32,
    pub split: f64,
    /// weekdays without trading after a phase
    pub wait: u32,
    /// the fee comes back with the first payout
    pub refund: bool,
}

/// BrightFunded, 2-Step Bright, $100,000, with the swap-free option (rules and prices read on 28 December 2026):
/// €477 + 10% = €524.70, at $1.0707 (BIS, 21 December 2026).
pub const BRIGHT_100K: Contract = Contract { name: "BrightFunded 2-Step, $100K, swap-free", size: 100_000.0, fee: 561.8, targets: [0.08, 0.05], floor: 0.08, daily: 0.04, good_days: 3, good: 0.005, first_pay: 10, every: 10, split: 0.8, wait: 3, refund: false };

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    /// usual result of a day at full risk
    pub risk: f64,
    /// risk is full while the distance to the floor is at least this, and falls in proportion below it; 0: always full
    pub full_at: f64,
    /// out for the day this far under its start
    pub stop: f64,
    /// profit left in the account at a payout
    pub keep: f64,
    /// smallest payout asked for
    pub pay_min: f64,
}

/// One day of a book of one unit of risk.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unit {
    pub net: f64,
    /// lowest open result of the day
    pub low: f64,
    /// cost of closing and opening the whole book again
    pub turn: f64,
}

/// Lowest point of a day that ends at `net`, for a price that moves as a Brownian motion of one unit of risk a day (`u` uniform).
pub fn low_of(net: f64, u: f64) -> f64 {
    (net - (net * net - 2.0 * u.max(1e-12).ln()).sqrt()) / 2.0
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome {
    pub pass1: Option<u32>,
    pub funded: Option<u32>,
    pub first_pay: Option<u32>,
    pub payouts: u32,
    /// $ received
    pub paid: f64,
    /// (day, stage 0/1/2)
    pub failed: Option<(u32, u8)>,
    pub stops: u32,
}

pub fn attempt<'a>(days: impl Iterator<Item = &'a Unit>, c: &Contract, p: &Policy) -> Outcome {
    let mut o = Outcome::default();
    let (mut stage, mut e, mut good, mut idle, mut since, mut paid_once) = (0u8, 0.0f64, 0u32, 0u32, 0u32, false);
    for (n, d) in days.enumerate() {
        let n = n as u32 + 1;
        if idle > 0 {
            idle -= 1;
            continue;
        }
        let cushion = e + c.floor;
        let k = p.risk * if p.full_at > 0.0 { (cushion / p.full_at).min(1.0) } else { 1.0 };
        let (mut r, mut low) = (k * d.net, k * d.low);
        if low <= -p.stop {
            // sold at the stop, or at the close when that is worse: the stop gets no credit; bought again the next day
            r = r.min(-p.stop) - k * d.turn;
            low = r;
            o.stops += 1;
        }
        if low <= -c.daily || e + low <= -c.floor {
            o.failed = Some((n, stage));
            break;
        }
        e += r;
        good += (r >= c.good) as u32;
        since += 1;
        if stage < 2 {
            if e >= c.targets[stage as usize] && good >= c.good_days {
                stage += 1;
                if stage == 1 {
                    o.pass1 = Some(n);
                } else {
                    o.funded = Some(n);
                }
                (e, good, idle, since) = (-k * d.turn, 0, c.wait, 0);
            }
        } else if since >= if paid_once { c.every } else { c.first_pay } && e - p.keep >= p.pay_min {
            o.paid += (e - p.keep) * c.split * c.size + if !paid_once && c.refund { c.fee } else { 0.0 };
            o.payouts += 1;
            o.first_pay = o.first_pay.or(Some(n));
            (e, since, idle, paid_once) = (p.keep - k * d.turn, 0, 1, true);
        }
    }
    o
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Summary {
    pub n: usize,
    pub pass1: f64,
    pub funded: f64,
    pub any_payout: f64,
    pub failed: f64,
    /// lost before any payout
    pub nothing: f64,
    pub paid: f64,
    pub ev: f64,
    /// result of the evaluation in the middle, fee included
    pub middle: f64,
    /// median weekdays, among those who get there
    pub to_funded: f64,
    pub to_payout: f64,
    pub payouts: f64,
    /// standard error of `ev`
    pub error: f64,
}

pub fn summary(v: &[Outcome], c: &Contract) -> Summary {
    summary_of(v, c.fee)
}

pub fn summary_of(v: &[Outcome], fee: f64) -> Summary {
    let n = v.len().max(1) as f64;
    let share = |f: &dyn Fn(&Outcome) -> bool| v.iter().filter(|o| f(o)).count() as f64 / n;
    let median = |f: &dyn Fn(&Outcome) -> Option<u32>| {
        let mut x: Vec<u32> = v.iter().filter_map(f).collect();
        x.sort_unstable();
        x.get(x.len() / 2).map_or(f64::NAN, |x| *x as f64)
    };
    let paid = v.iter().map(|o| o.paid).sum::<f64>() / n;
    let sd = (v.iter().map(|o| (o.paid - paid).powi(2)).sum::<f64>() / n).sqrt();
    let mut got: Vec<f64> = v.iter().map(|o| o.paid).collect();
    got.sort_by(f64::total_cmp);
    Summary { n: v.len(), pass1: share(&|o| o.pass1.is_some()), funded: share(&|o| o.funded.is_some()), any_payout: share(&|o| o.payouts > 0), failed: share(&|o| o.failed.is_some()), nothing: share(&|o| o.failed.is_some() && o.payouts == 0), paid, ev: paid - fee, middle: got.get(got.len() / 2).map_or(f64::NAN, |x| x - fee), to_funded: median(&|o| o.funded), to_payout: median(&|o| o.first_pay), payouts: v.iter().map(|o| o.payouts as f64).sum::<f64>() / n, error: sd / n.sqrt() }
}

/// Every `step` days a new evaluation on the days as they came.
pub fn rolling(days: &[Unit], horizon: usize, step: usize, c: &Contract, p: &Policy) -> Vec<Outcome> {
    (0..(days.len() + 1).saturating_sub(horizon)).step_by(step).map(|s| attempt(days[s..s + horizon].iter(), c, p)).collect()
}

/// Evaluations on blocks of real days drawn at random.
pub fn bootstrap(days: &[Unit], horizon: usize, block: usize, paths: usize, seed: u64, c: &Contract, p: &Policy) -> Vec<Outcome> {
    let per = paths.div_ceil(4);
    std::thread::scope(|s| {
        let h: Vec<_> = (0..4u64)
            .map(|w| {
                s.spawn(move || {
                    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (w + 1));
                    (0..per).map(|_| attempt(resample(days.len(), horizon, block, &mut rng).iter().map(|&i| &days[i]), c, p)).collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

pub fn uniform(rng: &mut Rng) -> f64 {
    (rng.below(1 << 53) as f64 + 0.5) / (1u64 << 53) as f64
}

pub fn normal(rng: &mut Rng) -> f64 {
    (-2.0 * uniform(rng).ln()).sqrt() * (std::f64::consts::TAU * uniform(rng)).cos()
}

/// Days of an imagined book of yearly Sharpe `sharpe` with fat tails (Student, five degrees of freedom).
pub fn imagined(n: usize, sharpe: f64, seed: u64) -> Vec<Unit> {
    let mut rng = Rng(seed);
    (0..n)
        .map(|_| {
            let chi: f64 = (0..5).map(|_| normal(&mut rng).powi(2)).sum();
            let net = normal(&mut rng) / (chi / 5.0).sqrt() * (3.0f64 / 5.0).sqrt() + sharpe / 260f64.sqrt();
            Unit { net, low: low_of(net, uniform(&mut rng)), turn: 0.0 }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Policy = Policy { risk: 0.01, full_at: 0.0, stop: 0.024, keep: 0.0, pay_min: 0.005 };
    fn u(net: f64) -> Unit {
        Unit { net, low: net.min(0.0), turn: 0.0 }
    }

    #[test]
    fn passes_waits_and_is_paid() {
        // +1% a day: eight days, three of waiting, five, three of waiting, then ten days to the first payout
        let o = attempt([u(1.0); 60].iter(), &BRIGHT_100K, &P);
        assert_eq!((o.pass1, o.funded, o.first_pay), (Some(8), Some(16), Some(29)));
        // 10% × 80% every eleven weekdays (one day out after a payout)
        assert_eq!(o.payouts, 3);
        assert!((o.paid - 3.0 * 8_000.0).abs() < 1e-6, "{}", o.paid);
        // one good day is not three
        let big = Policy { risk: 0.09, ..P };
        assert_eq!(attempt([u(1.0), u(0.0), u(0.0)].iter(), &BRIGHT_100K, &big).pass1, None);
    }

    #[test]
    fn floors_stop_and_brake() {
        // −1% a day: the floor is reached on the eighth day
        assert_eq!(attempt([u(-1.0); 20].iter(), &BRIGHT_100K, &P).failed, Some((8, 0)));
        // risk in proportion to what is left: never lost, one tenth of the way each day
        let brake = Policy { full_at: 0.08, ..P };
        assert_eq!(attempt([u(-1.0); 500].iter(), &BRIGHT_100K, &brake).failed, None);
        // a day that touches the stop and comes back still costs the stop; one that closes at −5% breaks the daily limit
        let o = attempt([Unit { net: 1.0, low: -2.5, turn: 0.0 }; 3].iter(), &BRIGHT_100K, &P);
        assert_eq!((o.stops, o.failed), (3, None));
        assert_eq!(attempt([Unit { net: 1.0, low: -2.5, turn: 0.0 }; 4].iter(), &BRIGHT_100K, &P).failed, Some((4, 0)));
        assert_eq!(attempt([u(-5.0)].iter(), &BRIGHT_100K, &P).failed, Some((1, 0)));
    }

    #[test]
    fn a_book_without_average_is_worth_what_theory_says() {
        // no average, tiny steps, no daily limit in reach: the first phase is a fair game between +8 and −8, the second between +5 and −8
        let v = imagined(400_000, 0.0, 9);
        let p = Policy { risk: 0.004, full_at: 0.0, stop: 0.039, keep: 0.0, pay_min: 0.0001 };
        let s = summary(&bootstrap(&v, 6000, 50, 4000, 1, &BRIGHT_100K, &p), &BRIGHT_100K);
        assert!((s.pass1 - 0.5).abs() < 0.04, "{}", s.pass1);
        assert!((s.funded - 0.5 * 8.0 / 13.0).abs() < 0.04, "{}", s.funded);
        // the lowest point of a fair day: E = −√(2/π)
        let m = v.iter().map(|d| d.low).sum::<f64>() / v.len() as f64;
        assert!(v.iter().all(|d| d.low <= d.net.min(0.0) + 1e-12) && m < -0.6 && m > -1.0, "{m}");
        let sd = (v.iter().map(|d| d.net * d.net).sum::<f64>() / v.len() as f64).sqrt();
        assert!((sd - 1.0).abs() < 0.02, "{sd}");
    }
}
