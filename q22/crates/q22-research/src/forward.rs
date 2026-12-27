//! Addendum AN: the rule that judges the frozen funding book on days that no test has seen, as corrected on 2026-12-27 before any of
//! them was read: the book moves in phases of months, and a rule made for independent days would believe in luck four times too often.

use chrono::{Days, NaiveDate};

/// first new day on which the book may be judged, and last one (2029-11-30 when the test starts on 2026-12-01)
pub const FIRST: usize = 90;
pub const LAST: usize = 1100;
pub const DEAD: f64 = -2.0;

/// What the t of `n` new days must reach for the book to be proven. Within three years, 5% of useless books get there when they move in
/// phases of 90 days like this one, 6% with phases of 180 days, 0.7% when their days are independent.
pub fn bar(n: usize) -> f64 {
    2.75 * (1095.0 / n as f64).powf(0.25)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    Proven,
    Dead,
    Open,
    /// still open at the last look: not proven, the book is dropped
    Dropped,
}

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub date: NaiveDate,
    pub n: usize,
    pub t: f64,
    pub verdict: Verdict,
}

pub fn t_stat(v: &[f64]) -> f64 {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    m / (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt() * n.sqrt()
}

/// The month ends at which a test that starts on `from` is judged: (day, number of new days).
pub fn looks(from: NaiveDate) -> Vec<(NaiveDate, usize)> {
    let mut out = vec![];
    for n in FIRST..=LAST {
        let d = from + Days::new(n as u64 - 1);
        if crate::crypto_trend::month_end(crate::crypto_trend::idx(d)) {
            out.push((d, n));
        }
    }
    out
}

/// `net`: the result of every day since `from`, in order. The first event decides: nothing is looked at after it.
pub fn judge(from: NaiveDate, net: &[f64]) -> Vec<Look> {
    let all = looks(from);
    let mut out = vec![];
    for (k, &(date, n)) in all.iter().enumerate().filter(|x| x.1 .1 <= net.len()) {
        let t = t_stat(&net[..n]);
        let verdict = if t >= bar(n) {
            Verdict::Proven
        } else if t <= DEAD {
            Verdict::Dead
        } else if k + 1 == all.len() {
            Verdict::Dropped
        } else {
            Verdict::Open
        };
        out.push(Look { date, n, t, verdict });
        if verdict != Verdict::Open {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_trend::Rng;

    fn start() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
    }

    #[test]
    fn the_calendar_and_the_bars_as_registered() {
        let l = looks(start());
        assert_eq!((l[0], l.len()), ((NaiveDate::from_ymd_opt(2027, 2, 28).unwrap(), 90), 34));
        assert_eq!(l[33], (NaiveDate::from_ymd_opt(2029, 11, 30).unwrap(), 1096));
        let b: Vec<String> = [90, 182, 365, 731, 1096].iter().map(|&n| format!("{:.2}", bar(n))).collect();
        assert_eq!(b, ["5.14", "4.31", "3.62", "3.04", "2.75"]);
    }

    #[test]
    fn the_first_event_decides() {
        // +1, −1, +1, … with a drift: t grows with the number of days
        let v = |drift: f64, n: usize| -> Vec<f64> { (0..n).map(|k| if k % 2 == 0 { 1.0 } else { -1.0 } + drift).collect() };
        assert!(judge(start(), &v(1.0, 89)).is_empty());
        let l = judge(start(), &v(1.0, 400));
        assert_eq!((l.len(), l[0].verdict), (1, Verdict::Proven));
        assert_eq!(judge(start(), &v(-1.0, 400)).last().unwrap().verdict, Verdict::Dead);
        // a small edge: open at the first looks, proven later
        let l = judge(start(), &v(0.12, 1096));
        assert!(l.len() > 5 && l[..l.len() - 1].iter().all(|x| x.verdict == Verdict::Open) && l.last().unwrap().verdict == Verdict::Proven);
        let l = judge(start(), &v(0.0, 1096));
        assert_eq!((l.len(), l[32].verdict, l[33].verdict), (34, Verdict::Open, Verdict::Dropped));
    }

    /// Shares (proven, dead) of 3,000 books without an edge whose drift changes every 90 days by ± `phase` (in daily deviations).
    fn useless(phase: f64) -> (f64, f64) {
        let mut rng = Rng(77);
        let mut gauss = || (0..12).map(|_| rng.below(1 << 30) as f64 / (1u64 << 30) as f64).sum::<f64>() - 6.0;
        let v: Vec<Verdict> = (0..3000)
            .map(|_| {
                let mut drift = 0.0;
                let net: Vec<f64> = (0..1096)
                    .map(|k| {
                        if k % 90 == 0 {
                            drift = phase * gauss();
                        }
                        drift + gauss()
                    })
                    .collect();
                judge(start(), &net).last().unwrap().verdict
            })
            .collect();
        let share = |x: Verdict| v.iter().filter(|y| **y == x).count() as f64 / v.len() as f64;
        (share(Verdict::Proven), share(Verdict::Dead))
    }

    #[test]
    fn few_useless_books_are_proven() {
        // independent days: 0.7% and 12.0% of 60,000 paths in a separate program
        let (p, q) = useless(0.0);
        assert!((0.002..0.013).contains(&p) && (0.10..0.14).contains(&q), "{p} {q}");
        // phases that double the variance of a quarter (this book's: 2.05 in 2023-26)
        let (p, _) = useless((1.0f64 / 90.0).sqrt());
        assert!((0.03..0.08).contains(&p), "{p}");
    }
}
