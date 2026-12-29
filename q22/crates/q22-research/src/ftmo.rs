//! FTMO's three accounts (Addendum AZ; rules read on 29 December 2026), for a book that is flat every night. Everything is a share of
//! the account's first balance; days are weekdays.

use crate::crypto_trend::{resample, Rng};
use crate::evaluation::{normal, uniform, Outcome};

/// What the lower limit hangs on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Under {
    FirstBalance,
    /// the highest balance of any midnight
    HighestMidnight,
    /// the highest balance after any closed trade
    HighestClose,
}

#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub name: &'static str,
    pub size: f64,
    /// $
    pub fee: f64,
    /// profit asked before the account pays anything
    pub steps: &'static [f64],
    /// trading days of each step
    pub step_days: u32,
    /// lost this far under the closed balance of the last midnight
    pub daily: f64,
    /// lost this far under `under`
    pub floor: f64,
    pub under: Under,
    /// the limit starts again after a payout
    pub again: bool,
    /// largest share of the profit made in one day, at a payout and at the end of a step
    pub best: f64,
    /// weekdays from the first trade to the payout
    pub pay_after: u32,
    pub split: f64,
    /// the fee comes back with the first payout
    pub refund: bool,
    /// weekdays without trading after a step and at a payout
    pub wait: u32,
}

/// Prices in euros on ftmo.com, at the 1.0676 dollars that the same site showed that day.
const EURO: f64 = 1.0676;
pub const INSTANT: Contract = Contract { name: "FTMO Instant, $100K", size: 100_000.0, fee: 2999.0 * EURO, steps: &[], step_days: 0, daily: 0.03, floor: 0.10, under: Under::HighestClose, again: false, best: 0.30, pay_after: 10, split: 0.9, refund: false, wait: 3 };
pub const ONE_STEP: Contract = Contract { name: "FTMO 1-Step, $100K", size: 100_000.0, fee: 499.0 * EURO, steps: &[0.10], step_days: 0, daily: 0.03, floor: 0.10, under: Under::HighestMidnight, again: true, best: 0.50, pay_after: 10, split: 0.9, refund: false, wait: 3 };
pub const TWO_STEP: Contract = Contract { name: "FTMO 2-Step, $100K", size: 100_000.0, fee: 540.0 * EURO, steps: &[0.10, 0.05], step_days: 4, daily: 0.05, floor: 0.10, under: Under::FirstBalance, again: false, best: 1.0, pay_after: 10, split: 0.8, refund: true, wait: 3 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Policy {
    /// usual result of a day at full risk
    pub risk: f64,
    /// risk is full while the distance to the limit is at least this, and falls in proportion below it; 0: always full
    pub full_at: f64,
    /// everything is closed for the day this far under its start
    pub stop: f64,
    /// smallest profit taken out
    pub pay_min: f64,
}

/// One day of a book of one unit of risk that starts and ends flat, costs included.
#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    pub net: f64,
    /// lowest value of the day, open trades included
    pub low: f64,
    /// highest balance after a closed trade, at least 0
    pub peak: f64,
    /// largest fall between two looks at the prices
    pub jump: f64,
    /// cost of closing everything at once
    pub out: f64,
}

/// Sums of days are not exact: a target is reached, and a limit too, when this close.
const TIE: f64 = 1e-9;

/// The account over these days, and its balance at the end (the limit, when it was lost).
pub fn attempt<'a>(days: impl Iterator<Item = &'a Session>, c: &Contract, p: &Policy) -> (Outcome, f64) {
    let mut o = Outcome::default();
    if c.steps.is_empty() {
        (o.pass1, o.funded) = (Some(0), Some(0));
    }
    // e: closed balance over the first one; top: the highest one that counts; best: best day since the last payout
    let (mut stage, mut e, mut top, mut best, mut since, mut idle) = (0usize, 0.0f64, 0.0f64, 0.0f64, 0u32, 0u32);
    for (n, d) in days.enumerate() {
        let n = n as u32 + 1;
        if idle > 0 {
            idle -= 1;
            continue;
        }
        let k = p.risk * if p.full_at > 0.0 { ((e - top + c.floor) / p.full_at).min(1.0) } else { 1.0 };
        let (mut r, mut low) = (k * d.net, k * d.low);
        if low <= -p.stop {
            r = (-p.stop - k * d.jump).max(low) - k * d.out;
            low = r;
            o.stops += 1;
        }
        if c.under == Under::HighestClose {
            // a closed trade raises the limit at once; taken as if it came before the lowest point of the day
            top = top.max(e + k * d.peak);
        }
        if low <= -c.daily + TIE || e + low <= top - c.floor + TIE {
            o.failed = Some((n, stage as u8));
            return (o, (e - c.daily).max(top - c.floor));
        }
        e += r;
        best = best.max(r);
        since += 1;
        if c.under != Under::FirstBalance {
            top = top.max(e);
        }
        let even = best <= c.best * e + TIE;
        if stage < c.steps.len() {
            if e >= c.steps[stage] - TIE && since >= c.step_days && even {
                stage += 1;
                if stage == 1 {
                    o.pass1 = Some(n);
                }
                if stage == c.steps.len() {
                    o.funded = Some(n);
                }
                (e, top, best, since, idle) = (0.0, 0.0, 0.0, 0, c.wait);
            }
        } else if since >= c.pay_after && e >= p.pay_min - TIE && even && (c.again || top < c.floor) {
            // the whole profit leaves; without `again` the limit stays where the highest balance put it
            o.paid += e * c.split * c.size + if o.payouts == 0 && c.refund { c.fee } else { 0.0 };
            o.payouts += 1;
            o.first_pay = o.first_pay.or(Some(n));
            (e, best, since, idle) = (0.0, 0.0, 0, c.wait);
            if c.again {
                top = 0.0;
            }
        }
    }
    (o, e)
}

