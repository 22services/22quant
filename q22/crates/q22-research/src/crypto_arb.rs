//! Addendum Y: arbitrage of the same coin between two exchanges, with break-even entry and
//! break-even stop (research/PREREGISTRATION.md). All P&L in basis points of the notional per side.

use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Datelike, NaiveDate};
use serde_json::{json, Value};

pub const SLIP: f64 = 1.0;
/// Bitfinex removed maker and taker fees on 2025-12-17.
pub const ZERO_FEE: i64 = 1_765_929_600;
const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ex {
    Binance,
    Okx,
    Bitfinex,
    Bitstamp,
    Coinbase,
}

impl Ex {
    pub fn name(&self) -> &'static str {
        match self {
            Ex::Binance => "Binance",
            Ex::Okx => "OKX",
            Ex::Bitfinex => "Bitfinex",
            Ex::Bitstamp => "Bitstamp",
            Ex::Coinbase => "Coinbase",
        }
    }
    /// Entry-tier taker fee in bp.
    pub fn fee(&self, ts: i64) -> f64 {
        match self {
            Ex::Binance | Ex::Okx => 10.0,
            Ex::Bitfinex => if ts < ZERO_FEE { 20.0 } else { 0.0 },
            Ex::Bitstamp => 40.0,
            Ex::Coinbase => 60.0,
        }
    }
}

pub struct Series {
    pub ts: Vec<i64>,
    pub o: Vec<f64>,
    pub c: Vec<f64>,
    pub v: Vec<f64>,
}

pub fn load(path: &Path) -> Result<Series> {
    let f = std::fs::File::open(path).with_context(|| format!("opening {} (run `q22 fetch-crypto` first)", path.display()))?;
    let mut s = Series { ts: vec![], o: vec![], c: vec![], v: vec![] };
    for l in std::io::BufReader::with_capacity(1 << 20, f).lines().skip(1) {
        let l = l?;
        let mut it = l.split(',');
        let mut next = || it.next().ok_or_else(|| anyhow!("short line {l:?}"));
        s.ts.push(next()?.parse()?);
        s.o.push(next()?.parse()?);
        s.c.push(next()?.parse()?);
        s.v.push(next()?.parse()?);
    }
    Ok(s)
}

/// Minutes in which both exchanges traded.
pub struct Joint {
    pub a: Ex,
    pub b: Ex,
    pub ts: Vec<i64>,
    /// gap A − B in bp of the mid, at the open and at the close of the minute
    pub go: Vec<f64>,
    pub gc: Vec<f64>,
    /// $ traded in the minute on the thinner exchange
    pub usd: Vec<f64>,
}

pub fn join(a: Ex, sa: &Series, b: Ex, sb: &Series) -> Joint {
    let mut j = Joint { a, b, ts: vec![], go: vec![], gc: vec![], usd: vec![] };
    let bp = |x: f64, y: f64| 1e4 * (x - y) / (0.5 * (x + y));
    let (mut i, mut k) = (0, 0);
    while i < sa.ts.len() && k < sb.ts.len() {
        match sa.ts[i].cmp(&sb.ts[k]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => k += 1,
            std::cmp::Ordering::Equal => {
                j.ts.push(sa.ts[i]);
                j.go.push(bp(sa.o[i], sb.o[k]));
                j.gc.push(bp(sa.c[i], sb.c[k]));
                j.usd.push((sa.v[i] * sa.c[i]).min(sb.v[k] * sb.c[k]));
                i += 1;
                k += 1;
            }
        }
    }
    j
}

