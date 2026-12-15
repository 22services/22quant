//! Prop-firm objective (research/PREREGISTRATION.md, Addendum L and later).
//!
//! Every leg is flat by 16:45 ET (LucidFlex). Each leg is a per-session dollar P&L for one micro
//! contract with costs ($0.75/side commission + 1 tick slippage/side), plus its worst open loss (MAE)
//! so the intraday drawdown can be checked. `lucid_flex` runs the evaluation *and* the funded
//! account with payouts, and returns the expected dollars per evaluation bought.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde_json::{json, Value};

use crate::pair::Pair;

pub const COMMISSION_SIDE: f64 = 0.75;

#[derive(Clone, Copy, Debug)]
pub struct Micro {
    pub usd_per_point: f64,
    pub tick_usd: f64,
}
pub const MNQ: Micro = Micro { usd_per_point: 2.0, tick_usd: 0.5 };
pub const MES: Micro = Micro { usd_per_point: 5.0, tick_usd: 1.25 };

/// One overnight trade for one micro contract.
#[derive(Clone, Copy, Debug)]
pub struct Night {
    pub pnl: f64,
    /// worst open P&L during the hold (≤ 0), costs included
    pub mae: f64,
    /// return of the *previous* RTH session (09:30 → 16:00), NaN if unknown
    pub prev_rth: f64,
}

/// K1 / L1: long from the first bar at/after 18:01 ET to the close of the last bar at/before 09:29 ET.
pub fn overnight_usd(p: &Pair, x: usize, m: Micro) -> BTreeMap<NaiveDate, Night> {
    overnight_usd_c(p, x, m, COMMISSION_SIDE)
}

pub fn overnight_usd_c(p: &Pair, x: usize, m: Micro, commission: f64) -> BTreeMap<NaiveDate, Night> {
    let cost = 2.0 * (commission + m.tick_usd);
    let mut out = BTreeMap::new();
    let mut prev_rth = f64::NAN;
    for day in &p.days {
        let (a, b) = (day.start, day.end);
        let this_rth = match day.rth_start {
            Some(s) if day.rth_end > s => p.px[x][day.rth_end - 1].c / p.px[x][s].o - 1.0,
            _ => f64::NAN,
        };
        let i0 = (a..b).find(|&i| p.sm[i] >= 1);
        let i1 = (a..b).rev().find(|&i| p.sm[i] <= 929);
        if let (Some(i0), Some(i1)) = (i0, i1) {
            if i1 > i0 && p.sm[i0] <= 120 && p.sm[i1] >= 900 {
                let e = p.px[x][i0].o;
                let low = (i0..=i1).map(|i| p.px[x][i].l).fold(f64::INFINITY, f64::min);
                let pnl = (p.px[x][i1].c - e) * m.usd_per_point - cost;
                let mae = ((low - e) * m.usd_per_point - cost).min(0.0);
                out.insert(day.date, Night { pnl, mae, prev_rth });
            }
        }
        prev_rth = this_rth;
    }
    out
}

/// Value of a daily series on the last date strictly before `d`.
pub fn prior(s: &BTreeMap<NaiveDate, f64>, d: NaiveDate) -> Option<f64> {
    s.range(..d).next_back().map(|(_, v)| *v)
}

/// One session of the combined book: overnight leg first (with MAE), then the RTH leg.
#[derive(Clone, Copy, Debug, Default)]
pub struct Session {
    pub date: Option<NaiveDate>,
    pub on: f64,
    pub on_mae: f64,
    pub rth: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub fee: f64,
    pub target: f64,
    pub max_loss: f64,
    pub lock_at: f64,
    pub consistency: f64,
    pub payout_days: usize,
    pub payout_day_min: f64,
    pub payout_min: f64,
    pub payout_cap: f64,
    pub payout_frac: f64,
    pub split: f64,
    pub max_payouts: usize,
}

/// LucidFlex 50K (Addendum L sources).
pub const LUCID_FLEX_50K: Rules = Rules {
    fee: 127.0,
    target: 3000.0,
    max_loss: 2000.0,
    lock_at: 100.0,
    consistency: 0.40,
    payout_days: 5,
    payout_day_min: 150.0,
    payout_min: 500.0,
    payout_cap: 2000.0,
    payout_frac: 0.5,
    split: 0.9,
    max_payouts: 5,
};

#[derive(Clone, Debug)]
pub struct Attempt {
    pub passed: bool,
    pub eval_days: usize,
    pub payouts: Vec<f64>,
    /// "eval_fail", "eval_open", "funded_fail", "funded_open", "max_payouts"
    pub end: &'static str,
}

impl Attempt {
    pub fn net(&self, r: &Rules) -> f64 {
        r.split * self.payouts.iter().sum::<f64>() - r.fee
    }
}

