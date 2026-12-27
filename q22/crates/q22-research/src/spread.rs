//! Addendum X: relative value inside ONE account (research/PREREGISTRATION.md).
//!
//! * X1–X3: a market-neutral spread of 1 MNQ against k MES (k = rounded 60-session beta), on the
//!   1-minute NQ/ES data, flat by 15:59 ET.
//! * X4: "inversely correlated" hedges on Lucid products (daily session holds, Yahoo bars):
//!   NQ hedged with 6E / 6J / MGC, and the FX pair EUR/USD vs USD/CHF (= synthetic EUR/CHF).

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use crate::pair::{Pair, ES, NQ};
use crate::prop::{self, Bar};

/// $ per point: MNQ 2, MES 5. Round-trip costs: MNQ $2 (1 pt), MES $3.50 (0.7 pt).
const MNQ_PT: f64 = 2.0;
const MES_PT: f64 = 5.0;
const MNQ_RT: f64 = 2.0;
const MES_RT: f64 = 3.5;

pub fn spread_cost(k: f64) -> f64 {
    MNQ_RT + k * MES_RT
}

/// Per session: (first minute ≥ 18:01, last minute ≤ 15:59, k).
pub struct SessionPlan {
    pub date: NaiveDate,
    pub i0: usize,
    pub i1: usize,
    pub k: f64,
}

