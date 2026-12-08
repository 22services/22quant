//! Independent return sources after the RCA (research/PREREGISTRATION.md, Addendum K and later).
//!
//! * K1  overnight-session drift on NQ (and ES): long 18:01 → 09:29 ET, every session
//! * K2  risk parity across 7 ETFs, vol-targeted to 10%
//! * K3  GTAA (Faber): 5 ETFs held only above their 10-month average
//! * K4  turn of month on QQQ
//! * K*  equal-risk combination with P3 and 12-month trend, scaled to 10% volatility

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use crate::pair::Pair;
use crate::trend::{book, load, metrics, overlay, panel};

pub type Series = BTreeMap<NaiveDate, f64>;

const ETF_COST: f64 = 0.0005;

/// K1: long from the first bar at/after 18:01 ET to the close of the last bar at/before 09:29 ET.
pub fn overnight(p: &Pair, x: usize, bps: f64) -> Series {
    let mut out = Series::new();
    for day in &p.days {
        let (a, b) = (day.start, day.end);
        let Some(i0) = (a..b).find(|&i| p.sm[i] >= 1) else { continue };
        let Some(i1) = (a..b).rev().find(|&i| p.sm[i] <= 929) else { continue };
        if i1 <= i0 || p.sm[i0] > 120 || p.sm[i1] < 900 {
            continue; // holiday or broken session
        }
        let r = p.px[x][i1].c / p.px[x][i0].o - 1.0 - 2.0 * bps;
        out.insert(day.date, r);
    }
    out
}

fn etfs(data: &Path, tickers: &[&str]) -> Result<Vec<Series>> {
    tickers.iter().map(|t| load(&data.join(format!("{t}.csv")))).collect()
}

/// Union calendar and per-asset daily returns (NaN when no price).
fn returns(series: &[Series]) -> (Vec<NaiveDate>, Vec<Vec<f64>>, Vec<Vec<f64>>) {
    let dates: Vec<NaiveDate> = series.iter().flat_map(|s| s.keys().copied()).collect::<BTreeSet<_>>().into_iter().collect();
    let mut rets = vec![];
    let mut px = vec![];
    for s in series {
        let (mut r, mut p) = (vec![f64::NAN; dates.len()], vec![f64::NAN; dates.len()]);
        let mut last: Option<f64> = None;
        for (t, d) in dates.iter().enumerate() {
            if let Some(&v) = s.get(d) {
                if let Some(l) = last {
                    r[t] = v / l - 1.0;
                }
                last = Some(v);
                p[t] = v;
            }
        }
        rets.push(r);
        px.push(p);
    }
    (dates, rets, px)
}

fn month_end(dates: &[NaiveDate], t: usize) -> bool {
    t + 1 >= dates.len() || dates[t + 1].month() != dates[t].month()
}

fn trailing_vol(r: &[f64], t: usize, n: usize) -> Option<f64> {
    let w: Vec<f64> = r[t.saturating_sub(n - 1)..=t].iter().copied().filter(|x| x.is_finite()).collect();
    if w.len() < n * 3 / 4 {
        return None;
    }
    let m = w.iter().sum::<f64>() / w.len() as f64;
    Some((w.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (w.len() - 1) as f64).sqrt())
}

/// Daily book with weights decided at month-end closes by `choose(t) -> weights`.
fn monthly_book(dates: &[NaiveDate], rets: &[Vec<f64>], choose: &dyn Fn(usize) -> Option<Vec<f64>>) -> Vec<f64> {
    let a = rets.len();
    let mut w = vec![0.0; a];
    let mut out = vec![0.0; dates.len()];
    for t in 0..dates.len() {
        let mut r = 0.0;
        for i in 0..a {
            if w[i] != 0.0 && rets[i][t].is_finite() {
                r += w[i] * rets[i][t];
            }
        }
        if month_end(dates, t) {
            if let Some(nw) = choose(t) {
                let turnover: f64 = nw.iter().zip(&w).map(|(x, y)| (x - y).abs()).sum();
                r -= ETF_COST * turnover;
                w = nw;
            }
        }
        out[t] = r;
    }
    out
}

pub fn risk_parity(data: &Path) -> Result<Series> {
    let s = etfs(data, &["SPY", "EFA", "EEM", "TLT", "IEF", "TIP", "GLD"])?;
    let (dates, rets, _) = returns(&s);
    let raw = monthly_book(&dates, &rets, &|t| {
        let inv: Vec<f64> = rets.iter().map(|r| trailing_vol(r, t, 60).map_or(0.0, |v| 1.0 / v.max(1e-4))).collect();
        let sum: f64 = inv.iter().sum();
        (sum > 0.0 && t >= 60).then(|| inv.iter().map(|x| x / sum).collect())
    });
    let vt = overlay(&raw, true, false);
    Ok(dates.into_iter().zip(vt).collect())
}

