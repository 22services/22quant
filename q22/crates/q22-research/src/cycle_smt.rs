//! NQ/ES divergence at time-cycle levels, with stacked confirmations
//! (research/PREREGISTRATION.md, Addendum D).
//!
//! Pipeline: [`signals`] finds, per cycle, the first divergence (one index takes its previous-cycle
//! high or low, the other does not) that turns into a signal (optionally confirmed by a 5-minute
//! engulfing candle). News and session filters, stops and targets are then applied by [`variant`],
//! which simulates without overlapping trades.

use std::collections::BTreeMap;

use chrono::Datelike;
use serde::Serialize;

use crate::cycles::{cycles, hl, CycleSpec, SM_END, SPECS};
use crate::pair::{Ohlc, Pair};
use crate::sim::{simulate, Trade};

const TICK: f64 = 0.25;
/// Scheduled US release minutes in session minutes: 08:30, 10:00, 14:00 ET.
const RELEASES: [u16; 3] = [870, 960, 1200];
const SM_NY_FROM: u16 = 780; // 07:00 ET
const SM_NY_TO: u16 = 1290; // 15:30 ET

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Dir {
    Rev,
    Cont,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum News {
    Any,
    Post,
    Quiet,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Sess {
    All,
    Ny,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Stop {
    Struct,
    Candle,
    Atr,
}
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize)]
pub enum Target {
    R(f64),
    Liq,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Key {
    pub cycle: u16,
    pub dir: Dir,
    pub engulf: bool,
    pub news: News,
    pub sess: Sess,
    pub stop: Stop,
    pub target: Target,
}

impl Key {
    pub fn id(&self) -> String {
        let t = match self.target {
            Target::R(r) => format!("{r}R"),
            Target::Liq => "LIQ".into(),
        };
        format!("{}m|{:?}|{}|{:?}|{:?}|{:?}|{}", self.cycle, self.dir, if self.engulf { "engulf" } else { "raw" }, self.news, self.sess, self.stop, t)
    }
    /// The 15 stop × target siblings share this.
    pub fn cell(&self) -> String {
        format!("{}m|{:?}|{}|{:?}|{:?}", self.cycle, self.dir, self.engulf, self.news, self.sess)
    }
}

pub const TARGETS: [Target; 5] = [Target::R(1.0), Target::R(1.5), Target::R(2.0), Target::R(3.0), Target::Liq];
pub const STOPS: [Stop; 3] = [Stop::Struct, Stop::Candle, Stop::Atr];

/// The whole registered grid (2,160 keys).
pub fn grid() -> Vec<Key> {
    let mut out = vec![];
    for spec in SPECS {
        for dir in [Dir::Rev, Dir::Cont] {
            for engulf in [false, true] {
                for news in [News::Any, News::Post, News::Quiet] {
                    for sess in [Sess::All, Sess::Ny] {
                        for stop in STOPS {
                            for target in TARGETS {
                                out.push(Key { cycle: spec.len, dir, engulf, news, sess, stop, target });
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Signal {
    pub day: usize,
    pub side: f64,
    pub signal_idx: usize,
    pub entry_idx: usize,
    pub struct_stop: f64,
    pub candle_stop: f64,
    /// untaken levels in the trade direction, nearest first
    pub liq: Vec<f64>,
}

/// Release minutes detected on `day` (NQ 1-minute range ≥ 3× the mean range of the 30 minutes
/// before). Causal: a release is known at the close of its bar.
pub fn releases(p: &Pair, d: usize) -> Vec<u16> {
    let mut out = vec![];
    for m in RELEASES {
        let Some(i) = p.at_minute(d, m) else { continue };
        if p.sm[i] != m {
            continue;
        }
        let Some(a) = p.at_minute(d, m - 30) else { continue };
        if i < a + 20 {
            continue;
        }
        let mean = p.px[0][a..i].iter().map(|b| b.h - b.l).sum::<f64>() / (i - a) as f64;
        let r = p.px[0][i].h - p.px[0][i].l;
        if mean > 0.0 && r >= 3.0 * mean {
            out.push(m);
        }
    }
    out
}

fn news_ok(news: News, rel: &[u16], sm: u16) -> bool {
    match news {
        News::Any => true,
        News::Post => rel.iter().any(|&m| sm > m && sm - m <= 20),
        News::Quiet => !rel.iter().any(|&m| m <= sm),
    }
}

/// 5-minute candle starting at session minute `s` (clock-aligned), as bar range `[a, b)`.
fn candle5(p: &Pair, x: usize, d: usize, s: u16) -> Option<(Ohlc, usize, usize)> {
    let day = &p.days[d];
    let a = day.start + p.sm[day.start..day.end].partition_point(|&m| m < s);
    let b = a + p.sm[a..day.end].partition_point(|&m| m < s + 5);
    if b <= a {
        return None;
    }
    let (h, l) = hl(p, x, a, b);
    Some((Ohlc { o: p.px[x][a].o, h, l, c: p.px[x][b - 1].c }, a, b))
}

fn engulfs(prev: &Ohlc, cur: &Ohlc, side: f64) -> bool {
    if side < 0.0 {
        prev.c > prev.o && cur.c < cur.o && cur.o >= prev.c && cur.c < prev.o
    } else {
        prev.c < prev.o && cur.c > cur.o && cur.o <= prev.c && cur.c > prev.o
    }
}

/// Signals for traded index `x` with peer `y` over `days`, for one cycle length, direction and
/// engulfing setting. At most one per cycle.
pub fn signals(p: &Pair, x: usize, y: usize, days: &[usize], spec: CycleSpec, dir: Dir, engulf: bool) -> Vec<Signal> {
    let mut out = vec![];
    for &d in days {
        let day = &p.days[d];
        let Some(flat) = day.flat_idx else { continue };
        let cyc = cycles(p, d, spec.len);
        for (ci, w) in cyc.windows(2).enumerate() {
            let ((k0, a0, b0), (k1, a1, b1)) = (w[0], w[1]);
            if k1 != k0 + 1 || a1 > flat {
                continue;
            }
            let cycle_end_sm = ((k1 as u16 + 1) * spec.len).min(SM_END);
            let prev = [hl(p, x, a0, b0), hl(p, y, a0, b0)]; // (high, low) for x, y
            // took[asset][0 = high, 1 = low]: first bar index at which it was taken
            let mut took = [[None::<usize>; 2]; 2];
            let mut done = [false; 2];
            let mut found = None;
            'scan: for i in a1..b1 {
                for (j, a) in [x, y].into_iter().enumerate() {
                    let b = p.px[a][i];
                    if took[j][0].is_none() && b.h >= prev[j].0 + TICK {
                        took[j][0] = Some(i);
                    }
                    if took[j][1].is_none() && b.l <= prev[j].1 - TICK {
                        took[j][1] = Some(i);
                    }
                }
                for s in 0..2 {
                    if done[s] {
                        continue;
                    }
                    let (tx, ty) = (took[0][s].is_some(), took[1][s].is_some());
                    if tx == ty {
                        if tx {
                            done[s] = true; // both took: no divergence on this side any more
                        }
                        continue;
                    }
                    done[s] = true; // first divergence on this side
                    let x_leads = tx;
                    let side = match (dir, s) {
                        (Dir::Rev, 0) => -1.0,
                        (Dir::Rev, _) => 1.0,
                        (Dir::Cont, _) if !x_leads => continue,
                        (Dir::Cont, 0) => 1.0,
                        (Dir::Cont, _) => -1.0,
                    };
                    let laggard = if x_leads { 1 } else { 0 };
                    let lag_asset = [x, y][laggard];
                    let lag_level = if s == 0 { prev[laggard].0 + TICK } else { prev[laggard].1 - TICK };
                    let lag_taken_by = |j: usize| -> bool {
                        let (h, l) = hl(p, lag_asset, i, j + 1);
                        if s == 0 { h >= lag_level } else { l <= lag_level }
                    };
                    let (sig, cstop) = if !engulf {
                        let b = p.px[x][i];
                        (i, if side < 0.0 { b.h + TICK } else { b.l - TICK })
                    } else {
                        let sm_ev = p.sm[i];
                        let mut s0 = sm_ev - sm_ev % 5;
                        let mut hit = None;
                        while s0 + 5 <= (sm_ev + 30).min(cycle_end_sm) {
                            if let (Some((prv, _, _)), Some((cur, _, cb))) = (candle5(p, x, d, s0.saturating_sub(5)), candle5(p, x, d, s0)) {
                                if s0 >= 5 && engulfs(&prv, &cur, side) {
                                    if lag_taken_by(cb - 1) {
                                        break; // the divergence dissolved first
                                    }
                                    hit = Some((cb - 1, if side < 0.0 { cur.h + TICK } else { cur.l - TICK }));
                                    break;
                                }
                            }
                            s0 += 5;
                        }
                        match hit {
                            Some(h) => h,
                            None => continue,
                        }
                    };
                    if sig + 1 > flat || sig + 1 >= day.end {
                        continue;
                    }
                    let (eh, el) = hl(p, x, i, sig + 1);
                    let struct_stop = if side < 0.0 { eh + TICK } else { el - TICK };
                    // untaken liquidity in the trade direction
                    let entry = p.px[x][sig + 1].o;
                    let mut liq = vec![];
                    let mut consider = |lvl: f64, from: usize| {
                        let (h, l) = hl(p, x, from, sig + 1);
                        let untaken = if side < 0.0 { l > lvl } else { h < lvl };
                        if untaken && side * (lvl - entry) > 0.0 {
                            liq.push(lvl);
                        }
                    };
                    for &(_, ca, cb) in &cyc[..=ci] {
                        let (h, l) = hl(p, x, ca, cb);
                        consider(if side < 0.0 { l } else { h }, cb);
                    }
                    if d > 0 {
                        consider(if side < 0.0 { p.days[d - 1].low[x] } else { p.days[d - 1].high[x] }, day.start);
                    }
                    liq.sort_by(|a, b| (side * (a - entry)).partial_cmp(&(side * (b - entry))).unwrap());
                    found = Some(Signal { day: d, side, signal_idx: sig, entry_idx: sig + 1, struct_stop, candle_stop: cstop, liq });
                    break 'scan;
                }
            }
            if let Some(s) = found {
                out.push(s);
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct VarStats {
    pub n: usize,
    pub mean_r: f64,
    pub t: f64,
    pub win: f64,
    pub sr: f64,
    pub skew: f64,
    pub kurt: f64,
    pub usd: f64,
    pub mean_r_x2: f64,
    /// mean R before costs (diagnostic: does a filter add signal, or only cut costs?)
    pub gross_r: f64,
    pub years_pos: f64,
    pub per_year: f64,
    #[serde(skip)]
    pub r: Vec<f64>,
    pub years: BTreeMap<i32, (usize, f64)>,
}

fn describe(p: &Pair, rows: &[(usize, f64, f64, f64, f64)]) -> VarStats {
    let n = rows.len();
    if n < 2 {
        return VarStats { n, ..Default::default() };
    }
    let r: Vec<f64> = rows.iter().map(|x| x.1).collect();
    let m = r.iter().sum::<f64>() / n as f64;
    let sd = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
    let skew = r.iter().map(|x| ((x - m) / sd).powi(3)).sum::<f64>() / n as f64;
    let kurt = r.iter().map(|x| ((x - m) / sd).powi(4)).sum::<f64>() / n as f64;
    let mut years: BTreeMap<i32, (usize, f64)> = BTreeMap::new();
    for row in rows {
        let e = years.entry(p.days[row.0].date.year()).or_default();
        e.0 += 1;
        e.1 += row.1;
    }
    let el: Vec<_> = years.values().filter(|v| v.0 >= 10).collect();
    let years_pos = if el.is_empty() { 0.0 } else { el.iter().filter(|v| v.1 > 0.0).count() as f64 / el.len() as f64 };
    let span = (p.days[rows[n - 1].0].date - p.days[rows[0].0].date).num_days().max(1) as f64 / 365.25;
    VarStats {
        n,
        mean_r: m,
        t: if sd > 0.0 { m / (sd / (n as f64).sqrt()) } else { 0.0 },
        win: r.iter().filter(|x| **x > 0.0).count() as f64 / n as f64,
        sr: if sd > 0.0 { m / sd } else { 0.0 },
        skew,
        kurt,
        usd: rows.iter().map(|x| x.2).sum(),
        mean_r_x2: rows.iter().map(|x| x.3).sum::<f64>() / n as f64,
        gross_r: rows.iter().map(|x| x.4).sum::<f64>() / n as f64,
        years_pos,
        per_year: n as f64 / span,
        r,
        years,
    }
}

/// Apply news/session filters, the stop and the target; simulate without overlap.
pub fn variant(p: &Pair, x: usize, sigs: &[Signal], rel: &BTreeMap<usize, Vec<u16>>, k: &Key) -> VarStats {
    let mut rows = vec![];
    let mut busy_until = 0usize;
    let empty = vec![];
    for s in sigs {
        if s.entry_idx <= busy_until && busy_until > 0 {
            continue;
        }
        let sm = p.sm[s.signal_idx];
        if k.sess == Sess::Ny && !(SM_NY_FROM..=SM_NY_TO).contains(&sm) {
            continue;
        }
        if !news_ok(k.news, rel.get(&s.day).unwrap_or(&empty), sm) {
            continue;
        }
        let day = &p.days[s.day];
        let atr = day.atr[x];
        let o = p.px[x][s.entry_idx].o;
        let raw = match k.stop {
            Stop::Struct => s.struct_stop,
            Stop::Candle => s.candle_stop,
            Stop::Atr => o - s.side * 0.10 * atr,
        };
        let risk = (s.side * (o - raw)).max(0.03 * atr);
        let stop = o - s.side * risk;
        let target = match k.target {
            Target::R(m) => o + s.side * m * risk,
            Target::Liq => match s.liq.iter().find(|l| s.side * (**l - o) >= risk) {
                Some(l) => *l,
                None => continue,
            },
        };
        let Some(flat) = day.flat_idx else { continue };
        let t = Trade { day: s.day, asset: x, side: s.side, entry_idx: s.entry_idx, stop, target: Some(target), exit_idx: flat };
        let Some(out) = simulate(p, &t, 1.0) else { continue };
        let x2 = simulate(p, &t, 2.0).map(|o| o.r).unwrap_or(out.r);
        busy_until = s.entry_idx + out.bars - 1;
        rows.push((s.day, out.r, out.usd, x2, out.r_gross));
    }
    describe(p, &rows)
}

/// Signal sets for every (cycle, dir, engulf) — 12 per traded index.
pub fn all_signals(p: &Pair, x: usize, y: usize, days: &[usize]) -> BTreeMap<(u16, Dir, bool), Vec<Signal>> {
    let mut out = BTreeMap::new();
    std::thread::scope(|sc| {
        let hs: Vec<_> = SPECS
            .iter()
            .flat_map(|spec| [Dir::Rev, Dir::Cont].into_iter().flat_map(move |dir| [false, true].into_iter().map(move |e| (*spec, dir, e))))
            .map(|(spec, dir, e)| sc.spawn(move || ((spec.len, dir, e), signals(p, x, y, days, spec, dir, e))))
            .collect();
        for h in hs {
            let (k, v) = h.join().expect("signal thread");
            out.insert(k, v);
        }
    });
    out
}

pub fn release_map(p: &Pair, days: &[usize]) -> BTreeMap<usize, Vec<u16>> {
    days.iter().map(|&d| (d, releases(p, d))).filter(|(_, v)| !v.is_empty()).collect()
}

/// Evaluate `keys` in parallel (4 threads by default).
pub fn run_grid(p: &Pair, x: usize, sigs: &BTreeMap<(u16, Dir, bool), Vec<Signal>>, rel: &BTreeMap<usize, Vec<u16>>, keys: &[Key]) -> Vec<VarStats> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = keys.len().div_ceil(threads).max(1);
    let mut out = vec![VarStats::default(); keys.len()];
    std::thread::scope(|sc| {
        for (slot, ks) in out.chunks_mut(chunk).zip(keys.chunks(chunk)) {
            sc.spawn(move || {
                for (o, k) in slot.iter_mut().zip(ks) {
                    *o = variant(p, x, &sigs[&(k.cycle, k.dir, k.engulf)], rel, k);
                }
            });
        }
    });
    out
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PostNews {
    pub cycle: u16,
    pub n: usize,
    /// forward move from the next open, signed for a *fade* of the divergence (positive = reversal
    /// works, negative = the break continues), in daily-ATR units: +15, +30, +60 min, 15:55 ET
    pub mean: [f64; 4],
    pub t: [f64; 4],
}

/// Exploratory (D-9): the first NQ/ES divergence at the previous-cycle levels in the 20 minutes
/// after each detected release, and what price does next. Not a trading rule.
pub fn post_news_drift(p: &Pair, x: usize, y: usize, days: &[usize], rel: &BTreeMap<usize, Vec<u16>>, spec: CycleSpec) -> PostNews {
    let mut acc: [Vec<f64>; 4] = Default::default();
    for &d in days {
        let Some(ms) = rel.get(&d) else { continue };
        let day = &p.days[d];
        let Some(flat) = day.flat_idx else { continue };
        let cyc = cycles(p, d, spec.len);
        for &m in ms {
            let k = (m / spec.len) as usize;
            let Some(pos) = cyc.iter().position(|c| c.0 == k) else { continue };
            if pos == 0 || cyc[pos - 1].0 + 1 != k {
                continue;
            }
            let (_, a0, b0) = cyc[pos - 1];
            let (_, a1, b1) = cyc[pos];
            let prev = [hl(p, x, a0, b0), hl(p, y, a0, b0)];
            let mut took = [[false; 2]; 2];
            let mut ev = None;
            for i in a1..b1 {
                for (j, a) in [x, y].into_iter().enumerate() {
                    took[j][0] |= p.px[a][i].h >= prev[j].0 + TICK;
                    took[j][1] |= p.px[a][i].l <= prev[j].1 - TICK;
                }
                if p.sm[i] <= m {
                    continue; // divergences before the release do not count; state carries over
                }
                if p.sm[i] > m + 20 {
                    break;
                }
                if took[0][0] != took[1][0] {
                    ev = Some((i, -1.0));
                    break;
                }
                if took[0][1] != took[1][1] {
                    ev = Some((i, 1.0));
                    break;
                }
            }
            let Some((i, side)) = ev else { continue };
            if i + 1 > flat {
                continue;
            }
            let o = p.px[x][i + 1].o;
            let atr = day.atr[x];
            for (q, h) in [15u16, 30, 60, 9999].into_iter().enumerate() {
                let j = if h == 9999 { flat } else { p.at_minute(d, p.sm[i + 1].saturating_add(h)).map(|z| z.min(flat)).unwrap_or(flat) };
                acc[q].push(side * (p.px[x][j].c - o) / atr);
            }
        }
    }
    let mut r = PostNews { cycle: spec.len, n: acc[0].len(), ..Default::default() };
    for (q, v) in acc.iter().enumerate() {
        if v.len() > 1 {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let sd = (v.iter().map(|z| (z - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt();
            r.mean[q] = m;
            r.t[q] = m / (sd / (v.len() as f64).sqrt());
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engulfing_rules_and_grid_size() {
        let up = Ohlc { o: 100.0, h: 101.0, l: 99.5, c: 100.8 };
        let bear = Ohlc { o: 100.8, h: 101.2, l: 99.0, c: 99.6 };
        assert!(engulfs(&up, &bear, -1.0));
        assert!(!engulfs(&up, &bear, 1.0));
        let small = Ohlc { o: 100.8, h: 101.0, l: 100.2, c: 100.3 };
        assert!(!engulfs(&up, &small, -1.0)); // body does not cover the previous open
        let down = Ohlc { o: 100.8, h: 101.0, l: 99.9, c: 100.0 };
        let bull = Ohlc { o: 100.0, h: 101.3, l: 99.8, c: 101.1 };
        assert!(engulfs(&down, &bull, 1.0));
        assert_eq!(grid().len(), 1080);
        assert!(news_ok(News::Post, &[870], 885) && !news_ok(News::Post, &[870], 891) && !news_ok(News::Post, &[870], 870));
        assert!(news_ok(News::Quiet, &[960], 900) && !news_ok(News::Quiet, &[960], 961));
    }
}