/// k = round(β) of 1-MNQ on 1-MES session P&L over the previous 60 sessions, clamped to 1..4.
pub fn plans(p: &Pair) -> Vec<SessionPlan> {
    let nq = prop::hold_usd(p, NQ, prop::MNQ, 0.50, 1319);
    let es = prop::hold_usd(p, ES, prop::MES, 0.50, 1319);
    let dates: Vec<NaiveDate> = nq.keys().filter(|d| es.contains_key(d)).copied().collect();
    let by_date: BTreeMap<NaiveDate, usize> = p.days.iter().enumerate().map(|(i, d)| (d.date, i)).collect();
    let mut out = vec![];
    for t in 60..dates.len() {
        let w: Vec<(f64, f64)> = dates[t - 60..t].iter().map(|d| (nq[d].0.pnl, es[d].0.pnl)).collect();
        let (mx, my) = (w.iter().map(|v| v.0).sum::<f64>() / 60.0, w.iter().map(|v| v.1).sum::<f64>() / 60.0);
        let cov = w.iter().map(|v| (v.0 - mx) * (v.1 - my)).sum::<f64>();
        let var = w.iter().map(|v| (v.1 - my).powi(2)).sum::<f64>();
        let k = if var > 0.0 { (cov / var).round().clamp(1.0, 4.0) } else { 1.0 };
        let Some(&di) = by_date.get(&dates[t]) else { continue };
        let day = &p.days[di];
        let i0 = (day.start..day.end).find(|&i| p.sm[i] >= 1);
        let i1 = (day.start..day.end).rev().find(|&i| p.sm[i] <= 1319);
        if let (Some(i0), Some(i1)) = (i0, i1) {
            if i1 > i0 && p.sm[i0] <= 120 && p.sm[i1] + 30 >= 1319 {
                out.push(SessionPlan { date: dates[t], i0, i1, k });
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Tr {
    pub date: NaiveDate,
    pub net: f64,
    pub gross: f64,
}

fn x_close(p: &Pair, s: &SessionPlan, i: usize) -> f64 {
    MNQ_PT * (p.px[NQ][i].c - p.px[NQ][s.i0].o) - MES_PT * s.k * (p.px[ES][i].c - p.px[ES][s.i0].o)
}

fn x_open(p: &Pair, s: &SessionPlan, i: usize) -> f64 {
    MNQ_PT * (p.px[NQ][i].o - p.px[NQ][s.i0].o) - MES_PT * s.k * (p.px[ES][i].o - p.px[ES][s.i0].o)
}

/// X1: intraday mean reversion of the spread around its W-minute mean.
pub fn x1(p: &Pair, plans: &[SessionPlan], w: usize, z: f64) -> Vec<Tr> {
    let mut out = vec![];
    for s in plans {
        let mut i = s.i0 + w;
        while i < s.i1 {
            if p.sm[i] < 935 || p.sm[i] >= 1290 {
                i += 1;
                continue;
            }
            let win: Vec<f64> = (i + 1 - w..=i).map(|k| x_close(p, s, k)).collect();
            let m = win.iter().sum::<f64>() / w as f64;
            let sd = (win.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (w - 1) as f64).sqrt();
            if sd <= 0.0 {
                i += 1;
                continue;
            }
            let zz = (win[w - 1] - m) / sd;
            if zz.abs() <= z {
                i += 1;
                continue;
            }
            let side = if zz > 0.0 { -1.0 } else { 1.0 };
            let e = i + 1;
            let entry = x_open(p, s, e);
            let mut j = e;
            loop {
                let elapsed = (p.ts[j] - p.ts[e]).num_minutes();
                let wj: Vec<f64> = (j + 1 - w..=j).map(|k| x_close(p, s, k)).collect();
                let mj = wj.iter().sum::<f64>() / w as f64;
                let crossed = if side < 0.0 { wj[w - 1] <= mj } else { wj[w - 1] >= mj };
                if crossed || elapsed >= 60 || j >= s.i1 {
                    break;
                }
                j += 1;
            }
            let g = side * (x_close(p, s, j) - entry);
            out.push(Tr { date: s.date, gross: g, net: g - spread_cost(s.k) });
            i = j + 1;
        }
    }
    out
}

/// X2: sign of the spread from the 18:00 open to T, held T → 15:59 (dir +1 MOM, −1 REV).
pub fn x2(p: &Pair, plans: &[SessionPlan], t_sm: u16, dir: f64) -> Vec<Tr> {
    let mut out = vec![];
    for s in plans {
        let Some(e) = (s.i0..=s.i1).find(|&i| p.sm[i] >= t_sm) else { continue };
        if e <= s.i0 || e >= s.i1 {
            continue;
        }
        let sig = x_close(p, s, e - 1);
        if sig == 0.0 {
            continue;
        }
        let g = dir * sig.signum() * (x_close(p, s, s.i1) - x_open(p, s, e));
        out.push(Tr { date: s.date, gross: g, net: g - spread_cost(s.k) });
    }
    out
}

/// Session spread P&L (long the spread 18:01 → 15:59), gross of costs, per plan.
pub fn session_spread(p: &Pair, plans: &[SessionPlan]) -> Vec<f64> {
    plans.iter().map(|s| x_close(p, s, s.i1) - x_open(p, s, s.i0)).collect()
}

/// X3: sign of the previous N sessions' spread P&L, held the whole session (dir +1 MOM, −1 REV).
pub fn x3(p: &Pair, plans: &[SessionPlan], n: usize, dir: f64) -> Vec<Tr> {
    let sp = session_spread(p, plans);
    let mut out = vec![];
    for t in n..plans.len() {
        let sig: f64 = sp[t - n..t].iter().sum();
        if sig == 0.0 {
            continue;
        }
        let g = dir * sig.signum() * sp[t];
        out.push(Tr { date: plans[t].date, gross: g, net: g - spread_cost(plans[t].k) });
    }
    out
}

pub fn stats(tr: &[Tr], from: NaiveDate, to: NaiveDate) -> Value {
    let v: Vec<&Tr> = tr.iter().filter(|t| t.date >= from && t.date <= to).collect();
    let n = v.len() as f64;
    if n < 10.0 {
        return json!({"n": v.len()});
    }
    let m = v.iter().map(|t| t.net).sum::<f64>() / n;
    let g = v.iter().map(|t| t.gross).sum::<f64>() / n;
    let sd = (v.iter().map(|t| (t.net - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let weeks = (to - from).num_days() as f64 / 7.0;
    json!({"n": v.len(), "gross_usd": g, "net_usd": m, "t": m / sd * n.sqrt(), "win": v.iter().filter(|t| t.net > 0.0).count() as f64 / n, "per_week": n / weeks})
}

/// Daily $ statistics of a series (one value per session) in [from, to].
pub fn daily_stats(s: &BTreeMap<NaiveDate, f64>, from: NaiveDate, to: NaiveDate) -> Value {
    let v: Vec<(NaiveDate, f64)> = s.range(from..=to).map(|(d, x)| (*d, *x)).collect();
    let n = v.len() as f64;
    if n < 20.0 {
        return json!({"n": v.len()});
    }
    let m = v.iter().map(|x| x.1).sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x.1 - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let worst = v.iter().min_by(|a, b| a.1.partial_cmp(&b.1).unwrap()).unwrap();
    json!({"n": v.len(), "mean_usd": m, "sd_usd": sd, "t": m / sd * n.sqrt(), "sharpe": m / sd * 252f64.sqrt(),
           "worst_usd": worst.1, "worst_date": worst.0.to_string(), "share_below_1000": v.iter().filter(|x| x.1 < -1000.0).count() as f64 / n})
}

pub fn corr(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    if n < 20.0 {
        return f64::NAN;
    }
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let c: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum();
    let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
    let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
    c / (va * vb).sqrt()
}

// ───────────────────────────── X4: daily hedges ─────────────────────────────

/// Daily bars without the 15% move filter of Addendum M (real shocks stay; D-X1).
pub fn load_bars_raw(path: &std::path::Path) -> anyhow::Result<BTreeMap<NaiveDate, Bar>> {
    let t = std::fs::read_to_string(path)?;
    Ok(t.lines()
        .skip(1)
        .filter_map(|l| {
            let v: Vec<&str> = l.split(',').collect();
            let d = NaiveDate::parse_from_str(v.first()?, "%Y-%m-%d").ok()?;
            let f = |i: usize| v.get(i)?.parse::<f64>().ok();
            let b = Bar { o: f(1)?, h: f(2)?, l: f(3)?, c: f(4)? };
            let ok = b.o > 0.0 && b.c > 0.0 && b.h >= b.l && !(b.o == b.h && b.h == b.l && b.l == b.c) && b.l <= b.o.min(b.c) * 1.0001 && b.h >= b.o.max(b.c) * 0.9999;
            ok.then_some((d, b))
        })
        .collect())
}

/// Session (open → settlement) $ P&L per contract.
pub fn session_usd(bars: &BTreeMap<NaiveDate, Bar>, mult: f64) -> BTreeMap<NaiveDate, f64> {
    bars.iter().map(|(d, b)| (*d, (b.c - b.o) * mult)).collect()
}

/// X4a: long 1 MNQ hedged by −cov/var (previous 60 sessions) of the hedge contract.
/// Returns (unhedged net, hedged net, mean |h|).
pub fn hedged(nq: &BTreeMap<NaiveDate, f64>, hg: &BTreeMap<NaiveDate, f64>, hedge_rt: f64) -> (BTreeMap<NaiveDate, f64>, BTreeMap<NaiveDate, f64>, f64) {
    let dates: Vec<NaiveDate> = nq.keys().filter(|d| hg.contains_key(d)).copied().collect();
    let (mut un, mut he) = (BTreeMap::new(), BTreeMap::new());
    let mut hs = vec![];
    for t in 60..dates.len() {
        let w: Vec<(f64, f64)> = dates[t - 60..t].iter().map(|d| (nq[d], hg[d])).collect();
        let (mx, my) = (w.iter().map(|v| v.0).sum::<f64>() / 60.0, w.iter().map(|v| v.1).sum::<f64>() / 60.0);
        let cov = w.iter().map(|v| (v.0 - mx) * (v.1 - my)).sum::<f64>();
        let var = w.iter().map(|v| (v.1 - my).powi(2)).sum::<f64>();
        let h = if var > 0.0 { -cov / var } else { 0.0 };
        let d = dates[t];
        un.insert(d, nq[&d] - MNQ_RT);
        he.insert(d, nq[&d] + h * hg[&d] - MNQ_RT - h.abs() * hedge_rt);
        hs.push(h.abs());
    }
    let mh = hs.iter().sum::<f64>() / hs.len().max(1) as f64;
    (un, he, mh)
}

/// Daily correlation by calendar year of two $ series.
pub fn corr_by_year(a: &BTreeMap<NaiveDate, f64>, b: &BTreeMap<NaiveDate, f64>, y0: i32, y1: i32) -> Vec<(i32, f64)> {
    (y0..=y1)
        .map(|y| {
            let (x, z): (Vec<f64>, Vec<f64>) = a.iter().filter(|(d, _)| d.year() == y && b.contains_key(d)).map(|(d, v)| (*v, b[d])).unzip();
            (y, corr(&x, &z))
        })
        .collect()
}

/// X4b: synthetic EUR/CHF = long 6E + short 6S at equal notional (q = notional 6E / notional 6S).
/// `dir` +1 = long EUR/CHF (carry direction), −1 = short. Returns (synthetic net, 6E alone gross).
pub fn eurchf(e: &BTreeMap<NaiveDate, Bar>, s: &BTreeMap<NaiveDate, Bar>, dir: f64, fx_rt: f64) -> (BTreeMap<NaiveDate, f64>, BTreeMap<NaiveDate, f64>) {
    let mut out = BTreeMap::new();
    let mut e_alone = BTreeMap::new();
    for (d, be) in e {
        let Some(bs) = s.get(d) else { continue };
        let q = be.o / bs.o; // equal notional: 125,000 EUR vs q × 125,000 CHF
        let pe = (be.c - be.o) * 125_000.0;
        let ps = (bs.c - bs.o) * 125_000.0;
        out.insert(*d, dir * (pe - q * ps) - fx_rt * (1.0 + q));
        e_alone.insert(*d, pe);
    }
    (out, e_alone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eurchf_on_the_snb_day_is_a_large_loss_for_long_eurchf() {
        let d = NaiveDate::from_ymd_opt(2015, 1, 15).unwrap();
        let e: BTreeMap<NaiveDate, Bar> = [(d, Bar { o: 1.1794, h: 1.1797, l: 1.1574, c: 1.1622 })].into_iter().collect();
        let s: BTreeMap<NaiveDate, Bar> = [(d, Bar { o: 0.9825, h: 1.2282, l: 0.9794, c: 1.1484 })].into_iter().collect();
        let (x, _) = eurchf(&e, &s, 1.0, 17.3);
        // long 6E loses ~$2,150, short ~1.2 × 6S loses ~$24,900 → about −$27,000 before costs
        assert!(x[&d] < -25_000.0 && x[&d] > -30_000.0, "{}", x[&d]);
    }

    #[test]
    fn hedge_ratio_removes_a_perfectly_inverse_series() {
        let mut nq = BTreeMap::new();
        let mut hg = BTreeMap::new();
        for i in 0..200 {
            let d = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap() + chrono::Duration::days(i);
            let x = ((i * 7919) % 101) as f64 - 50.0;
            nq.insert(d, x);
            hg.insert(d, -x / 2.0); // inverse, half the size → h = +2
        }
        let (_, he, mh) = hedged(&nq, &hg, 0.0);
        assert!((mh - 2.0).abs() < 1e-9);
        // hedged P&L = −MNQ_RT exactly (risk fully removed, cost remains)
        assert!(he.values().all(|v| (v + MNQ_RT).abs() < 1e-9));
    }
}