impl Joint {
    pub fn fees(&self, ts: i64) -> f64 {
        self.a.fee(ts) + self.b.fee(ts)
    }
    pub fn cost_one_way(&self, ts: i64) -> f64 {
        self.fees(ts) + 2.0 * SLIP
    }
    pub fn cost_round_trip(&self, ts: i64) -> f64 {
        2.0 * self.fees(ts) + 4.0 * SLIP
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub ts: i64,
    /// gap at the signal, at the executed entry and at the executed exit, in trade orientation
    pub g_sig: f64,
    pub g_in: f64,
    pub g_out: f64,
    pub net: f64,
    pub minutes: i64,
    pub usd: f64,
}

/// Index executed after a signal at the close of `i`, `delay` minutes later; both must have traded.
fn exec(j: &Joint, i: usize, delay: usize) -> Option<usize> {
    let e = i + delay;
    (e < j.ts.len() && j.ts[e] - j.ts[i] == 60 * delay as i64).then_some(e)
}

/// ONE-WAY: the executed gap is kept; the coins are moved back later at no cost (best case).
/// `cooldown` = minutes before the next trade (0 in the registered variants).
pub fn one_way(j: &Joint, m: f64, delay: usize, cooldown: i64) -> Vec<Trade> {
    let mut out = vec![];
    let mut free = i64::MIN;
    for i in 0..j.ts.len() {
        if j.ts[i] < free || j.gc[i].abs() <= m * j.cost_one_way(j.ts[i]) {
            continue;
        }
        let Some(e) = exec(j, i, delay) else { continue };
        let d = j.gc[i].signum();
        let g = d * j.go[e];
        out.push(Trade { ts: j.ts[e], g_sig: d * j.gc[i], g_in: g, g_out: 0.0, net: g - j.cost_one_way(j.ts[e]), minutes: 0, usd: j.usd[e] });
        free = j.ts[e] + cooldown * 60;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manage {
    /// converge or 24 h
    None,
    /// + stop when the gap has widened by 1R (R = entry gap)
    Stop,
    /// + after +0.5R the stop moves to the entry gap
    BreakEven,
}

/// Executed exit index of a round trip entered at `e` with trade direction `d`.
fn exit_index(j: &Joint, e: usize, d: f64, how: Manage) -> Option<usize> {
    let g_in = d * j.go[e];
    let mut armed = false;
    let mut k = e;
    while k + 1 < j.ts.len() {
        let g = d * j.gc[k];
        let stop = g_in > 0.0 && match how {
            Manage::None => false,
            Manage::Stop => g >= 2.0 * g_in,
            Manage::BreakEven => g >= if armed { g_in } else { 2.0 * g_in },
        };
        if g <= 0.0 || stop || j.ts[k] - j.ts[e] >= DAY {
            return Some(k + 1);
        }
        armed |= g <= 0.5 * g_in;
        k += 1;
    }
    None
}

/// ROUND TRIP: entries come from the unmanaged version (non-overlapping), so every management rule is
/// measured on the same entries.
pub fn round_trip(j: &Joint, m: f64, delay: usize, how: Manage) -> Vec<Trade> {
    let mut out = vec![];
    let mut i = 0;
    while i < j.ts.len() {
        if j.gc[i].abs() <= m * j.cost_round_trip(j.ts[i]) {
            i += 1;
            continue;
        }
        let Some(e) = exec(j, i, delay) else {
            i += 1;
            continue;
        };
        let d = j.gc[i].signum();
        let Some(base) = exit_index(j, e, d, Manage::None) else { break };
        let x = if how == Manage::None { base } else { exit_index(j, e, d, how).unwrap_or(base) };
        let (g_in, g_out) = (d * j.go[e], d * j.go[x]);
        let cost = j.fees(j.ts[e]) + j.fees(j.ts[x]) + 4.0 * SLIP;
        out.push(Trade { ts: j.ts[e], g_sig: d * j.gc[i], g_in, g_out, net: g_in - g_out - cost, minutes: (j.ts[x] - j.ts[e]) / 60, usd: j.usd[e] });
        i = base;
    }
    out
}

/// Addendum Y, BE-crypto: same entries (|gap| > `thr` bp), zero costs: (entry time, [M0, M1, M2] in bp).
pub fn manage_zero_cost(j: &Joint, thr: f64) -> Vec<(i64, [f64; 3])> {
    let mut out = vec![];
    let mut i = 0;
    while i < j.ts.len() {
        let e = if j.gc[i].abs() > thr { exec(j, i, 1) } else { None };
        let Some(e) = e else {
            i += 1;
            continue;
        };
        let d = j.gc[i].signum();
        let Some(base) = exit_index(j, e, d, Manage::None) else { break };
        let pnl = |x: usize| d * (j.go[e] - j.go[x]);
        let alt = |h| pnl(exit_index(j, e, d, h).unwrap_or(base));
        out.push((j.ts[e], [pnl(base), alt(Manage::Stop), alt(Manage::BreakEven)]));
        i = base;
    }
    out
}

/// Win rate, average win / loss, mean, and the paired difference to the first column with its t.
pub fn compare(rows: &[[f64; 3]], cost: f64) -> Vec<Value> {
    let n = rows.len() as f64;
    let mean = |v: &[f64]| if v.is_empty() { f64::NAN } else { v.iter().sum::<f64>() / v.len() as f64 };
    (0..3)
        .map(|k| {
            let net: Vec<f64> = rows.iter().map(|r| r[k] - cost).collect();
            let (w, l): (Vec<f64>, Vec<f64>) = net.iter().partition(|x| **x > 0.0);
            let diff: Vec<f64> = rows.iter().map(|r| r[k] - r[0]).collect();
            let md = mean(&diff);
            let sd = (diff.iter().map(|x| (x - md).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
            json!({"n": rows.len(), "scratch": rows.iter().filter(|r| r[k].abs() < 1e-9).count() as f64 / n, "win": w.len() as f64 / n, "avg_win": mean(&w), "avg_loss": mean(&l), "net": mean(&net),
                   "diff": md, "t_diff": if sd > 0.0 { md / sd * n.sqrt() } else { 0.0 }})
        })
        .collect()
}

pub fn unix(y: i32, m: u32, d: u32) -> i64 {
    NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Trades entered in [from, to). t on daily sums (days with a trade).
pub fn stats(tr: &[Trade], from: i64, to: i64) -> Value {
    let v: Vec<&Trade> = tr.iter().filter(|t| t.ts >= from && t.ts < to).collect();
    if v.is_empty() {
        return json!({"n": 0});
    }
    let n = v.len() as f64;
    let mut days: BTreeMap<i64, f64> = BTreeMap::new();
    for t in &v {
        *days.entry(t.ts.div_euclid(DAY)).or_default() += t.net;
    }
    let dn = days.len() as f64;
    let dm = days.values().sum::<f64>() / dn;
    let dsd = (days.values().map(|x| (x - dm).powi(2)).sum::<f64>() / (dn - 1.0).max(1.0)).sqrt();
    let mean = |f: &dyn Fn(&Trade) -> f64, keep: &dyn Fn(&Trade) -> bool| {
        let w: Vec<f64> = v.iter().filter(|t| keep(t)).map(|t| f(t)).collect();
        if w.is_empty() { f64::NAN } else { w.iter().sum::<f64>() / w.len() as f64 }
    };
    json!({
        "n": v.len(), "days": days.len(),
        "net_bp": mean(&|t| t.net, &|_| true),
        "t": if dn > 1.0 && dsd > 0.0 { dm / dsd * dn.sqrt() } else { 0.0 },
        "win": v.iter().filter(|t| t.net > 0.0).count() as f64 / n,
        "avg_win_bp": mean(&|t| t.net, &|t| t.net > 0.0),
        "avg_loss_bp": mean(&|t| t.net, &|t| t.net <= 0.0),
        "worst_bp": v.iter().map(|t| t.net).fold(f64::INFINITY, f64::min),
        "gap_signal_bp": mean(&|t| t.g_sig, &|_| true),
        "gap_entry_bp": mean(&|t| t.g_in, &|_| true),
        "gap_exit_bp": mean(&|t| t.g_out, &|_| true),
        "median_minutes": median(v.iter().map(|t| t.minutes as f64).collect()),
        "median_usd_minute": median(v.iter().map(|t| t.usd).collect()),
    })
}

/// Per year: size of the gaps, and the total one-way cost up to which trading them still paid.
pub fn by_year(j: &Joint) -> Vec<Value> {
    let year = |t: i64| DateTime::from_timestamp(t, 0).unwrap().year();
    let mut groups: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (i, t) in j.ts.iter().enumerate() {
        groups.entry(year(*t)).or_default().push(i);
    }
    groups
        .into_iter()
        .map(|(y, idx)| {
            let mut g: Vec<f64> = idx.iter().map(|&i| j.gc[i].abs()).collect();
            g.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let q = |p: f64| g[((g.len() - 1) as f64 * p) as usize];
            let above = |f: &dyn Fn(i64) -> f64| idx.iter().filter(|&&i| j.gc[i].abs() > f(j.ts[i])).count() as f64 / idx.len() as f64;
            // break-even cost: largest c (bp) such that entering when |g| > c nets more than c
            let pts: Vec<(f64, f64)> = idx.iter().filter_map(|&i| exec(j, i, 1).map(|e| (j.gc[i].abs(), j.gc[i].signum() * j.go[e]))).collect();
            let mut be = 0.0;
            for c in 1..=300 {
                let c = c as f64;
                let w: Vec<f64> = pts.iter().filter(|p| p.0 > c).map(|p| p.1).collect();
                if w.len() >= 30 && w.iter().sum::<f64>() / w.len() as f64 > c {
                    be = c;
                }
            }
            json!({"year": y, "minutes": idx.len(), "median_bp": q(0.5), "p99_bp": q(0.99),
                   "above_one_way": above(&|t| j.cost_one_way(t)), "above_round_trip": above(&|t| j.cost_round_trip(t)), "break_even_cost_bp": be})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A joint series from closes; each open equals the previous close.
    fn series(gc: &[f64]) -> Joint {
        let mut go = vec![gc[0]];
        go.extend_from_slice(&gc[..gc.len() - 1]);
        Joint { a: Ex::Binance, b: Ex::Okx, ts: (0..gc.len() as i64).map(|i| i * 60).collect(), go, gc: gc.to_vec(), usd: vec![1e6; gc.len()] }
    }

    #[test]
    fn converging_gap_pays_the_gap_minus_costs() {
        // Binance + OKX: 20 bp one way, 40 bp round trip, plus slippage
        let j = series(&[0.0, 100.0, 100.0, 60.0, -1.0, -1.0, -1.0]);
        let r = round_trip(&j, 1.0, 1, Manage::None);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].g_in, r[0].g_out), (100.0, -1.0));
        assert!((r[0].net - (101.0 - 44.0)).abs() < 1e-9);
        assert!((one_way(&j, 1.0, 1, 0)[0].net - (100.0 - 22.0)).abs() < 1e-9);
        // the sign of the gap does not matter
        let neg = series(&[0.0, -100.0, -100.0, -60.0, 1.0, 1.0, 1.0]);
        assert!((round_trip(&neg, 1.0, 1, Manage::None)[0].net - 57.0).abs() < 1e-9);
    }

    #[test]
    fn break_even_stop_turns_a_loser_into_a_scratch_that_still_pays_costs() {
        // +0.5R is reached (gap 50), then the gap goes back to entry and beyond, then converges
        let j = series(&[0.0, 100.0, 100.0, 50.0, 100.0, 210.0, 210.0, -1.0, -1.0]);
        let net = |h| round_trip(&j, 1.0, 1, h)[0].net;
        assert!((net(Manage::BreakEven) - (0.0 - 44.0)).abs() < 1e-9);
        assert!((net(Manage::Stop) - (100.0 - 210.0 - 44.0)).abs() < 1e-9);
        assert!((net(Manage::None) - (101.0 - 44.0)).abs() < 1e-9);
    }

    #[test]
    fn a_missing_next_minute_cancels_the_entry() {
        let mut j = series(&[0.0, 100.0, 100.0, 0.0]);
        for t in j.ts.iter_mut().skip(2) {
            *t += 60;
        }
        assert!(one_way(&j, 1.0, 1, 0).iter().all(|t| t.ts != 180));
        assert!(exec(&j, 1, 1).is_none());
    }

    #[test]
    fn bitfinex_fee_drops_to_zero_on_the_announcement_day() {
        assert_eq!(ZERO_FEE, unix(2025, 12, 17));
        assert_eq!((Ex::Bitfinex.fee(ZERO_FEE - 1), Ex::Bitfinex.fee(ZERO_FEE)), (20.0, 0.0));
    }
}