pub fn gtaa(data: &Path) -> Result<Series> {
    let s = etfs(data, &["SPY", "EFA", "IEF", "VNQ", "GLD"])?;
    let (dates, rets, px) = returns(&s);
    let raw = monthly_book(&dates, &rets, &|t| {
        if t < 210 {
            return None;
        }
        Some(
            px.iter()
                .map(|p| {
                    let w: Vec<f64> = p[t + 1 - 210..=t].iter().copied().filter(|x| x.is_finite()).collect();
                    let sma = w.iter().sum::<f64>() / w.len().max(1) as f64;
                    if p[t].is_finite() && w.len() > 150 && p[t] > sma { 0.2 } else { 0.0 }
                })
                .collect(),
        )
    });
    Ok(dates.into_iter().zip(raw).collect())
}

pub fn turn_of_month(data: &Path) -> Result<Series> {
    let s = etfs(data, &["QQQ"])?;
    let (dates, rets, _) = returns(&s);
    let mut out = Series::new();
    let mut nth = 0usize;
    for t in 0..dates.len() {
        nth = if t > 0 && dates[t].month() != dates[t - 1].month() { 1 } else { nth + 1 };
        let hold = (1..=3).contains(&nth) && t > 0;
        let mut r = if hold && rets[0][t].is_finite() { rets[0][t] } else { 0.0 };
        if nth == 1 || nth == 4 {
            r -= ETF_COST; // enter at the prior close / exit at the 3rd day's close
        }
        out.insert(dates[t], r);
    }
    Ok(out)
}

/// 12-month trend (Addendum I, T12), daily returns.
pub fn trend12(data: &Path) -> Result<Series> {
    let s: Vec<Series> = crate::trend::UNIVERSE.iter().map(|(t, _)| load(&data.join(format!("{t}.csv")))).collect::<Result<_>>()?;
    let pn = panel(&s);
    let (raw, _) = book(&pn, 1);
    let r = overlay(&raw, false, false);
    Ok(pn.dates.iter().copied().zip(r).collect())
}

pub fn report(name: &str, s: &Series, is: (NaiveDate, NaiveDate), oos: (NaiveDate, NaiveDate)) -> Value {
    let dates: Vec<NaiveDate> = s.keys().copied().collect();
    let r: Vec<f64> = s.values().copied().collect();
    let empty = BTreeMap::new();
    let mi = metrics(&dates, &r, is.0, Some(is.1.succ_opt().unwrap()), &empty);
    let mo = metrics(&dates, &r, oos.0, Some(oos.1.succ_opt().unwrap()), &empty);
    json!({"name": name, "is": mi, "oos": mo})
}

/// Equal-risk combination: each source divided by its own trailing 60-obs volatility (known at
/// the previous close), summed, then scaled to 10% annual volatility the same way.
pub fn combine(sources: &[(&str, &Series)], from: NaiveDate, to: NaiveDate) -> (Vec<NaiveDate>, Vec<f64>, Value) {
    let dates: Vec<NaiveDate> = sources.iter().flat_map(|(_, s)| s.keys().copied()).filter(|d| *d >= from.pred_opt().unwrap() - chrono::Duration::days(200) && *d <= to).collect::<BTreeSet<_>>().into_iter().collect();
    // outside a source's own history: NaN (no data), never 0 — a run of zeros would make its
    // volatility look tiny and its weight huge (bug found in the first K* run, Addendum K log)
    let cols: Vec<Vec<f64>> = sources
        .iter()
        .map(|(_, s)| {
            let (first, last) = (s.keys().next().copied(), s.keys().next_back().copied());
            dates.iter().map(|d| match (first, last) { (Some(a), Some(b)) if *d >= a && *d <= b => s.get(d).copied().unwrap_or(0.0), _ => f64::NAN }).collect()
        })
        .collect();
    let mut sum = vec![0.0; dates.len()];
    for c in &cols {
        for t in 1..dates.len() {
            if !c[t].is_finite() {
                continue;
            }
            if let Some(v) = trailing_vol(c, t - 1, 60) {
                if v > 0.0 {
                    sum[t] += c[t] / v * 0.01;
                }
            }
        }
    }
    let mut out = vec![0.0; dates.len()];
    for t in 1..dates.len() {
        if let Some(v) = trailing_vol(&sum, t - 1, 60) {
            if v > 0.0 {
                out[t] = sum[t] * (0.10 / (v * 252f64.sqrt())).min(3.0);
            }
        }
    }
    // correlation matrix of the components inside the window
    let idx: Vec<usize> = (0..dates.len()).filter(|&t| dates[t] >= from).collect();
    let corr = |a: &[f64], b: &[f64]| -> f64 {
        let (x, y): (Vec<f64>, Vec<f64>) = idx.iter().filter(|&&t| a[t].is_finite() && b[t].is_finite()).map(|&t| (a[t], b[t])).unzip();
        let n = x.len() as f64;
        let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
        let c: f64 = x.iter().zip(&y).map(|(p, q)| (p - mx) * (q - my)).sum();
        let vx: f64 = x.iter().map(|p| (p - mx).powi(2)).sum();
        let vy: f64 = y.iter().map(|q| (q - my).powi(2)).sum();
        c / (vx * vy).sqrt()
    };
    let names: Vec<&str> = sources.iter().map(|s| s.0).collect();
    let m: Vec<Vec<f64>> = cols.iter().map(|a| cols.iter().map(|b| corr(a, b)).collect()).collect();
    (dates, out, json!({"names": names, "corr": m}))
}