/// Run one evaluation starting at `s`, then the funded account, for at most `horizon` sessions.
pub fn attempt(days: &[Session], s: usize, horizon: usize, r: &Rules) -> Attempt {
    let end = (s + horizon).min(days.len());
    // ── evaluation
    let (mut bal, mut peak, mut best) = (0.0f64, 0.0f64, 0.0f64);
    let mut k = s;
    let mut passed = false;
    while k < end {
        let d = days[k];
        k += 1;
        let floor = (peak - r.max_loss).min(r.lock_at);
        if bal + d.on_mae <= floor {
            return Attempt { passed: false, eval_days: k - s, payouts: vec![], end: "eval_fail" };
        }
        bal += d.on;
        if bal + d.rth.min(0.0) <= floor {
            return Attempt { passed: false, eval_days: k - s, payouts: vec![], end: "eval_fail" };
        }
        bal += d.rth;
        best = best.max(d.on + d.rth);
        peak = peak.max(bal);
        if bal >= r.target && best <= r.consistency * bal {
            passed = true;
            break;
        }
    }
    let eval_days = k - s;
    if !passed {
        return Attempt { passed: false, eval_days, payouts: vec![], end: "eval_open" };
    }
    // ── funded
    let (mut bal, mut peak) = (0.0f64, 0.0f64);
    let mut locked_after_payout = false;
    let (mut good_days, mut cycle) = (0usize, 0.0f64);
    let mut payouts = vec![];
    while k < end {
        let d = days[k];
        k += 1;
        let floor = if locked_after_payout { r.lock_at } else { (peak - r.max_loss).min(r.lock_at) };
        if bal + d.on_mae <= floor || bal + d.on + d.rth.min(0.0) <= floor {
            return Attempt { passed, eval_days, payouts, end: "funded_fail" };
        }
        let pnl = d.on + d.rth;
        bal += pnl;
        peak = peak.max(bal);
        cycle += pnl;
        if pnl >= r.payout_day_min {
            good_days += 1;
        }
        if good_days >= r.payout_days && cycle > 0.0 {
            let req = (r.payout_frac * bal).min(r.payout_cap);
            if req >= r.payout_min {
                payouts.push(req);
                bal -= req;
                locked_after_payout = true;
                good_days = 0;
                cycle = 0.0;
                if payouts.len() >= r.max_payouts {
                    return Attempt { passed, eval_days, payouts, end: "max_payouts" };
                }
            }
        }
    }
    Attempt { passed, eval_days, payouts, end: "funded_open" }
}

/// Start an attempt every `every` sessions in [from, to) (start dates), each running at most
/// `horizon` sessions but never past `stop` (no look into a later window).
pub fn ev(days: &[Session], from: NaiveDate, to: NaiveDate, stop: NaiveDate, every: usize, horizon: usize, r: &Rules) -> Value {
    let cut = days.iter().position(|d| d.date.unwrap() >= stop).unwrap_or(days.len());
    let book = &days[..cut];
    let starts: Vec<usize> = (0..book.len()).filter(|&i| book[i].date.unwrap() >= from && book[i].date.unwrap() < to).step_by(every).filter(|&i| i + horizon <= book.len()).collect();
    let atts: Vec<Attempt> = starts.iter().map(|&s| attempt(book, s, horizon, r)).collect();
    let n = atts.len().max(1) as f64;
    let net: Vec<f64> = atts.iter().map(|a| a.net(r)).collect();
    let mean = net.iter().sum::<f64>() / n;
    let sd = (net.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
    let count = |e: &str| atts.iter().filter(|a| a.end == e).count();
    let mut pd: Vec<usize> = atts.iter().filter(|a| a.passed).map(|a| a.eval_days).collect();
    pd.sort_unstable();
    json!({
        "attempts": atts.len(),
        "pass_rate": atts.iter().filter(|a| a.passed).count() as f64 / n,
        "any_payout": atts.iter().filter(|a| !a.payouts.is_empty()).count() as f64 / n,
        "mean_payouts": atts.iter().map(|a| a.payouts.len() as f64).sum::<f64>() / n,
        "mean_paid_usd": atts.iter().map(|a| r.split * a.payouts.iter().sum::<f64>()).sum::<f64>() / n,
        "ev_per_eval": mean,
        "ev_sd": sd,
        "median_days_to_pass": pd.get(pd.len() / 2),
        "ends": {"eval_fail": count("eval_fail"), "eval_open": count("eval_open"), "funded_fail": count("funded_fail"), "funded_open": count("funded_open"), "max_payouts": count("max_payouts")},
        "from": from.to_string(), "to": to.to_string(), "horizon": horizon, "every": every,
    })
}

/// Daily-dollar statistics of a leg (annualised Sharpe, t) inside [from, to].
pub fn sharpe(s: &BTreeMap<NaiveDate, f64>, from: NaiveDate, to: NaiveDate) -> Value {
    let v: Vec<f64> = s.range(from..=to).map(|(_, x)| *x).collect();
    let n = v.len() as f64;
    if n < 20.0 {
        return json!({"n": v.len()});
    }
    let m = v.iter().sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let sr = m / sd * 252f64.sqrt();
    let years = n / 252.0;
    let mut eq = 0.0f64;
    let mut pk = 0.0f64;
    let mut dd = 0.0f64;
    for x in &v {
        eq += x;
        pk = pk.max(eq);
        dd = dd.min(eq - pk);
    }
    json!({"n": v.len(), "mean_usd": m, "sharpe": sr, "t": sr * years.sqrt(), "total_usd": eq, "maxdd_usd": dd, "usd_per_year": m * 252.0})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(i: usize) -> Session {
        Session { date: NaiveDate::from_ymd_opt(2020, 1, 1).map(|x| x + chrono::Duration::days(i as i64)), ..Default::default() }
    }

    #[test]
    fn eval_passes_with_consistency_and_pays_out() {
        // 10 days of +400 → passes on day 8 (3,200 ≥ 3,000 and best 400 ≤ 40%·3,200), then funded
        let mut days: Vec<Session> = (0..60).map(d).collect();
        for x in days.iter_mut() {
            x.rth = 400.0;
        }
        let a = attempt(&days, 0, 60, &LUCID_FLEX_50K);
        assert!(a.passed);
        assert_eq!(a.eval_days, 8);
        // funded: after 5 days of +400 → balance 2,000 → payout 1,000
        assert_eq!(a.payouts[0], 1000.0);
        assert_eq!(a.end, "max_payouts");
    }

    #[test]
    fn consistency_blocks_one_big_day() {
        let mut days: Vec<Session> = (0..5).map(d).collect();
        days[0].rth = 3000.0;
        let a = attempt(&days, 0, 5, &LUCID_FLEX_50K);
        assert!(!a.passed); // best day 100% of profit
    }

    #[test]
    fn intraday_mae_breaches() {
        let mut days: Vec<Session> = (0..3).map(d).collect();
        days[0].on_mae = -2000.0;
        days[0].on = 50.0;
        let a = attempt(&days, 0, 3, &LUCID_FLEX_50K);
        assert_eq!(a.end, "eval_fail");
    }

    #[test]
    fn floor_locks_at_plus_100_after_payout() {
        // funded: 5 × 300 → bal 1,500 → payout 750 → bal 750, floor 100; a −700 day breaches
        let mut days: Vec<Session> = (0..30).map(d).collect();
        for x in days.iter_mut().take(8) {
            x.rth = 400.0; // pass on day 8
        }
        for x in days.iter_mut().skip(8).take(5) {
            x.rth = 300.0;
        }
        days[13].rth = -700.0;
        let a = attempt(&days, 0, 30, &LUCID_FLEX_50K);
        assert_eq!(a.payouts, vec![750.0]);
        assert_eq!(a.end, "funded_fail");
    }
}

// ───────────────────────────── Addendum L runner ─────────────────────────────

pub fn load_daily(path: &std::path::Path) -> anyhow::Result<BTreeMap<NaiveDate, f64>> {
    crate::trend::load(path)
}

/// P3 daily $ P&L (one file per window), merged by date.
pub fn load_p3(files: &[&std::path::Path]) -> BTreeMap<NaiveDate, f64> {
    let mut out = BTreeMap::new();
    for f in files {
        let Ok(t) = std::fs::read_to_string(f) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
        for x in v["daily_pnl"].as_array().into_iter().flatten() {
            if let (Some(d), Some(p)) = (x[0].as_str().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()), x[1].as_f64()) {
                out.entry(d).or_insert(p);
            }
        }
    }
    out
}

