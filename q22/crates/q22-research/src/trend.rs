//! Multi-market trend following with drawdown-control overlays (research/PREREGISTRATION.md,
//! Addendum I). Daily adjusted closes of 23 ETFs (proxies for the matching futures).
//!
//! * **T**: weekly signal = mean of sign(21, 63, 252-day return); weight = signal × (10%/√N) /
//!   60-day EWMA volatility; applied from the next day; 5 bps per unit of traded notional.
//! * **T12**: the same with the 252-day signal only.
//! * Overlays on T: **VT** (portfolio volatility target 10%, leverage ≤ 2), **DD**
//!   (Grossman–Zhou: exposure × max(0, 1 − drawdown/20%)), and **VT+DD**.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

pub const UNIVERSE: [(&str, &str); 23] = [
    ("SPY", "equity"),
    ("QQQ", "equity"),
    ("IWM", "equity"),
    ("EFA", "equity"),
    ("EEM", "equity"),
    ("EWJ", "equity"),
    ("VNQ", "equity"),
    ("TLT", "rates"),
    ("IEF", "rates"),
    ("TIP", "rates"),
    ("GLD", "commodities"),
    ("SLV", "commodities"),
    ("USO", "commodities"),
    ("UNG", "commodities"),
    ("DBA", "commodities"),
    ("DBB", "commodities"),
    ("CORN", "commodities"),
    ("FXE", "currencies"),
    ("FXY", "currencies"),
    ("FXB", "currencies"),
    ("FXA", "currencies"),
    ("FXC", "currencies"),
    ("UUP", "currencies"),
];

const COST: f64 = 0.0005; // 5 bps of traded notional
const TARGET: f64 = 0.10;
const LAMBDA_COM: f64 = 60.0;

fn is_start() -> NaiveDate {
    NaiveDate::from_ymd_opt(2008, 1, 2).unwrap()
}
fn oos_start() -> NaiveDate {
    NaiveDate::from_ymd_opt(2017, 1, 3).unwrap()
}

pub(crate) fn load(path: &Path) -> Result<BTreeMap<NaiveDate, f64>> {
    let t = std::fs::read_to_string(path).with_context(|| format!("reading {} (run `q22 fetch-markets` first)", path.display()))?;
    Ok(t.lines()
        .skip(1)
        .filter_map(|l| {
            let mut it = l.split(',');
            let d = NaiveDate::parse_from_str(it.next()?, "%Y-%m-%d").ok()?;
            let p: f64 = it.next()?.parse().ok()?;
            (p > 0.0).then_some((d, p))
        })
        .collect())
}

/// Per-asset daily series aligned on the union calendar.
pub(crate) struct Panel {
    pub(crate) dates: Vec<NaiveDate>,
    /// ret[i][t]: return from the asset's previous observation to t (NaN if no price at t)
    ret: Vec<Vec<f64>>,
    /// lookback returns available at t (NaN when not enough history)
    lb: Vec<[Vec<f64>; 3]>,
    /// annualised EWMA vol known at t
    vol: Vec<Vec<f64>>,
}

pub(crate) fn panel(series: &[BTreeMap<NaiveDate, f64>]) -> Panel {
    let dates: Vec<NaiveDate> = series.iter().flat_map(|s| s.keys().copied()).collect::<BTreeSet<_>>().into_iter().collect();
    let n = dates.len();
    let alpha = 1.0 / (1.0 + LAMBDA_COM);
    let mut ret = vec![];
    let mut lb = vec![];
    let mut vol = vec![];
    for s in series {
        let mut r = vec![f64::NAN; n];
        let mut l: [Vec<f64>; 3] = [vec![f64::NAN; n], vec![f64::NAN; n], vec![f64::NAN; n]];
        let mut v = vec![f64::NAN; n];
        let mut hist: Vec<f64> = vec![]; // prices of the asset's own observations
        let mut var: Option<f64> = None;
        let mut obs = 0usize;
        for (t, d) in dates.iter().enumerate() {
            let Some(&px) = s.get(d) else { continue };
            if let Some(&prev) = hist.last() {
                let x = px / prev - 1.0;
                r[t] = x;
                var = Some(match var {
                    None => x * x,
                    Some(v0) => (1.0 - alpha) * v0 + alpha * x * x,
                });
                obs += 1;
            }
            hist.push(px);
            if obs >= 60 {
                v[t] = (var.unwrap() * 252.0).sqrt();
            }
            for (k, look) in [21usize, 63, 252].into_iter().enumerate() {
                if hist.len() > look {
                    l[k][t] = px / hist[hist.len() - 1 - look] - 1.0;
                }
            }
        }
        ret.push(r);
        lb.push(l);
        vol.push(v);
    }
    Panel { dates, ret, lb, vol }
}