pub fn rolling(days: &[Session], horizon: usize, step: usize, c: &Contract, p: &Policy) -> Vec<Outcome> {
    (0..(days.len() + 1).saturating_sub(horizon)).step_by(step).map(|s| attempt(days[s..s + horizon].iter(), c, p).0).collect()
}

/// Accounts on blocks of real days drawn at random.
pub fn bootstrap(days: &[Session], horizon: usize, block: usize, paths: usize, seed: u64, c: &Contract, p: &Policy) -> Vec<Outcome> {
    std::thread::scope(|s| {
        let h: Vec<_> = (0..4u64)
            .map(|w| {
                s.spawn(move || {
                    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (w + 1));
                    (0..paths.div_ceil(4)).map(|_| attempt(resample(days.len(), horizon, block, &mut rng).iter().map(|&i| &days[i]), c, p).0).collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// The days without `less` of their result, taken off evenly along the day.
pub fn less(days: &[Session], less: f64) -> Vec<Session> {
    days.iter().map(|d| Session { net: d.net - less, low: (d.low - less).min(d.net - less).min(0.0), peak: (d.peak - less).max(d.net - less).max(0.0), ..*d }).collect()
}

/// Days of an imagined book of yearly Sharpe `sharpe`: six trades one after the other, looked at every half-hour, days of unequal size
/// (Student, five degrees of freedom). It trades on a share `busy` of the days, on each with one unit of risk.
pub fn imagined(n: usize, sharpe: f64, busy: f64, seed: u64) -> Vec<Session> {
    const LOOKS: usize = 48;
    let mut rng = Rng(seed);
    (0..n)
        .map(|_| {
            if busy < 1.0 && uniform(&mut rng) >= busy {
                return Session::default();
            }
            let chi: f64 = (0..5).map(|_| normal(&mut rng).powi(2)).sum();
            let size = (3.0f64 / 5.0).sqrt() / (chi / 5.0).sqrt() / (LOOKS as f64).sqrt();
            let mean = sharpe / (260.0 * busy).sqrt() / LOOKS as f64;
            let mut d = Session::default();
            for i in 1..=LOOKS {
                let step = mean + size * normal(&mut rng);
                d.net += step;
                d.low = d.low.min(d.net);
                d.jump = d.jump.max(-step);
                if i % (LOOKS / 6) == 0 {
                    d.peak = d.peak.max(d.net);
                }
            }
            d
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::evaluation::summary_of;

    const P: Policy = Policy { risk: 0.01, full_at: 0.0, stop: 0.02, pay_min: 0.005 };
    fn d(net: f64) -> Session {
        Session { net, low: net.min(0.0), peak: net.max(0.0), ..Default::default() }
    }

    #[test]
    fn instant_pays_and_its_limit_stays_up() {
        // +0.5% a day: paid on the tenth weekday, 5% × 90%; three days out; again ten days later
        let up = [d(0.5); 23];
        let (o, left) = attempt(up.iter(), &INSTANT, &P);
        assert_eq!((o.payouts, o.first_pay, left), (2, Some(10), 0.0));
        assert!((o.paid - 9_000.0).abs() < 1e-6, "{}", o.paid);
        // after 5% of profit taken out, five days at −1% lose the account; nine are not enough before
        let v: Vec<Session> = [d(0.5); 10].into_iter().chain([d(-1.0); 12]).collect();
        assert_eq!(attempt(v.iter(), &INSTANT, &P).0.failed, Some((18, 0)));
        assert_eq!(attempt([d(-1.0); 9].iter(), &INSTANT, &P).0.failed, None);
        assert_eq!(attempt([d(-1.0); 10].iter(), &INSTANT, &P).0.failed, Some((10, 0)));
    }

    #[test]
    fn one_big_day_waits_for_the_others() {
        // 2% then 0.2% a day: 30% of the profit is reached at 6.67%, on the 25th day
        let v: Vec<Session> = [d(2.0)].into_iter().chain([d(0.2); 40]).collect();
        let (o, _) = attempt(v.iter(), &INSTANT, &P);
        assert_eq!(o.first_pay, Some(25));
        // above 10% nothing can be taken out any more
        let v: Vec<Session> = [d(4.0)].into_iter().chain([d(0.6); 40]).collect();
        assert_eq!(attempt(v.iter(), &INSTANT, &P).0.payouts, 0);
    }

    #[test]
    fn a_closed_trade_raises_the_limit_within_the_day() {
        // the morning closed at +2%, the day ends flat: the limit is at −8%
        let v = [Session { net: 0.0, low: -0.1, peak: 2.0, ..Default::default() }, d(-1.0), d(-1.0), d(-1.0), d(-1.0), d(-1.0), d(-1.0), d(-1.0), d(-1.0)];
        assert_eq!(attempt(v.iter(), &INSTANT, &P).0.failed, Some((9, 0)));
        assert_eq!(attempt(v.iter(), &TWO_STEP, &P).0.failed, None);
    }

    #[test]
    fn stop_daily_limit_and_brake() {
        // out at −2% plus the fall between two looks; a fall of 1.5% in one step breaks the 3%
        let bad = |jump: f64| Session { net: -4.0, low: -4.5, jump, out: 0.1, peak: 0.0 };
        let (o, left) = attempt([bad(0.5)].iter(), &INSTANT, &P);
        assert!(o.failed.is_none() && o.stops == 1 && (left + 0.026).abs() < 1e-12, "{left}");
        assert_eq!(attempt([bad(1.5)].iter(), &INSTANT, &P).0.failed, Some((1, 0)));
        assert_eq!(attempt([bad(1.5)].iter(), &TWO_STEP, &P).0.failed, None);
        // with the brake each day takes a fifth of what is left
        let (o, left) = attempt([d(-1.0); 40].iter(), &INSTANT, &Policy { full_at: 0.05, ..P });
        assert!(o.failed.is_none() && left < -0.099, "{left}");
    }

    #[test]
    fn the_other_two_accounts() {
        // 2-Step: +10% in ten days, three out, +5% in five, three out, ten to the first payout: 10% × 80% and the fee
        let (o, _) = attempt([d(1.0); 31].iter(), &TWO_STEP, &P);
        assert_eq!((o.pass1, o.funded, o.first_pay), (Some(10), Some(18), Some(31)));
        assert!((o.paid - 8_000.0 - TWO_STEP.fee).abs() < 1e-6);
        // 1-Step: the limit follows the evening's balance and starts again after a payout
        let v: Vec<Session> = [d(1.0); 23].into_iter().chain([d(0.0); 3]).chain([d(-1.0); 9]).collect();
        let (o, left) = attempt(v.iter(), &ONE_STEP, &P);
        assert!(o.funded == Some(10) && o.payouts == 1 && o.failed.is_none() && (left + 0.09).abs() < 1e-9, "{o:?} {left}");
        assert!((o.paid - 9_000.0).abs() < 1e-6);
    }

    #[test]
    fn without_an_average_the_firm_pays_what_the_account_loses() {
        let v = imagined(300_000, 0.0, 1.0, 9);
        let (m, sd) = (v.iter().map(|d| d.net).sum::<f64>() / v.len() as f64, (v.iter().map(|d| d.net * d.net).sum::<f64>() / v.len() as f64).sqrt());
        assert!(m.abs() < 0.01 && (sd - 1.0).abs() < 0.02, "{m} {sd}");
        let mut rng = Rng(5);
        let p = Policy { risk: 0.003, full_at: 0.0, stop: 0.029, pay_min: 0.005 };
        let r: Vec<(Outcome, f64)> = (0..6000).map(|_| attempt(resample(v.len(), 2500, 20, &mut rng).iter().map(|&i| &v[i]), &INSTANT, &p)).collect();
        let n = r.len() as f64;
        let (paid, left) = (r.iter().map(|x| x.0.paid).sum::<f64>() / n / INSTANT.size / INSTANT.split, r.iter().map(|x| x.1).sum::<f64>() / n);
        // a fair game: what left the account on average is what it is short of at the end
        assert!((paid + left).abs() < 0.003, "{paid} {left}");
        // a book that trades on some days only: one unit of risk on each of them, the Sharpe ratio asked for
        let b = imagined(300_000, 1.0, 0.4, 9);
        let on: Vec<f64> = b.iter().filter(|d| d.net != 0.0).map(|d| d.net).collect();
        let m = b.iter().map(|d| d.net).sum::<f64>() / b.len() as f64;
        let sd = (b.iter().map(|d| (d.net - m).powi(2)).sum::<f64>() / b.len() as f64).sqrt();
        assert!((on.len() as f64 / 300_000.0 - 0.4).abs() < 0.01 && (m / sd * 260f64.sqrt() - 1.0).abs() < 0.06, "{}", m / sd * 260f64.sqrt());
        let s = summary_of(&r.iter().map(|x| x.0).collect::<Vec<_>>(), INSTANT.fee);
        assert!((s.ev - (s.paid - INSTANT.fee)).abs() < 1e-6);
    }
}