pub type Weight<'a> = Box<dyn Fn(NaiveDate, &Night) -> f64 + 'a>;

/// Build the session list for a book: `n_nq`/`n_es` micro contracts scaled by `w` (rounded), and
/// `k_p3` units of P3.
pub fn book(nq: &BTreeMap<NaiveDate, Night>, es: &BTreeMap<NaiveDate, Night>, p3: &BTreeMap<NaiveDate, f64>, w: &Weight, n_nq: usize, n_es: usize, k_p3: f64) -> Vec<Session> {
    let mut dates: Vec<NaiveDate> = nq.keys().chain(es.keys()).copied().collect();
    if k_p3 > 0.0 {
        dates.extend(p3.keys().copied());
    }
    dates.sort_unstable();
    dates.dedup();
    dates
        .into_iter()
        .map(|d| {
            let mut s = Session { date: Some(d), ..Default::default() };
            for (legs, n) in [(nq, n_nq), (es, n_es)] {
                if let Some(x) = legs.get(&d) {
                    let c = (n as f64 * w(d, x)).round();
                    s.on += c * x.pnl;
                    s.on_mae += c * x.mae;
                }
            }
            s.rth = k_p3 * p3.get(&d).copied().unwrap_or(0.0);
            s
        })
        .collect()
}

pub fn leg_series(n: &BTreeMap<NaiveDate, Night>, w: &Weight) -> BTreeMap<NaiveDate, f64> {
    n.iter().map(|(d, x)| (*d, w(*d, x) * x.pnl)).collect()
}

/// What daily Sharpe and size a book needs under the rules: i.i.d. Gaussian daily P&L with
/// annual Sharpe `sr` and daily standard deviation `sigma` ($), `n` simulated accounts.
pub fn synthetic_ev(sr: f64, sigma: f64, horizon: usize, n: usize, seed: u64, r: &Rules) -> (f64, f64, f64) {
    use rand::{Rng, SeedableRng};
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let mu = sr / 252f64.sqrt() * sigma;
    let (mut ev, mut pass, mut paid) = (0.0, 0.0, 0.0);
    for _ in 0..n {
        let days: Vec<Session> = (0..horizon)
            .map(|_| {
                // Box–Muller
                let (u1, u2): (f64, f64) = (rng.gen::<f64>().max(1e-12), rng.gen());
                let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
                Session { date: None, on: 0.0, on_mae: 0.0, rth: mu + sigma * z }
            })
            .collect();
        let a = attempt(&days, 0, horizon, r);
        ev += a.net(r);
        pass += a.passed as u8 as f64;
        paid += a.payouts.len() as f64;
    }
    (ev / n as f64, pass / n as f64, paid / n as f64)
}

// ───────────────────────────── Addendum M ─────────────────────────────

#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub name: &'static str,
    pub yahoo: &'static str,
    pub usd_per_point: f64,
    pub tick_usd: f64,
    pub commission: f64,
}

const fn k(name: &'static str, yahoo: &'static str, usd_per_point: f64, tick_usd: f64, commission: f64) -> Contract {
    Contract { name, yahoo, usd_per_point, tick_usd, commission }
}