/// Daily book returns (net of costs) and per-class gross contributions, for signal `mode`
/// (0 = blend 21/63/252, 1 = 252 only).
pub(crate) fn book(pn: &Panel, mode: usize) -> (Vec<f64>, BTreeMap<&'static str, Vec<f64>>) {
    let (n, a) = (pn.dates.len(), pn.ret.len());
    let mut w = vec![0.0f64; a];
    let mut out = vec![0.0f64; n];
    let mut by_class: BTreeMap<&'static str, Vec<f64>> = BTreeMap::new();
    for (_, c) in UNIVERSE {
        by_class.entry(c).or_insert_with(|| vec![0.0; n]);
    }
    for t in 0..n {
        // 1. P&L of the weights held from the previous close
        let mut r = 0.0;
        for i in 0..a {
            let x = pn.ret[i][t];
            if w[i] != 0.0 && x.is_finite() {
                r += w[i] * x;
                by_class.get_mut(UNIVERSE[i].1).unwrap()[t] += w[i] * x;
            }
        }
        // 2. rebalance at the close of the last trading day of the week (calendar known ahead)
        let last_of_week = t + 1 >= n || pn.dates[t + 1].iso_week() != pn.dates[t].iso_week();
        if last_of_week {
            let sig: Vec<Option<f64>> = (0..a)
                .map(|i| {
                    if !pn.vol[i][t].is_finite() || !pn.lb[i][2][t].is_finite() {
                        return None;
                    }
                    Some(if mode == 1 { pn.lb[i][2][t].signum() } else { (pn.lb[i][0][t].signum() + pn.lb[i][1][t].signum() + pn.lb[i][2][t].signum()) / 3.0 })
                })
                .collect();
            let active = sig.iter().filter(|s| s.is_some()).count().max(1) as f64;
            let per = TARGET / active.sqrt();
            let mut turnover = 0.0;
            for i in 0..a {
                let nw = sig[i].map_or(0.0, |s| s * per / pn.vol[i][t].max(0.02));
                turnover += (nw - w[i]).abs();
                w[i] = nw;
            }
            r -= COST * turnover;
        }
        out[t] = r;
    }
    (out, by_class)
}

/// Apply the overlays to a daily book. Returns the daily return series actually earned.
pub(crate) fn overlay(raw: &[f64], vt: bool, dd: bool) -> Vec<f64> {
    let mut out = vec![0.0; raw.len()];
    let (mut eq, mut hwm) = (1.0f64, 1.0f64);
    let (mut k, mut m) = (1.0f64, 1.0f64);
    for t in 0..raw.len() {
        let x = raw[t] * k * m;
        out[t] = x;
        eq *= 1.0 + x;
        hwm = hwm.max(eq);
        // exposures for tomorrow, from information at today's close
        if vt && t >= 60 {
            let w = &raw[t + 1 - 60..=t];
            let mu = w.iter().sum::<f64>() / 60.0;
            let sd = (w.iter().map(|y| (y - mu).powi(2)).sum::<f64>() / 59.0).sqrt() * 252f64.sqrt();
            k = if sd > 0.0 { (TARGET / sd).min(2.0) } else { 1.0 };
        }
        if dd {
            m = (1.0 - (1.0 - eq / hwm) / 0.20).max(0.0);
        }
    }
    out
}

