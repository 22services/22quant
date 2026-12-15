//! Addendum S: NQ/ES lead-lag "catch-up" (SMT-style divergence) on 1-minute bars.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde_json::{json, Value};

use crate::pair::{Pair, ES, NQ};

const RTH: (u16, u16) = (930, 1320); // 09:30 → 16:00 ET in session minutes
const ENTRY: (u16, u16) = (935, 1305); // 09:35 → 15:45

fn consecutive(p: &Pair, a: usize, b: usize) -> bool {
    b < p.ts.len() && p.day_of[a] == p.day_of[b] && (p.ts[b] - p.ts[a]).num_minutes() == (b - a) as i64
}

fn rth(p: &Pair, i: usize) -> bool {
    p.sm[i] >= RTH.0 && p.sm[i] < RTH.1
}

fn corr(x: &[f64], y: &[f64]) -> f64 {
    let n = x.len() as f64;
    if n < 30.0 {
        return f64::NAN;
    }
    let (mx, my) = (x.iter().sum::<f64>() / n, y.iter().sum::<f64>() / n);
    let c: f64 = x.iter().zip(y).map(|(a, b)| (a - mx) * (b - my)).sum();
    let vx: f64 = x.iter().map(|a| (a - mx).powi(2)).sum();
    let vy: f64 = y.iter().map(|b| (b - my).powi(2)).sum();
    c / (vx * vy).sqrt()
}

/// Part 1: cross-correlations of 1-minute changes by year.
pub fn who_leads(p: &Pair) -> Vec<Value> {
    let n = p.ts.len();
    let d = |x: usize, i: usize| p.px[x][i].c - p.px[x][i - 1].c;
    let mut out = vec![];
    for y in 2010..=2026 {
        let idx: Vec<usize> = (1..n.saturating_sub(4)).filter(|&i| p.ts[i].year() == y && rth(p, i) && consecutive(p, i - 1, i + 3)).collect();
        let mut row = json!({"year": y, "n": idx.len()});
        for k in 0..=3usize {
            let es_nq = corr(&idx.iter().map(|&i| d(ES, i)).collect::<Vec<_>>(), &idx.iter().map(|&i| d(NQ, i + k)).collect::<Vec<_>>());
            let nq_es = corr(&idx.iter().map(|&i| d(NQ, i)).collect::<Vec<_>>(), &idx.iter().map(|&i| d(ES, i + k)).collect::<Vec<_>>());
            row[format!("es_to_nq_{k}")] = json!(es_nq);
            row[format!("nq_to_es_{k}")] = json!(nq_es);
        }
        row["nq_auto_1"] = json!(corr(&idx.iter().map(|&i| d(NQ, i)).collect::<Vec<_>>(), &idx.iter().map(|&i| d(NQ, i + 1)).collect::<Vec<_>>()));
        row["es_auto_1"] = json!(corr(&idx.iter().map(|&i| d(ES, i)).collect::<Vec<_>>(), &idx.iter().map(|&i| d(ES, i + 1)).collect::<Vec<_>>()));
        out.push(row);
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub late: usize,
    pub l: usize,
    pub z: f64,
    pub h: usize,
}

/// Trades of one rule: (entry time, gross points, net points).
pub fn trades(p: &Pair, r: &Rule, cost_pts: f64) -> Vec<(DateTime<Utc>, f64, f64)> {
    let lead = if r.late == NQ { ES } else { NQ };
    let n = p.ts.len();
    let d = |x: usize, i: usize| p.px[x][i].c - p.px[x][i - 1].c;
    let mut out = vec![];
    let mut i = 61;
    while i + r.h < n {
        if !(p.sm[i] >= ENTRY.0 && p.sm[i] < ENTRY.1) || !consecutive(p, i - 60, i + r.h) {
            i += 1;
            continue;
        }
        let sd = |x: usize| {
            let v: Vec<f64> = (i - 59..=i).map(|k| d(x, k)).collect();
            let m = v.iter().sum::<f64>() / 60.0;
            (v.iter().map(|a| (a - m).powi(2)).sum::<f64>() / 59.0).sqrt()
        };
        let (sl, sx) = (sd(lead), sd(r.late));
        if sl <= 0.0 || sx <= 0.0 {
            i += 1;
            continue;
        }
        let rl = p.px[lead][i].c - p.px[lead][i - r.l].c;
        let rx = p.px[r.late][i].c - p.px[r.late][i - r.l].c;
        // divergence in σ units of a 1-minute move, scaled by √L
        let z = (rl / sl - rx / sx) / (r.l as f64).sqrt();
        if z.abs() > r.z {
            let dir = z.signum();
            let gross = dir * (p.px[r.late][i + r.h].c - p.px[r.late][i + 1].o);
            out.push((p.ts[i], gross, gross - cost_pts));
            i += r.h + 1;
        } else {
            i += 1;
        }
    }
    out
}

pub fn stats(t: &[(DateTime<Utc>, f64, f64)], from: NaiveDate, to: NaiveDate) -> Value {
    let v: Vec<(f64, f64)> = t.iter().filter(|x| x.0.date_naive() >= from && x.0.date_naive() <= to).map(|x| (x.1, x.2)).collect();
    let n = v.len() as f64;
    if n < 30.0 {
        return json!({"n": v.len()});
    }
    let g = v.iter().map(|x| x.0).sum::<f64>() / n;
    let m = v.iter().map(|x| x.1).sum::<f64>() / n;
    let sd = (v.iter().map(|x| (x.1 - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    json!({"n": v.len(), "gross_pts": g, "net_pts": m, "t": m / sd * n.sqrt(), "win": v.iter().filter(|x| x.1 > 0.0).count() as f64 / n})
}