/// Lucid's approved products (help article 11508978, Aug 2026), micro where one exists.
pub const CONTRACTS: [Contract; 21] = [
    k("MES", "ES", 5.0, 1.25, 0.50),
    k("MNQ", "NQ", 2.0, 0.50, 0.50),
    k("M2K", "RTY", 5.0, 0.50, 0.50),
    k("MYM", "YM", 0.5, 0.50, 0.50),
    k("MGC", "GC", 10.0, 1.0, 0.80),
    k("SIL", "SI", 1000.0, 5.0, 1.60),
    k("MCL", "CL", 100.0, 1.0, 0.50),
    k("QG", "NG", 2500.0, 12.5, 1.30),
    k("HG", "HG", 25000.0, 12.5, 2.30),
    k("PL", "PL", 50.0, 5.0, 2.30),
    k("6E", "6E", 125000.0, 6.25, 2.40),
    k("6J", "6J", 12_500_000.0, 6.25, 2.40),
    k("6A", "6A", 100000.0, 5.0, 2.40),
    k("6B", "6B", 62500.0, 6.25, 2.40),
    k("6C", "6C", 100000.0, 5.0, 2.40),
    k("6S", "6S", 125000.0, 6.25, 2.40),
    k("ZC", "ZC", 50.0, 12.5, 2.80),
    k("ZS", "ZS", 50.0, 12.5, 2.80),
    k("ZW", "ZW", 50.0, 12.5, 2.80),
    k("LE", "LE", 400.0, 10.0, 2.80),
    k("HE", "HE", 400.0, 10.0, 2.80),
];

#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub o: f64,
    pub h: f64,
    pub l: f64,
    pub c: f64,
}

/// Daily OHLC with the registered sanity filter.
pub fn load_bars(path: &std::path::Path) -> anyhow::Result<BTreeMap<NaiveDate, Bar>> {
    let t = std::fs::read_to_string(path)?;
    Ok(t.lines()
        .skip(1)
        .filter_map(|l| {
            let v: Vec<&str> = l.split(',').collect();
            let d = NaiveDate::parse_from_str(v.first()?, "%Y-%m-%d").ok()?;
            let f = |i: usize| v.get(i)?.parse::<f64>().ok();
            let b = Bar { o: f(1)?, h: f(2)?, l: f(3)?, c: f(4)? };
            let ok = b.o > 0.0 && b.c > 0.0 && b.h >= b.l && !(b.o == b.h && b.h == b.l && b.l == b.c) && (b.c / b.o - 1.0).abs() <= 0.15 && b.l <= b.o.min(b.c) * 1.0001 && b.h >= b.o.max(b.c) * 0.9999;
            ok.then_some((d, b))
        })
        .collect())
}

/// One position-day for one contract: P&L and MAE ($, costs included), direction ±1.
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub pnl: f64,
    pub mae: f64,
}

/// Trend leg (M2): direction = sign of the trailing 252-session Σ log(C/O), known before the session.
/// Returns per-date (signed 1-contract P&L and MAE) and the unsigned 1-contract long P&L (for σ̂).
pub fn trend_leg(bars: &BTreeMap<NaiveDate, Bar>, c: &Contract, lookback: usize) -> BTreeMap<NaiveDate, (Leg, f64)> {
    let cost = 2.0 * (c.commission + c.tick_usd);
    let v: Vec<(NaiveDate, Bar)> = bars.iter().map(|(d, b)| (*d, *b)).collect();
    let lr: Vec<f64> = v.iter().map(|(_, b)| (b.c / b.o).ln()).collect();
    let mut out = BTreeMap::new();
    let mut acc = 0.0;
    for t in 0..v.len() {
        if t >= lookback {
            let dir = if acc > 0.0 { 1.0 } else if acc < 0.0 { -1.0 } else { 0.0 };
            let b = v[t].1;
            let long = (b.c - b.o) * c.usd_per_point;
            let pnl = dir * long - cost;
            let mae = if dir > 0.0 { (b.l - b.o) * c.usd_per_point } else { (b.o - b.h) * c.usd_per_point } - cost;
            if dir != 0.0 {
                out.insert(v[t].0, (Leg { pnl, mae: mae.min(0.0) }, long));
            }
            acc -= lr[t - lookback];
        }
        acc += lr[t];
    }
    out
}