pub(crate) fn metrics(dates: &[NaiveDate], r: &[f64], from: NaiveDate, to: Option<NaiveDate>, nq: &BTreeMap<NaiveDate, f64>) -> Value {
    let idx: Vec<usize> = (0..dates.len()).filter(|&t| dates[t] >= from && to.map_or(true, |e| dates[t] < e)).collect();
    if idx.len() < 30 {
        return Value::Null;
    }
    let x: Vec<f64> = idx.iter().map(|&t| r[t]).collect();
    let n = x.len() as f64;
    let mu = x.iter().sum::<f64>() / n;
    let sd = (x.iter().map(|y| (y - mu).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let (mut eq, mut hwm, mut mdd) = (1.0f64, 1.0f64, 0.0f64);
    let mut years: BTreeMap<i32, f64> = BTreeMap::new();
    let mut curve = vec![];
    for (k, &t) in idx.iter().enumerate() {
        let before = eq;
        eq *= 1.0 + r[t];
        hwm = hwm.max(eq);
        mdd = mdd.max(1.0 - eq / hwm);
        *years.entry(dates[t].year()).or_insert(0.0) += 0.0;
        let y = years.get_mut(&dates[t].year()).unwrap();
        *y = (1.0 + *y) * (eq / before) - 1.0;
        if k % 5 == 0 || k + 1 == idx.len() {
            curve.push(json!({"time": dates[t].to_string(), "value": eq}));
        }
    }
    let yrs = n / 252.0;
    let cagr = eq.powf(1.0 / yrs) - 1.0;
    // correlation with NQ daily returns on common dates
    let (mut a, mut b) = (vec![], vec![]);
    for &t in &idx {
        if let Some(q) = nq.get(&dates[t]) {
            a.push(r[t]);
            b.push(*q);
        }
    }
    let corr = if a.len() > 30 {
        let (ma, mb) = (a.iter().sum::<f64>() / a.len() as f64, b.iter().sum::<f64>() / b.len() as f64);
        let c: f64 = a.iter().zip(&b).map(|(x, y)| (x - ma) * (y - mb)).sum();
        let va: f64 = a.iter().map(|x| (x - ma).powi(2)).sum();
        let vb: f64 = b.iter().map(|y| (y - mb).powi(2)).sum();
        c / (va * vb).sqrt()
    } else {
        f64::NAN
    };
    json!({
        "from": dates[idx[0]].to_string(), "to": dates[*idx.last().unwrap()].to_string(),
        "cagr": cagr, "vol": sd * 252f64.sqrt(), "sharpe": if sd > 0.0 { mu / sd * 252f64.sqrt() } else { 0.0 },
        "t": if sd > 0.0 { mu / (sd / n.sqrt()) } else { 0.0 },
        "maxdd": mdd, "calmar": if mdd > 0.0 { cagr / mdd } else { 0.0 }, "total": eq - 1.0,
        "years": years.iter().map(|(y, v)| json!({"year": y, "ret": v})).collect::<Vec<_>>(),
        "losing_years": years.values().filter(|v| **v < 0.0).count(), "n_years": years.len(),
        "corr_nq": if corr.is_finite() { json!(corr) } else { Value::Null }, "equity": curve
    })
}

/// NQ daily close-to-close returns by session date, from a `q22 databento` 1-minute file.
pub fn nq_daily(path: &Path) -> BTreeMap<NaiveDate, f64> {
    let Ok(s) = crate::pair::load_series(path) else { return BTreeMap::new() };
    let mut close: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for (t, px) in s.ts.iter().zip(&s.px) {
        let dt = chrono::DateTime::from_timestamp(*t, 0).unwrap();
        close.insert(q22_core::session::trading_day(q22_core::MarketKind::CmeEquityIndex, dt), px.c);
    }
    let v: Vec<(NaiveDate, f64)> = close.into_iter().collect();
    v.windows(2).map(|w| (w[1].0, w[1].1 / w[0].1 - 1.0)).collect()
}

pub fn run(data: &Path, nq: Option<&Path>) -> Result<Value> {
    let series: Vec<BTreeMap<NaiveDate, f64>> = UNIVERSE.iter().map(|(t, _)| load(&data.join(format!("{t}.csv")))).collect::<Result<_>>()?;
    let coverage: Vec<Value> = UNIVERSE.iter().zip(&series).map(|((t, c), s)| json!({"ticker": t, "class": c, "first": s.keys().next().map(|d| d.to_string()), "last": s.keys().next_back().map(|d| d.to_string()), "days": s.len()})).collect();
    let pn = panel(&series);
    let nqd = nq.map(nq_daily).unwrap_or_default();
    let (t_raw, classes) = book(&pn, 0);
    let (t12_raw, _) = book(&pn, 1);
    let versions = [("T", overlay(&t_raw, false, false)), ("T12", overlay(&t12_raw, false, false)), ("T+VT", overlay(&t_raw, true, false)), ("T+DD", overlay(&t_raw, false, true)), ("T+VT+DD", overlay(&t_raw, true, true))];
    let mut out = vec![];
    for (name, r) in &versions {
        let is = metrics(&pn.dates, r, is_start(), Some(oos_start()), &nqd);
        let oos = metrics(&pn.dates, r, oos_start(), None, &nqd);
        let pass = oos["sharpe"].as_f64().unwrap_or(0.0) >= 0.5 && oos["maxdd"].as_f64().unwrap_or(1.0) <= 0.25;
        // prop translation: notional at which the OOS max drawdown equals $2,000
        let mdd = oos["maxdd"].as_f64().unwrap_or(0.0);
        let notional = if mdd > 0.0 { 2000.0 / mdd } else { 0.0 };
        let prop = json!({"notional_usd": notional, "oos_profit_usd": notional * oos["total"].as_f64().unwrap_or(0.0), "per_year_usd": notional * oos["cagr"].as_f64().unwrap_or(0.0)});
        out.push(json!({"name": name, "is": is, "oos": oos, "pass": pass, "prop_2000_dd": prop}));
    }
    let contrib: Vec<Value> = classes
        .iter()
        .map(|(c, v)| {
            let sum = |from: NaiveDate, to: Option<NaiveDate>| -> f64 { (0..pn.dates.len()).filter(|&t| pn.dates[t] >= from && to.map_or(true, |e| pn.dates[t] < e)).map(|t| v[t]).sum() };
            json!({"class": c, "is": sum(is_start(), Some(oos_start())), "oos": sum(oos_start(), None)})
        })
        .collect();
    Ok(json!({"universe": coverage, "versions": out, "class_contribution_T": contrib, "cost_bps": COST * 1e4, "target_vol": TARGET}))
}

pub fn print(v: &Value) {
    println!("{:<9} {:>5} | {:>7} {:>6} {:>6} {:>7} {:>5} | {:>7} {:>6} {:>6} {:>7} {:>6} {:>6}  {}", "version", "", "IS CAGR", "Sharpe", "maxDD", "losing", "", "OOSCAGR", "Sharpe", "maxDD", "losing", "corrNQ", "t", "verdict");
    for r in v["versions"].as_array().unwrap() {
        let (i, o) = (&r["is"], &r["oos"]);
        let f = |x: &Value, k: &str| x[k].as_f64().unwrap_or(f64::NAN);
        println!(
            "{:<9} {:>5} | {:>6.1}% {:>6.2} {:>5.1}% {:>3}/{:<3} {:>5} | {:>6.1}% {:>6.2} {:>5.1}% {:>3}/{:<3} {:>6.2} {:>6.2}  {}",
            r["name"].as_str().unwrap_or(""),
            "",
            100.0 * f(i, "cagr"),
            f(i, "sharpe"),
            100.0 * f(i, "maxdd"),
            i["losing_years"],
            i["n_years"],
            "",
            100.0 * f(o, "cagr"),
            f(o, "sharpe"),
            100.0 * f(o, "maxdd"),
            o["losing_years"],
            o["n_years"],
            f(o, "corr_nq"),
            f(o, "t"),
            if r["pass"].as_bool().unwrap_or(false) { "PASS" } else { "FAIL" }
        );
    }
    for r in v["versions"].as_array().unwrap() {
        let ys: Vec<String> = r["is"]["years"].as_array().unwrap().iter().chain(r["oos"]["years"].as_array().unwrap()).map(|y| format!("{} {:+.1}%", y["year"], 100.0 * y["ret"].as_f64().unwrap_or(0.0))).collect();
        println!("{:<9} {}", r["name"].as_str().unwrap_or(""), ys.join(" · "));
        let p = &r["prop_2000_dd"];
        println!("          prop sizing: ${:.0} notional keeps the OOS max DD at $2,000 → OOS profit ${:.0} (${:.0}/yr)", p["notional_usd"].as_f64().unwrap_or(0.0), p["oos_profit_usd"].as_f64().unwrap_or(0.0), p["per_year_usd"].as_f64().unwrap_or(0.0));
    }
    println!("class contribution (T, sum of daily returns): {}", v["class_contribution_T"].as_array().unwrap().iter().map(|c| format!("{} IS {:+.1}% OOS {:+.1}%", c["class"].as_str().unwrap_or(""), 100.0 * c["is"].as_f64().unwrap_or(0.0), 100.0 * c["oos"].as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(" · "));
}

/// `metrics` without the NQ correlation, for other modules' series.
pub fn metrics_pub(dates: &[NaiveDate], r: &[f64], from: NaiveDate, to: Option<NaiveDate>) -> Value {
    metrics(dates, r, from, to, &BTreeMap::new())
}