/// Contracts for a dollar budget: round(B / σ̂), σ̂ = std of the previous `n` 1-contract P&Ls.
pub fn sized<T: Copy>(series: &BTreeMap<NaiveDate, T>, raw: impl Fn(&T) -> f64, budget: f64, n: usize, cap: f64) -> BTreeMap<NaiveDate, f64> {
    let v: Vec<(NaiveDate, f64)> = series.iter().map(|(d, x)| (*d, raw(x))).collect();
    let mut out = BTreeMap::new();
    for t in n..v.len() {
        let w = &v[t - n..t];
        let m = w.iter().map(|x| x.1).sum::<f64>() / n as f64;
        let sd = (w.iter().map(|x| (x.1 - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
        if sd > 0.0 && budget > 0.0 {
            out.insert(v[t].0, (budget / sd).round().min(cap));
        }
    }
    out
}

/// A sized leg: per date, (1-contract P&L, 1-contract MAE, contracts).
pub struct SizedLeg {
    pub name: String,
    pub family: &'static str,
    pub days: BTreeMap<NaiveDate, (Leg, f64)>,
}

impl SizedLeg {
    pub fn usd(&self) -> BTreeMap<NaiveDate, f64> {
        self.days.iter().map(|(d, (l, n))| (*d, n * l.pnl)).collect()
    }
}

/// Size a leg of (Leg, raw-for-σ̂) to a dollar budget.
pub fn size_leg(name: &str, family: &'static str, legs: &BTreeMap<NaiveDate, (Leg, f64)>, budget: f64) -> SizedLeg {
    let n = sized(legs, |x| x.1, budget, 20, 10.0);
    SizedLeg { name: name.into(), family, days: legs.iter().filter_map(|(d, (l, _))| n.get(d).filter(|c| **c > 0.0).map(|c| (*d, (*l, *c)))).collect() }
}

/// Combined sessions: every leg's P&L and MAE go in the Globex part (conservative: MAEs add), P3 in RTH.
/// `calendar`: every session date of the book (flat sessions count as 0 — an account's life and the
/// Sharpe are measured in calendar sessions, not in traded sessions; bug fix D-N1).
pub fn sessions(legs: &[&SizedLeg], p3: &BTreeMap<NaiveDate, f64>, k3: f64, from: NaiveDate, calendar: &[NaiveDate]) -> Vec<Session> {
    let mut m: BTreeMap<NaiveDate, Session> = calendar.iter().filter(|d| **d >= from).map(|d| (*d, Session { date: Some(*d), ..Default::default() })).collect();
    for l in legs {
        for (d, (x, n)) in l.days.range(from..) {
            let s = m.entry(*d).or_insert(Session { date: Some(*d), ..Default::default() });
            s.on += n * x.pnl;
            s.on_mae += n * x.mae;
        }
    }
    if k3 > 0.0 {
        for (d, v) in p3.range(from..) {
            m.entry(*d).or_insert(Session { date: Some(*d), ..Default::default() }).rth += k3 * v;
        }
    }
    m.into_values().collect()
}

pub fn session_usd(s: &[Session]) -> BTreeMap<NaiveDate, f64> {
    s.iter().map(|x| (x.date.unwrap(), x.on + x.rth)).collect()
}

// ───────────────────────────── Addendum N ─────────────────────────────

/// Long hold from the first bar at/after 18:01 ET to the close of the last bar at/before `exit_sm`
/// (session minutes since 18:00; 929 = 09:29, 1319 = 15:59), every session, 1 contract.
pub fn hold_usd(p: &Pair, x: usize, m: Micro, commission: f64, exit_sm: u16) -> BTreeMap<NaiveDate, (Leg, f64)> {
    let cost = 2.0 * (commission + m.tick_usd);
    let mut out = BTreeMap::new();
    for day in &p.days {
        let (a, b) = (day.start, day.end);
        let i0 = (a..b).find(|&i| p.sm[i] >= 1);
        let i1 = (a..b).rev().find(|&i| p.sm[i] <= exit_sm);
        if let (Some(i0), Some(i1)) = (i0, i1) {
            if i1 > i0 && p.sm[i0] <= 120 && p.sm[i1] + 30 >= exit_sm {
                let e = p.px[x][i0].o;
                let low = (i0..=i1).map(|i| p.px[x][i].l).fold(f64::INFINITY, f64::min);
                let pnl = (p.px[x][i1].c - e) * m.usd_per_point - cost;
                out.insert(day.date, (Leg { pnl, mae: ((low - e) * m.usd_per_point - cost).min(0.0) }, pnl));
            }
        }
    }
    out
}

/// NYSE calendar flags from a list of NYSE trading days: (turn-of-month, pre-holiday).
pub fn calendar_flags(nyse: &[NaiveDate]) -> BTreeMap<NaiveDate, (bool, bool)> {
    use chrono::{Datelike, Weekday};
    let set: std::collections::BTreeSet<NaiveDate> = nyse.iter().copied().collect();
    let last = *nyse.last().unwrap();
    let mut out = BTreeMap::new();
    let mut rank = 0usize;
    for (i, d) in nyse.iter().enumerate() {
        rank = if i > 0 && nyse[i - 1].month() == d.month() { rank + 1 } else { 1 };
        let last_of_month = i + 1 < nyse.len() && nyse[i + 1].month() != d.month();
        let tom = last_of_month || rank <= 3;
        let mut nxt = d.succ_opt().unwrap();
        while matches!(nxt.weekday(), Weekday::Sat | Weekday::Sun) {
            nxt = nxt.succ_opt().unwrap();
        }
        let pre_hol = nxt <= last && !set.contains(&nxt);
        out.insert(*d, (tom, pre_hol));
    }
    out
}

/// Size on all sessions, then keep only the sessions where `keep` holds.
pub fn size_filtered(name: &str, family: &'static str, all: &BTreeMap<NaiveDate, (Leg, f64)>, budget: f64, keep: &dyn Fn(NaiveDate) -> bool) -> SizedLeg {
    let mut s = size_leg(name, family, all, budget);
    s.days.retain(|d, _| keep(*d));
    s
}

// ───────────────────────────── Addendum O ─────────────────────────────

/// One session of a single-instrument book before sizing: 1-contract P&L/MAE, σ̂ known before
/// the session, and a weight (0 = flat).
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub date: NaiveDate,
    pub pnl: f64,
    pub mae: f64,
    pub sigma: f64,
    pub w: f64,
}

/// Units from an every-session 1-contract series (σ̂ = std of the previous 20 sessions).
pub fn units(all: &BTreeMap<NaiveDate, (Leg, f64)>, weight: &dyn Fn(NaiveDate) -> f64) -> Vec<Unit> {
    let v: Vec<(NaiveDate, Leg)> = all.iter().map(|(d, x)| (*d, x.0)).collect();
    (20..v.len())
        .map(|t| {
            let w = &v[t - 20..t];
            let m = w.iter().map(|x| x.1.pnl).sum::<f64>() / 20.0;
            let sd = (w.iter().map(|x| (x.1.pnl - m).powi(2)).sum::<f64>() / 19.0).sqrt();
            Unit { date: v[t].0, pnl: v[t].1.pnl, mae: v[t].1.mae, sigma: sd, w: weight(v[t].0) }
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub kappa: f64,
    pub b_max: f64,
}

fn contracts(u: &Unit, cushion: f64, p: &Policy) -> f64 {
    contracts_cap(u, cushion, p, 10.0)
}

fn contracts_cap(u: &Unit, cushion: f64, p: &Policy, cap: f64) -> f64 {
    let b = p.b_max.min(p.kappa * cushion.max(0.0));
    if u.sigma <= 0.0 { 0.0 } else { (u.w * b / u.sigma).round().clamp(0.0, cap) }
}

/// `attempt` with barrier-aware sizing (same rules and order of checks).
pub fn attempt_policy(units: &[Unit], s: usize, horizon: usize, r: &Rules, p: &Policy) -> Attempt {
    let end = (s + horizon).min(units.len());
    let (mut bal, mut peak, mut best) = (0.0f64, 0.0f64, 0.0f64);
    let mut k = s;
    let mut passed = false;
    while k < end {
        let u = units[k];
        k += 1;
        let floor = (peak - r.max_loss).min(r.lock_at);
        let c = contracts(&u, bal - floor, p);
        if bal + c * u.mae <= floor {
            return Attempt { passed: false, eval_days: k - s, payouts: vec![], end: "eval_fail" };
        }
        bal += c * u.pnl;
        best = best.max(c * u.pnl);
        peak = peak.max(bal);
        if bal >= r.target && best <= r.consistency * bal {
            passed = true;
            break;
        }
    }
    let eval_days = k - s;
    if !passed {
        return Attempt { passed: false, eval_days, payouts: vec![], end: "eval_open" };
    }
    let (mut bal, mut peak) = (0.0f64, 0.0f64);
    let mut locked = false;
    let (mut good, mut cycle) = (0usize, 0.0f64);
    let mut payouts = vec![];
    while k < end {
        let u = units[k];
        k += 1;
        let floor = if locked { r.lock_at } else { (peak - r.max_loss).min(r.lock_at) };
        let c = contracts(&u, bal - floor, p);
        if bal + c * u.mae <= floor {
            return Attempt { passed, eval_days, payouts, end: "funded_fail" };
        }
        let pnl = c * u.pnl;
        bal += pnl;
        peak = peak.max(bal);
        cycle += pnl;
        if pnl >= r.payout_day_min {
            good += 1;
        }
        if good >= r.payout_days && cycle > 0.0 {
            let req = (r.payout_frac * bal).min(r.payout_cap);
            if req >= r.payout_min {
                payouts.push(req);
                bal -= req;
                locked = true;
                good = 0;
                cycle = 0.0;
                if payouts.len() >= r.max_payouts {
                    return Attempt { passed, eval_days, payouts, end: "max_payouts" };
                }
            }
        }
    }
    Attempt { passed, eval_days, payouts, end: "funded_open" }
}

pub fn ev_policy(units: &[Unit], from: NaiveDate, to: NaiveDate, stop: NaiveDate, every: usize, horizon: usize, r: &Rules, p: &Policy) -> Value {
    let cut = units.iter().position(|u| u.date >= stop).unwrap_or(units.len());
    let book = &units[..cut];
    let starts: Vec<usize> = (0..book.len()).filter(|&i| book[i].date >= from && book[i].date < to).step_by(every).filter(|&i| i + horizon <= book.len()).collect();
    let atts: Vec<Attempt> = starts.iter().map(|&s| attempt_policy(book, s, horizon, r, p)).collect();
    let n = atts.len().max(1) as f64;
    let net: Vec<f64> = atts.iter().map(|a| a.net(r)).collect();
    let mean = net.iter().sum::<f64>() / n;
    let count = |e: &str| atts.iter().filter(|a| a.end == e).count();
    json!({
        "attempts": atts.len(),
        "pass_rate": atts.iter().filter(|a| a.passed).count() as f64 / n,
        "any_payout": atts.iter().filter(|a| !a.payouts.is_empty()).count() as f64 / n,
        "mean_paid_usd": atts.iter().map(|a| r.split * a.payouts.iter().sum::<f64>()).sum::<f64>() / n,
        "ev_per_eval": mean,
        "ends": {"eval_fail": count("eval_fail"), "eval_open": count("eval_open"), "funded_fail": count("funded_fail"), "funded_open": count("funded_open"), "max_payouts": count("max_payouts")},
    })
}

// ───────────────────────────── Addendum P: many accounts, copy trading ─────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Account {
    pub funded: bool,
    bal: f64,
    peak: f64,
    best: f64,
    locked: bool,
    good: usize,
    cycle: f64,
    pub payouts: usize,
    /// consecutive sessions sized to 0 contracts (D-P1: 20 in a row → abandoned)
    idle: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Live,
    Breach,
    Passed,
    Payout(f64),
    Done(f64),
}

impl Account {
    /// One session; mirrors `attempt_policy` exactly.
    pub fn step(&mut self, u: &Unit, r: &Rules, p: &Policy) -> Step {
        self.step2(u, r, p, p, 10.0)
    }

    /// Addendum Q: evaluation policy `pe`, funded policy `pf`, contract cap.
    pub fn step2(&mut self, u: &Unit, r: &Rules, pe: &Policy, pf: &Policy, cap: f64) -> Step {
        let p = if self.funded { pf } else { pe };
        let floor = if self.locked { r.lock_at } else { (self.peak - r.max_loss).min(r.lock_at) };
        let c = contracts_cap(u, self.bal - floor, p, cap);
        if self.bal + c * u.mae <= floor {
            return Step::Breach;
        }
        // D-P1: an account the policy can no longer size is abandoned (it would never trade again)
        self.idle = if c == 0.0 && u.w > 0.0 { self.idle + 1 } else { 0 };
        if self.idle >= 20 && self.bal - floor < 0.5 * u.sigma / u.w.max(1.0) / p.kappa.min(1e9) {
            return Step::Breach;
        }
        let pnl = c * u.pnl;
        self.bal += pnl;
        self.peak = self.peak.max(self.bal);
        if !self.funded {
            self.best = self.best.max(pnl);
            if self.bal >= r.target && self.best <= r.consistency * self.bal {
                *self = Account { funded: true, ..Default::default() };
                return Step::Passed;
            }
            return Step::Live;
        }
        self.cycle += pnl;
        if pnl >= r.payout_day_min {
            self.good += 1;
        }
        if self.good >= r.payout_days && self.cycle > 0.0 {
            let req = (r.payout_frac * self.bal).min(r.payout_cap);
            if req >= r.payout_min {
                self.bal -= req;
                self.locked = true;
                self.good = 0;
                self.cycle = 0.0;
                self.payouts += 1;
                return if self.payouts >= r.max_payouts { Step::Done(req) } else { Step::Payout(req) };
            }
        }
        Step::Live
    }
}

/// Buy evaluations with cash, copy the book to every live account, reinvest payouts.
pub fn scale(units: &[Unit], from: NaiveDate, to: NaiveDate, cash0: f64, cap: usize, r: &Rules, p: &Policy) -> Value {
    scale_gap(units, from, to, cash0, cap, 0, r, p)
}

/// `gap`: minimum sessions between two evaluation purchases (D-P4 staggering; 0 = buy at once).
#[allow(clippy::too_many_arguments)]
pub fn scale_gap(units: &[Unit], from: NaiveDate, to: NaiveDate, cash0: f64, cap: usize, gap: usize, r: &Rules, p: &Policy) -> Value {
    let mut since = usize::MAX;
    let (mut cash, mut fees, mut paid) = (cash0, 0.0, 0.0);
    let mut live: Vec<Account> = vec![];
    let (mut bought, mut passed, mut peak_live, mut funded_days) = (0usize, 0usize, 0usize, 0usize);
    let (mut hi, mut dd) = (cash0, 0.0f64);
    let mut curve = vec![];
    for u in units.iter().filter(|u| u.date >= from && u.date <= to) {
        let mut keep = vec![];
        for mut a in live.drain(..) {
            match a.step(u, r, p) {
                Step::Breach => {}
                Step::Passed => {
                    passed += 1;
                    keep.push(a);
                }
                Step::Payout(x) => {
                    cash += r.split * x;
                    paid += r.split * x;
                    keep.push(a);
                }
                Step::Done(x) => {
                    cash += r.split * x;
                    paid += r.split * x;
                }
                Step::Live => keep.push(a),
            }
        }
        live = keep;
        funded_days += live.iter().filter(|a| a.funded).count();
        // buy after the session; the new evaluation trades from the next session
        since = since.saturating_add(1);
        while cash >= r.fee && live.len() < cap && (gap == 0 || since >= gap) {
            since = 0;
            cash -= r.fee;
            fees += r.fee;
            bought += 1;
            live.push(Account::default());
        }
        peak_live = peak_live.max(live.len());
        // cash + nothing for open accounts (conservative)
        hi = hi.max(cash);
        dd = dd.min(cash - hi);
        curve.push((u.date.to_string(), cash));
    }
    json!({"from": from.to_string(), "to": to.to_string(), "cap": cap, "cash_start": cash0, "cash_end": cash, "fees": fees, "paid": paid,
           "evals_bought": bought, "passed": passed, "peak_live": peak_live, "funded_account_months": funded_days as f64 / 21.0,
           "worst_cash_dd": dd, "curve": curve.iter().step_by(21).collect::<Vec<_>>()})
}

/// Gaussian units for the illustration (σ̂ = σ, weight 1).
pub fn gaussian_units(n: usize, sr: f64, sigma: f64, start: NaiveDate, seed: u64) -> Vec<Unit> {
    use rand::{Rng, SeedableRng};
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let mu = sr / 252f64.sqrt() * sigma;
    (0..n)
        .map(|i| {
            let (u1, u2): (f64, f64) = (rng.gen::<f64>().max(1e-12), rng.gen());
            let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
            let pnl = mu + sigma * z;
            Unit { date: start + chrono::Duration::days(i as i64), pnl, mae: pnl.min(0.0), sigma, w: 1.0 }
        })
        .collect()
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    #[test]
    fn account_step_matches_attempt_policy() {
        let u = gaussian_units(600, 0.8, 300.0, NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(), 3);
        let (r, p) = (LUCID_FLEX_50K, Policy { kappa: 0.2, b_max: 400.0 });
        for s in (0..300).step_by(7) {
            let a = attempt_policy(&u, s, 300, &r, &p);
            let mut acc = Account::default();
            let (mut pays, mut passed) = (vec![], false);
            for x in &u[s..s + 300] {
                match acc.step(x, &r, &p) {
                    Step::Breach => break,
                    Step::Passed => passed = true,
                    Step::Payout(v) => pays.push(v),
                    Step::Done(v) => {
                        pays.push(v);
                        break;
                    }
                    Step::Live => {}
                }
            }
            assert_eq!(passed, a.passed, "start {s}");
            assert_eq!(pays, a.payouts, "start {s}");
        }
    }
}

// ───────────────────────────── Addendum Q: two-phase sizing, waves ─────────────────────────────

/// EV per evaluation with phase-dependent sizing (run with `Account::step2`).
#[allow(clippy::too_many_arguments)]
pub fn ev_two(units: &[Unit], from: NaiveDate, to: NaiveDate, stop: NaiveDate, every: usize, horizon: usize, r: &Rules, pe: &Policy, pf: &Policy, cap: f64) -> Value {
    let cut = units.iter().position(|u| u.date >= stop).unwrap_or(units.len());
    let book = &units[..cut];
    let starts: Vec<usize> = (0..book.len()).filter(|&i| book[i].date >= from && book[i].date < to).step_by(every).filter(|&i| i + horizon <= book.len()).collect();
    let (mut net, mut passed, mut any, mut npay) = (vec![], 0usize, 0usize, 0usize);
    for &s in &starts {
        let mut a = Account::default();
        let mut paid = 0.0;
        let mut was_passed = false;
        for u in &book[s..s + horizon] {
            match a.step2(u, r, pe, pf, cap) {
                Step::Breach => break,
                Step::Passed => was_passed = true,
                Step::Payout(x) => paid += x,
                Step::Done(x) => {
                    paid += x;
                    break;
                }
                Step::Live => {}
            }
        }
        passed += was_passed as usize;
        any += (paid > 0.0) as usize;
        npay += a.payouts;
        net.push(r.split * paid - r.fee);
    }
    let n = net.len().max(1) as f64;
    json!({"attempts": net.len(), "ev_per_eval": net.iter().sum::<f64>() / n, "pass_rate": passed as f64 / n, "any_payout": any as f64 / n, "mean_payouts": npay as f64 / n})
}

/// V5 waves: buy `wave` evaluations together; the next wave only once every evaluation of the
/// current wave has passed or failed. `wave == 0` → buy as cash allows (P behaviour). Funded cap.
#[allow(clippy::too_many_arguments)]
pub fn scale_waves(units: &[Unit], from: NaiveDate, to: NaiveDate, cash0: f64, wave: usize, funded_cap: usize, r: &Rules, pe: &Policy, pf: &Policy, cap: f64) -> Value {
    let mut cash = cash0;
    let (mut fees, mut paid, mut bought) = (0.0, 0.0, 0usize);
    let mut live: Vec<Account> = vec![];
    for u in units.iter().filter(|u| u.date >= from && u.date <= to) {
        let mut keep = vec![];
        for mut a in live.drain(..) {
            match a.step2(u, r, pe, pf, cap) {
                Step::Breach => {}
                Step::Payout(x) => {
                    cash += r.split * x;
                    paid += r.split * x;
                    keep.push(a);
                }
                Step::Done(x) => {
                    cash += r.split * x;
                    paid += r.split * x;
                }
                _ => keep.push(a),
            }
        }
        live = keep;
        let in_eval = live.iter().filter(|a| !a.funded).count();
        let funded = live.len() - in_eval;
        if wave == 0 {
            while cash >= r.fee && live.len() < funded_cap {
                cash -= r.fee;
                fees += r.fee;
                bought += 1;
                live.push(Account::default());
            }
        } else if in_eval == 0 && funded < funded_cap {
            let k = wave.min((cash / r.fee) as usize).min(funded_cap - funded);
            for _ in 0..k {
                cash -= r.fee;
                fees += r.fee;
                bought += 1;
                live.push(Account::default());
            }
        }
    }
    json!({"cash_end": cash, "fees": fees, "paid": paid, "evals_bought": bought})
}

// ───────────────────────────── Addendum R: NQ + ES, granularity-aware ─────────────────────────────

fn tstats(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt())
}

/// Per-session units already sized for budget `b` (σ = b so that a flat policy at `b` takes exactly
/// "1 unit"), choosing integer contracts of NQ and ES (ES disabled when `use_es` is false).
/// Returns the units and, per date, (c_nq, c_es).
pub fn combo_units(nq: &BTreeMap<NaiveDate, (Leg, f64)>, es: &BTreeMap<NaiveDate, (Leg, f64)>, weight: &dyn Fn(NaiveDate) -> f64, b: f64, use_es: bool) -> (Vec<Unit>, Vec<(NaiveDate, f64, f64)>) {
    let dates: Vec<NaiveDate> = nq.keys().filter(|d| es.contains_key(d)).copied().collect();
    let pn: Vec<f64> = dates.iter().map(|d| nq[d].0.pnl).collect();
    let pe: Vec<f64> = dates.iter().map(|d| es[d].0.pnl).collect();
    let (mut units, mut used) = (vec![], vec![]);
    for t in 60..dates.len() {
        let (_, sn) = tstats(&pn[t - 20..t]);
        let (_, se) = tstats(&pe[t - 20..t]);
        let (mn, sdn) = tstats(&pn[t - 60..t]);
        let (me, sde) = tstats(&pe[t - 60..t]);
        let cov: f64 = (t - 60..t).map(|i| (pn[i] - mn) * (pe[i] - me)).sum::<f64>() / 59.0;
        let rho = (cov / (sdn * sde)).clamp(-1.0, 1.0);
        let w = weight(dates[t]);
        let target = w * b;
        let (mut best, mut bc) = (f64::INFINITY, (0.0, 0.0));
        for cn in 0..=6 {
            for ce in 0..=(if use_es { 6 } else { 0 }) {
                let (x, y) = (cn as f64, ce as f64);
                let sig = (x * x * sn * sn + y * y * se * se + 2.0 * rho * x * y * sn * se).max(0.0).sqrt();
                let err = (sig - target).abs();
                if err < best - 1e-9 {
                    best = err;
                    bc = (x, y);
                }
            }
        }
        let (d, (ln, le)) = (dates[t], (nq[&dates[t]].0, es[&dates[t]].0));
        units.push(Unit { date: d, pnl: bc.0 * ln.pnl + bc.1 * le.pnl, mae: bc.0 * ln.mae + bc.1 * le.mae, sigma: b, w: 1.0 });
        used.push((d, bc.0, bc.1));
    }
    (units, used)
}
