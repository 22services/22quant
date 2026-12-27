//! Addendum V: confirmation layers on top of NQ/ES SMT divergences — a fixed, mechanical search
//! (research/PREREGISTRATION.md). Selection uses IS only; at most 10 finalists see OOS.

use std::io::BufRead;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use crate::pair::{Pair, ES, NQ};
use crate::smt::{self, Bar, FLAT_SM};

const TICK: f64 = 0.25;
/// Round-trip cost in points (MNQ, MES) and $ per point of the micro contracts.
pub const COST: [f64; 2] = [1.0, 0.7];
pub const MULT: [f64; 2] = [2.0, 5.0];
pub const BASES: [&str; 4] = ["E15", "E60", "E240", "EKZ"];
pub const EXITS: [&str; 4] = ["X1 time", "X2 16:44", "X3 2R", "X4 liquidity"];
const X1_MIN: [i64; 4] = [60, 120, 240, 60];

// ───────────────────────────── extra columns: volume, contract, offset ─────────────────────────────

pub struct Extras {
    pub vol: [Vec<f32>; 2],
    pub off: [Vec<f32>; 2],
    pub con: [Vec<u16>; 2],
    pub names: [Vec<String>; 2],
}

fn read_extras(path: &Path) -> Result<(Vec<i64>, Vec<f32>, Vec<f32>, Vec<u16>, Vec<String>)> {
    let f = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut lines = std::io::BufReader::with_capacity(1 << 20, f).lines();
    let header = lines.next().ok_or_else(|| anyhow!("empty file"))??;
    if !header.starts_with("unix_timestamp,open,high,low,close,volume,contract,offset") {
        return Err(anyhow!("{}: unexpected header {header:?}", path.display()));
    }
    let (mut ts, mut vol, mut off, mut con) = (vec![], vec![], vec![], vec![]);
    let mut names: Vec<String> = vec![];
    for line in lines {
        let line = line?;
        let v: Vec<&str> = line.split(',').collect();
        if v.len() < 8 {
            continue;
        }
        ts.push(v[0].parse::<i64>()?);
        vol.push(v[5].parse::<f32>().unwrap_or(0.0));
        let c = match names.iter().position(|n| n == v[6]) {
            Some(i) => i,
            None => {
                names.push(v[6].to_string());
                names.len() - 1
            }
        };
        con.push(c as u16);
        off.push(v[7].parse::<f32>().unwrap_or(0.0));
    }
    Ok((ts, vol, off, con, names))
}

pub fn extras(p: &Pair, nq: &Path, es: &Path) -> Result<Extras> {
    let mut out = Extras { vol: [vec![], vec![]], off: [vec![], vec![]], con: [vec![], vec![]], names: [vec![], vec![]] };
    for (x, path) in [(NQ, nq), (ES, es)] {
        let (ts, vol, off, con, names) = read_extras(path)?;
        let (mut v, mut o, mut c) = (Vec::with_capacity(p.ts.len()), Vec::with_capacity(p.ts.len()), Vec::with_capacity(p.ts.len()));
        let mut j = 0usize;
        for t in &p.ts {
            let t = t.timestamp();
            while j < ts.len() && ts[j] < t {
                j += 1;
            }
            if j < ts.len() && ts[j] == t {
                v.push(vol[j]);
                o.push(off[j]);
                c.push(con[j]);
            } else {
                return Err(anyhow!("timestamp {t} of the aligned pair not found in {}", path.display()));
            }
        }
        out.vol[x] = v;
        out.off[x] = o;
        out.con[x] = c;
        out.names[x] = names;
    }
    Ok(out)
}

// ───────────────────────────── events ─────────────────────────────

#[derive(Clone, Debug)]
pub struct Ev {
    pub base: usize,
    pub dec: usize,
    pub entry: usize,
    pub bar_first: usize,
    pub day: usize,
    pub side: i8,
    pub sweeper: usize,
    pub reclaim: bool,
    pub ref_sw: f64,
    pub ref_ho: f64,
    pub ref_start: usize,
    pub ref_bar_first: usize,
    pub sw_ext: f64,
    pub bar_h: [f64; 2],
    pub bar_l: [f64; 2],
    pub excess: f64,
    pub dist: f64,
    pub age: f64,
    pub equal: bool,
    pub level: u8,
    pub volspike: bool,
}

pub fn prefix_vol(ex: &Extras) -> [Vec<f64>; 2] {
    let mk = |v: &Vec<f32>| {
        let mut p = Vec::with_capacity(v.len() + 1);
        p.push(0.0);
        let mut s = 0.0f64;
        for x in v {
            s += *x as f64;
            p.push(s);
        }
        p
    };
    [mk(&ex.vol[0]), mk(&ex.vol[1])]
}

fn entry_ok(p: &Pair, last: usize, day: u32) -> Option<usize> {
    let e = last + 1;
    (e < p.ts.len() && p.day_of[e] == day && p.sm[e] < FLAT_SM && (p.ts[e] - p.ts[last]).num_minutes() <= 5).then_some(e)
}

/// Swing-point SMT on `b` (same definition as T-SW), with the extra fields the layers need.
pub fn swing_events(p: &Pair, b: &[Bar], a: &[[f64; 2]], pv: &[Vec<f64>; 2], base: usize) -> Vec<Ev> {
    let mut out = vec![];
    for sweeper in [ES, NQ] {
        let holder = 1 - sweeper;
        for side in [-1i8, 1] {
            let ext = |t: usize, x: usize| if side < 0 { b[t].l[x] } else { -b[t].h[x] };
            let cl = |t: usize, x: usize| if side < 0 { b[t].c[x] } else { -b[t].c[x] };
            let is_sw = |u: usize| {
                let v = ext(u, sweeper);
                v < ext(u - 1, sweeper) && v < ext(u - 2, sweeper) && v <= ext(u + 1, sweeper) && v <= ext(u + 2, sweeper)
            };
            let bv = |k: usize| pv[sweeper][b[k].last + 1] - pv[sweeper][b[k].first];
            for t in 20..b.len() {
                if !(a[t][0] > 0.0 && a[t][1] > 0.0) {
                    continue;
                }
                let lo = t.saturating_sub(64).max(2);
                let mut m_sw = ext(t - 1, sweeper).min(ext(t - 2, sweeper));
                let mut res = None;
                let mut s = t - 3;
                while s >= lo {
                    let v = ext(s, sweeper);
                    if is_sw(s) && m_sw >= v {
                        let rh = ext(s - 1, holder).min(ext(s, holder)).min(ext(s + 1, holder));
                        if (s + 2..t).all(|u| ext(u, holder) >= rh) {
                            res = Some((v, rh, s));
                        }
                        break;
                    }
                    m_sw = m_sw.min(v);
                    s -= 1;
                }
                let Some((rs, rh, sb)) = res else { continue };
                if !(ext(t, sweeper) <= rs - TICK && ext(t, holder) >= rh) {
                    continue;
                }
                let Some(entry) = entry_ok(p, b[t].last, b[t].day) else { continue };
                let tol = 0.1 * a[t][sweeper];
                let equal = (lo..=t - 3).any(|u| u != sb && is_sw(u) && (ext(u, sweeper) - rs).abs() <= tol);
                let avg = (t - 20..t).map(bv).sum::<f64>() / 20.0;
                let sgn = |v: f64| if side < 0 { v } else { -v };
                out.push(Ev {
                    base,
                    dec: b[t].last,
                    entry,
                    bar_first: b[t].first,
                    day: b[t].day as usize,
                    side,
                    sweeper,
                    reclaim: cl(t, sweeper) > rs,
                    ref_sw: sgn(rs),
                    ref_ho: sgn(rh),
                    ref_start: b[sb].first,
                    ref_bar_first: b[sb].first,
                    sw_ext: sgn(ext(t, sweeper)),
                    bar_h: b[t].h,
                    bar_l: b[t].l,
                    excess: (rs - ext(t, sweeper)) / a[t][sweeper],
                    dist: (cl(t, holder) - rh) / a[t][holder],
                    age: (t - sb) as f64,
                    equal,
                    level: 9,
                    volspike: avg > 0.0 && bv(t) >= 1.5 * avg,
                });
            }
        }
    }
    out.sort_by_key(|e| (e.entry, e.sweeper, e.side));
    out
}

/// Killzone session-liquidity SMT (definition U) with the extra fields. `b5`/`a5`/`bar5_of` are the
/// 5-minute bars, their ATR and the minute → bar map.
pub fn killzone_events(p: &Pair, b5: &[Bar], a5: &[[f64; 2]], bar5_of: &[u32], pv: &[Vec<f64>; 2]) -> Vec<Ev> {
    use smt::Level;
    let mut out = vec![];
    for (li, lv) in [Level::Pd, Level::On, Level::As, Level::Lo].into_iter().enumerate() {
        for d in 1..p.days.len() {
            let day = &p.days[d];
            let at = |x: u16| (day.start..day.end).find(|&i| p.sm[i] >= x);
            let (Some(w0), Some(w1)) = (at(smt::KZ.0), at(smt::KZ.1)) else { continue };
            let (a, bnd) = match lv {
                Level::Pd => match p.days[d - 1].rth_start {
                    Some(s) => (s, p.days[d - 1].rth_end),
                    None => continue,
                },
                Level::On => (day.start, w0),
                Level::As => match (at(120), at(360)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => continue,
                },
                Level::Lo => match (at(480), at(660)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => continue,
                },
            };
            if bnd <= a || bnd > w0 {
                continue;
            }
            let mut hi = [f64::NEG_INFINITY; 2];
            let mut lo = [f64::INFINITY; 2];
            for i in a..bnd {
                for x in 0..2 {
                    hi[x] = hi[x].max(p.px[x][i].h);
                    lo[x] = lo[x].min(p.px[x][i].l);
                }
            }
            for side in [-1i8, 1] {
                let lvl = |x: usize| if side < 0 { lo[x] } else { hi[x] };
                let took = |x: usize, i: usize| if side < 0 { p.px[x][i].l <= lvl(x) - TICK } else { p.px[x][i].h >= lvl(x) + TICK };
                if (bnd..w0).any(|i| took(0, i) || took(1, i)) {
                    continue;
                }
                let mut i = w0;
                while i < w1 {
                    let bk = p.sm[i] / 5;
                    let mut j = i;
                    let mut t = [false; 2];
                    while j < w1 && p.sm[j] / 5 == bk {
                        t[0] |= took(0, j);
                        t[1] |= took(1, j);
                        j += 1;
                    }
                    let last = j - 1;
                    if t[0] || t[1] {
                        if t[0] != t[1] {
                            let sw = if t[0] { 0 } else { 1 };
                            let ho = 1 - sw;
                            if let Some(entry) = entry_ok(p, last, p.day_of[last]) {
                                let k = bar5_of[last] as usize;
                                let (mut bh, mut bl) = ([f64::NEG_INFINITY; 2], [f64::INFINITY; 2]);
                                for m in i..=last {
                                    for x in 0..2 {
                                        bh[x] = bh[x].max(p.px[x][m].h);
                                        bl[x] = bl[x].min(p.px[x][m].l);
                                    }
                                }
                                let swx = if side < 0 { bl[sw] } else { bh[sw] };
                                let cls = p.px[sw][last].c;
                                let clh = p.px[ho][last].c;
                                let at5 = a5[k];
                                let bv = |kk: usize| pv[sw][b5[kk].last + 1] - pv[sw][b5[kk].first];
                                let avg = if k >= 20 { (k - 20..k).map(bv).sum::<f64>() / 20.0 } else { 0.0 };
                                let cur = pv[sw][last + 1] - pv[sw][i];
                                let (excess, dist, reclaim) = if side < 0 { ((lvl(sw) - swx) / at5[sw], (clh - lvl(ho)) / at5[ho], cls > lvl(sw)) } else { ((swx - lvl(sw)) / at5[sw], (lvl(ho) - clh) / at5[ho], cls < lvl(sw)) };
                                out.push(Ev {
                                    base: 3,
                                    dec: last,
                                    entry,
                                    bar_first: i,
                                    day: d,
                                    side,
                                    sweeper: sw,
                                    reclaim,
                                    ref_sw: lvl(sw),
                                    ref_ho: lvl(ho),
                                    ref_start: a,
                                    ref_bar_first: a,
                                    sw_ext: swx,
                                    bar_h: bh,
                                    bar_l: bl,
                                    excess,
                                    dist,
                                    age: (p.ts[last] - p.ts[bnd - 1]).num_minutes() as f64 / 5.0,
                                    equal: false,
                                    level: li as u8,
                                    volspike: avg > 0.0 && cur >= 1.5 * avg,
                                });
                            }
                        }
                        break;
                    }
                    i = j;
                }
            }
        }
    }
    out.sort_by_key(|e| (e.entry, e.sweeper, e.side, e.level));
    out
}

// ───────────────────────────── features (layers) ─────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct Feat {
    pub above_ema4h: [bool; 2],
    pub above_sma20d: [bool; 2],
    pub above_open: [bool; 2],
    pub outside_va: bool,
    pub vix: f64,
    pub atr_expanding: [bool; 2],
    pub session: u8,
    pub weekday: u8,
    pub pos_prev: [f64; 2],
    pub fvg_bull: [bool; 2],
    pub fvg_bear: [bool; 2],
    pub fomc_nfp: bool,
    pub mtf: bool,
    pub ob_bull: [bool; 2],
    pub ob_bear: [bool; 2],
    pub macro_win: bool,
}

/// Value area (70%) of each instrument's RTH session `d` → (VAL, VAH); 1-tick bins, each minute's
/// volume spread evenly over its range.
pub fn value_areas(p: &Pair, ex: &Extras) -> Vec<[(f64, f64); 2]> {
    let mut out = vec![[(f64::NAN, f64::NAN); 2]; p.days.len()];
    for (d, day) in p.days.iter().enumerate() {
        let Some(s) = day.rth_start else { continue };
        let e = day.rth_end;
        if e <= s + 30 {
            continue;
        }
        for x in 0..2 {
            let lo = (s..e).map(|i| p.px[x][i].l).fold(f64::INFINITY, f64::min);
            let hi = (s..e).map(|i| p.px[x][i].h).fold(f64::NEG_INFINITY, f64::max);
            let nb = ((hi - lo) / TICK).round() as usize + 1;
            if nb < 2 || nb > 20000 {
                continue;
            }
            let mut hist = vec![0.0f64; nb];
            for i in s..e {
                let (l, h) = (((p.px[x][i].l - lo) / TICK).round() as usize, ((p.px[x][i].h - lo) / TICK).round() as usize);
                let (l, h) = (l.min(nb - 1), h.min(nb - 1));
                let w = ex.vol[x][i] as f64 / (h - l + 1) as f64;
                for bin in hist.iter_mut().take(h + 1).skip(l) {
                    *bin += w;
                }
            }
            let tot: f64 = hist.iter().sum();
            if tot <= 0.0 {
                continue;
            }
            let poc = (0..nb).max_by(|&a, &b| hist[a].partial_cmp(&hist[b]).unwrap()).unwrap();
            let (mut a, mut b, mut acc) = (poc, poc, hist[poc]);
            while acc < 0.7 * tot && (a > 0 || b + 1 < nb) {
                let up = if b + 1 < nb { hist[b + 1] } else { -1.0 };
                let dn = if a > 0 { hist[a - 1] } else { -1.0 };
                if up >= dn {
                    b += 1;
                    acc += hist[b];
                } else {
                    a -= 1;
                    acc += hist[a];
                }
            }
            out[d][x] = (lo + a as f64 * TICK, lo + b as f64 * TICK);
        }
    }
    out
}

struct Fvg {
    formed: usize,
    filled: usize,
    bottom: f64,
    top: f64,
}

/// Unfilled-at-the-time 1h FVGs per instrument: (bullish list, bearish list), sorted by formation.
fn fvgs(p: &Pair, b60: &[Bar], x: usize) -> (Vec<Fvg>, Vec<Fvg>) {
    let (mut bull, mut bear) = (vec![], vec![]);
    for k in 2..b60.len() {
        if b60[k].day != b60[k - 2].day {
            continue;
        }
        let horizon = |start: usize, hit: &dyn Fn(usize) -> bool| -> usize {
            let mut m = start;
            let stop = (start + 6 * 1440).min(p.ts.len());
            while m < stop {
                if hit(m) {
                    return m;
                }
                m += 1;
            }
            usize::MAX
        };
        if b60[k].l[x] > b60[k - 2].h[x] {
            let (bot, top) = (b60[k - 2].h[x], b60[k].l[x]);
            let filled = horizon(b60[k].last + 1, &|m| p.px[x][m].l <= bot);
            bull.push(Fvg { formed: b60[k].last, filled, bottom: bot, top });
        }
        if b60[k].h[x] < b60[k - 2].l[x] {
            let (bot, top) = (b60[k].h[x], b60[k - 2].l[x]);
            let filled = horizon(b60[k].last + 1, &|m| p.px[x][m].h >= top);
            bear.push(Fvg { formed: b60[k].last, filled, bottom: bot, top });
        }
    }
    (bull, bear)
}

/// 1h order blocks per instrument: (bullish, bearish). `filled` = first minute that touches the zone
/// after formation (the first retest); `bottom`/`top` = the zone.
fn order_blocks(p: &Pair, b60: &[Bar], x: usize) -> (Vec<Fvg>, Vec<Fvg>) {
    let (mut bull, mut bear) = (vec![], vec![]);
    for k in 20..b60.len().saturating_sub(1) {
        let (c, n) = (&b60[k], &b60[k + 1]);
        if c.day != n.day {
            continue;
        }
        let avg = (k - 20..k).map(|j| b60[j].h[x] - b60[j].l[x]).sum::<f64>() / 20.0;
        let open_k = p.px[x][c.first].o;
        let first_touch = |start: usize, hit: &dyn Fn(usize) -> bool| -> usize {
            let stop = (start + 6 * 1440).min(p.ts.len());
            (start..stop).find(|&m| hit(m)).unwrap_or(usize::MAX)
        };
        if c.c[x] < open_k && n.c[x] > c.h[x] && n.h[x] - n.l[x] >= avg {
            let (bot, top) = (c.l[x], c.h[x]);
            let filled = first_touch(n.last + 1, &|m| p.px[x][m].l <= top);
            bull.push(Fvg { formed: n.last, filled, bottom: bot, top });
        }
        if c.c[x] > open_k && n.c[x] < c.l[x] && n.h[x] - n.l[x] >= avg {
            let (bot, top) = (c.l[x], c.h[x]);
            let filled = first_touch(n.last + 1, &|m| p.px[x][m].h >= bot);
            bear.push(Fvg { formed: n.last, filled, bottom: bot, top });
        }
    }
    (bull, bear)
}

/// Round 4b — persistence: keep events whose holder still has not broken its level by the close of
/// the next event-TF candle (same session); decision and entry move to that candle.
pub fn persist(p: &Pair, evs: &[Ev], bars: &[Bar], bar_of: &[u32]) -> Vec<Ev> {
    let mut out = vec![];
    for e in evs {
        let k = bar_of[e.dec] as usize;
        let Some(nb) = bars.get(k + 1) else { continue };
        if nb.day as usize != e.day {
            continue;
        }
        let ho = 1 - e.sweeper;
        let held = if e.side < 0 { nb.l[ho] >= e.ref_ho } else { nb.h[ho] <= e.ref_ho };
        if !held {
            continue;
        }
        let Some(entry) = entry_ok(p, nb.last, nb.day) else { continue };
        let mut n = e.clone();
        n.dec = nb.last;
        n.entry = entry;
        for x in 0..2 {
            n.bar_h[x] = e.bar_h[x].max(nb.h[x]);
            n.bar_l[x] = e.bar_l[x].min(nb.l[x]);
        }
        out.push(n);
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn features(p: &Pair, ex: &Extras, evs: &[Ev], b240: &[Bar], b60: &[Bar], va: &[[(f64, f64); 2]], vix: &std::collections::BTreeMap<NaiveDate, f64>, cal: &crate::factory::Events, htf: &[(usize, i8)], htf_window_min: i64) -> Vec<Feat> {
    let _ = ex;
    // EMA20 of completed 4h closes
    let mut ema = vec![[f64::NAN; 2]; b240.len()];
    for x in 0..2 {
        let mut e = f64::NAN;
        for k in 0..b240.len() {
            e = if e.is_nan() { b240[k].c[x] } else { e + (b240[k].c[x] - e) * 2.0 / 21.0 };
            ema[k][x] = if k >= 19 { e } else { f64::NAN };
        }
    }
    let last240: Vec<usize> = b240.iter().map(|b| b.last).collect();
    let fv: Vec<(Vec<Fvg>, Vec<Fvg>)> = (0..2).map(|x| fvgs(p, b60, x)).collect();
    let obs: Vec<(Vec<Fvg>, Vec<Fvg>)> = (0..2).map(|x| order_blocks(p, b60, x)).collect();
    let mut out = Vec::with_capacity(evs.len());
    for e in evs {
        let d = e.day;
        let mut f = Feat::default();
        let k = last240.partition_point(|&l| l <= e.dec);
        for x in 0..2 {
            let px = p.px[x][e.dec].c;
            f.above_ema4h[x] = k > 0 && ema[k - 1][x].is_finite() && px > ema[k - 1][x];
            if d >= 20 {
                let sma = (d - 20..d).map(|j| p.days[j].close[x]).sum::<f64>() / 20.0;
                f.above_sma20d[x] = px > sma;
            }
            f.above_open[x] = px > p.px[x][p.days[d].start].o;
            if d >= 60 {
                let mut v: Vec<f64> = (d - 60..d).map(|j| p.days[j].atr[x]).filter(|a| a.is_finite()).collect();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                f.atr_expanding[x] = !v.is_empty() && p.days[d].atr[x] > v[v.len() / 2];
            }
            if d >= 1 {
                let (h, l) = (p.days[d - 1].high[x], p.days[d - 1].low[x]);
                f.pos_prev[x] = if h > l { (px - l) / (h - l) } else { 0.5 };
            }
            let from = p.days[d.saturating_sub(5)].start;
            let touch = |list: &Vec<Fvg>, bull: bool| -> bool {
                let i0 = list.partition_point(|g| g.formed < from);
                list[i0..].iter().take_while(|g| g.formed < e.bar_first).any(|g| g.filled >= e.bar_first && if bull { e.bar_l[x] <= g.top } else { e.bar_h[x] >= g.bottom })
            };
            f.fvg_bull[x] = touch(&fv[x].0, true);
            f.fvg_bear[x] = touch(&fv[x].1, false);
            // order blocks: first retest — not touched before the event bar, touched by it
            let first_touch = |list: &Vec<Fvg>, bull: bool| -> bool {
                let i0 = list.partition_point(|g| g.formed < from);
                list[i0..].iter().take_while(|g| g.formed < e.bar_first).any(|g| g.filled >= e.bar_first && g.filled <= e.dec && if bull { e.bar_l[x] <= g.top } else { e.bar_h[x] >= g.bottom })
            };
            f.ob_bull[x] = first_touch(&obs[x].0, true);
            f.ob_bear[x] = first_touch(&obs[x].1, false);
        }
        if d >= 1 {
            let (val, vah) = va[d - 1][e.sweeper];
            f.outside_va = if e.side < 0 { val.is_finite() && e.sw_ext < val } else { vah.is_finite() && e.sw_ext > vah };
        }
        f.vix = crate::prop::prior(vix, p.days[d].date).unwrap_or(f64::NAN);
        let sm = p.sm[e.entry];
        f.session = if sm < 480 { 0 } else if sm < 870 { 1 } else if sm < 1020 { 2 } else if sm < 1170 { 3 } else { 4 };
        f.weekday = p.days[d].date.weekday().num_days_from_monday().min(4) as u8;
        f.fomc_nfp = cal.fomc.get(d).copied().unwrap_or(false) || cal.nfp.get(d).copied().unwrap_or(false);
        // ICT macros (ET): 08:50–09:10, 09:50–10:10, 10:50–11:10, 13:10–13:40, 15:15–15:45
        f.macro_win = [(890u16, 910u16), (950, 970), (1010, 1030), (1150, 1180), (1275, 1305)].iter().any(|(a, b)| sm >= *a && sm < *b);
        // same-side SMT on the higher timeframe decided within the window before this decision
        let j = htf.partition_point(|h| h.0 <= e.dec);
        f.mtf = htf[..j].iter().rev().take_while(|h| (p.ts[e.dec] - p.ts[h.0]).num_minutes() <= htf_window_min).any(|h| h.1 == e.side);
        out.push(f);
    }
    out
}

// ───────────────────────────── outcomes ─────────────────────────────

/// (entry minute, exit minute, gross points, entry price)
pub type Out = Option<(u32, u32, f32, f32)>;

fn path_exit(p: &Pair, x: usize, ei: usize, cap: usize, s: f64, stop: f64, target: f64) -> Option<(usize, f64)> {
    let entry = p.px[x][ei].o;
    if (s > 0.0 && entry <= stop) || (s < 0.0 && entry >= stop) {
        return None;
    }
    for k in ei..=cap {
        let b = &p.px[x][k];
        let (hit_stop, hit_tgt) = if s > 0.0 { (b.l <= stop, b.h >= target) } else { (b.h >= stop, b.l <= target) };
        if hit_stop {
            return Some((k, stop));
        }
        if hit_tgt {
            return Some((k, target));
        }
    }
    Some((cap, p.px[x][cap].c))
}

/// `path_exit` with a break-even stop: once the trade has been `be_r` × R ahead, the stop sits at the
/// entry price from the next minute on.
fn path_exit_be(p: &Pair, x: usize, ei: usize, cap: usize, s: f64, stop: f64, target: f64, be_r: f64) -> Option<(usize, f64)> {
    let entry = p.px[x][ei].o;
    let trigger = entry + be_r * (entry - stop);
    let mut st = stop;
    if (s > 0.0 && entry <= stop) || (s < 0.0 && entry >= stop) {
        return None;
    }
    for k in ei..=cap {
        let b = &p.px[x][k];
        let (hit_stop, hit_tgt, ahead) = if s > 0.0 { (b.l <= st, b.h >= target, b.h >= trigger) } else { (b.h >= st, b.l <= target, b.l <= trigger) };
        if hit_stop {
            return Some((k, st));
        }
        if hit_tgt {
            return Some((k, target));
        }
        if ahead {
            st = entry;
        }
    }
    Some((cap, p.px[x][cap].c))
}

/// Addendum Y, BE-NQ: reversal trades after 15m swing SMTs, 2R target, on the same non-overlapping
/// entries: gross points (date, no break-even, break-even after +1R, after +0.5R).
pub fn break_even_test(p: &Pair, x: usize) -> Vec<(NaiveDate, [f64; 3])> {
    let b = smt::bars(p, 15);
    let a = smt::atr(&b);
    let flat = smt::flat_index(p);
    let no_volume = [vec![0.0; p.ts.len() + 1], vec![0.0; p.ts.len() + 1]];
    let evs = swing_events(p, &b, &a, &no_volume, 0);
    let mut out = vec![];
    let mut busy = 0;
    for e in &evs {
        let (Some(cap), atr) = (flat[e.day], p.days[e.day].atr[x]) else { continue };
        if e.entry <= busy || cap <= e.entry || !atr.is_finite() {
            continue;
        }
        let s = -(e.side as f64);
        let entry = p.px[x][e.entry].o;
        let mut stop = if s > 0.0 { e.bar_l[x] - TICK } else { e.bar_h[x] + TICK };
        if s * (entry - stop) < 0.03 * atr {
            stop = entry - s * 0.03 * atr;
        }
        let target = entry + 2.0 * (entry - stop);
        let g = |r: Option<(usize, f64)>| r.map(|(k, px)| (k, s * (px - entry)));
        let Some((k, base)) = g(path_exit(p, x, e.entry, cap, s, stop, target)) else { continue };
        let be = |r: f64| g(path_exit_be(p, x, e.entry, cap, s, stop, target, r)).unwrap().1;
        out.push((p.days[e.day].date, [base, be(1.0), be(0.5)]));
        busy = k;
    }
    out
}

/// Addendum Y part 3: one such trade a session (first entry 09:30–15:30 ET), sized to `risk_usd` in
/// MNQ. Per session: [(net $, worst open $)] without break-even, after +1R, after +0.5R.
pub fn break_even_daily(p: &Pair, risk_usd: f64) -> Vec<(NaiveDate, [(f64, f64); 3])> {
    let b = smt::bars(p, 15);
    let a = smt::atr(&b);
    let flat = smt::flat_index(p);
    let no_volume = [vec![0.0; p.ts.len() + 1], vec![0.0; p.ts.len() + 1]];
    let evs = swing_events(p, &b, &a, &no_volume, 0);
    let mut out: Vec<(NaiveDate, [(f64, f64); 3])> = p.days.iter().map(|d| (d.date, [(0.0, 0.0); 3])).collect();
    let mut done = vec![false; p.days.len()];
    let x = NQ;
    for e in &evs {
        let (sm, atr) = (p.sm[e.entry], p.days[e.day].atr[x]);
        let Some(cap) = flat[e.day] else { continue };
        if done[e.day] || !(930..1290).contains(&sm) || cap <= e.entry || !atr.is_finite() {
            continue;
        }
        let s = -(e.side as f64);
        let entry = p.px[x][e.entry].o;
        let mut stop = if s > 0.0 { e.bar_l[x] - TICK } else { e.bar_h[x] + TICK };
        if s * (entry - stop) < 0.03 * atr {
            stop = entry - s * 0.03 * atr;
        }
        let r = (entry - stop).abs();
        let target = entry + 2.0 * (entry - stop);
        let n = (risk_usd / (r * MULT[x])).round().clamp(1.0, 40.0);
        let price = |res: (usize, f64)| -> (f64, f64) {
            let (k, px) = res;
            // worst open loss, never beyond the stop that was working
            let worst = (e.entry..=k).map(|i| if s > 0.0 { p.px[x][i].l - entry } else { entry - p.px[x][i].h }).fold(0.0f64, f64::min).max(-r);
            (n * MULT[x] * (s * (px - entry) - COST[x]), n * MULT[x] * (worst - COST[x]))
        };
        let Some(base) = path_exit(p, x, e.entry, cap, s, stop, target) else { continue };
        let be = |q: f64| price(path_exit_be(p, x, e.entry, cap, s, stop, target, q).unwrap());
        out[e.day].1 = [price(base), be(1.0), be(0.5)];
        done[e.day] = true;
    }
    out
}

/// outcomes[((e * 2 + x) * 2 + dir) * 4 + exit]; dir 0 = REV, 1 = FOLLOW.
pub fn outcomes(p: &Pair, evs: &[Ev], flat: &[Option<usize>]) -> Vec<Out> {
    let mut out = vec![None; evs.len() * 16];
    for (i, e) in evs.iter().enumerate() {
        let Some(cap) = flat[e.day] else { continue };
        if cap <= e.entry {
            continue;
        }
        for x in 0..2 {
            let atr = p.days[e.day].atr[x];
            let minstop = if atr.is_finite() { 0.03 * atr } else { 0.0 };
            let (mut rhi, mut rlo) = (f64::NEG_INFINITY, f64::INFINITY);
            for m in e.ref_start..=e.dec {
                rhi = rhi.max(p.px[x][m].h);
                rlo = rlo.min(p.px[x][m].l);
            }
            let ei = e.entry;
            let entry = p.px[x][ei].o;
            for dir in 0..2 {
                let s = if dir == 0 { -(e.side as f64) } else { e.side as f64 };
                let slot = |exit: usize| ((i * 2 + x) * 2 + dir) * 4 + exit;
                // X1 time
                let t1 = (ei..=cap).take_while(|&k| (p.ts[k] - p.ts[ei]).num_minutes() <= X1_MIN[e.base]).last().unwrap_or(ei);
                if t1 > ei {
                    out[slot(0)] = Some((ei as u32, t1 as u32, (s * (p.px[x][t1].c - entry)) as f32, entry as f32));
                }
                out[slot(1)] = Some((ei as u32, cap as u32, (s * (p.px[x][cap].c - entry)) as f32, entry as f32));
                // structural stop: beyond the event-bar extreme on the losing side
                let mut stop = if s > 0.0 { e.bar_l[x] - TICK } else { e.bar_h[x] + TICK };
                if (entry - stop).abs() < minstop {
                    stop = entry - s * minstop;
                }
                let r = (entry - stop).abs();
                if r > 0.0 {
                    if let Some((k, px)) = path_exit(p, x, ei, cap, s, stop, entry + s * 2.0 * r) {
                        out[slot(2)] = Some((ei as u32, k as u32, (s * (px - entry)) as f32, entry as f32));
                    }
                    let tgt = if s > 0.0 { rhi } else { rlo - TICK };
                    if s * (tgt - entry) > 0.0 {
                        if let Some((k, px)) = path_exit(p, x, ei, cap, s, stop, tgt) {
                            out[slot(3)] = Some((ei as u32, k as u32, (s * (px - entry)) as f32, entry as f32));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Round 3 — ICT entry model (REV only): MSS with displacement on the LTF, then market (A) or FVG
/// limit (B) entry, stop beyond the sweep extreme, target 2R (0) or liquidity (1).
/// out[((e * 2 + x) * 2 + entry) * 2 + target].
pub fn mss_outcomes(p: &Pair, evs: &[Ev], flat: &[Option<usize>], ltf_bars: &[Bar], ltf_of: &[u32]) -> Vec<Out> {
    let mut out = vec![None; evs.len() * 8];
    for (i, e) in evs.iter().enumerate() {
        let Some(cap) = flat[e.day] else { continue };
        let s = -(e.side as f64); // REV
        let k0 = ltf_of[e.dec] as usize;
        if k0 < 25 || k0 + 2 >= ltf_bars.len() {
            continue;
        }
        for x in 0..2 {
            let atr = p.days[e.day].atr[x];
            let minstop = if atr.is_finite() { 0.03 * atr } else { 0.0 };
            // structure level: extreme of the 6 LTF bars ending at the event bar
            let structure = (k0 - 5..=k0).map(|k| if s > 0.0 { ltf_bars[k].h[x] } else { -ltf_bars[k].l[x] }).fold(f64::NEG_INFINITY, f64::max);
            let (mut rhi, mut rlo) = (f64::NEG_INFINITY, f64::INFINITY);
            for m in e.ref_start..=e.dec {
                rhi = rhi.max(p.px[x][m].h);
                rlo = rlo.min(p.px[x][m].l);
            }
            // sweep extreme of the traded instrument since the reference start (worse side)
            let sweep = if s > 0.0 { rlo } else { -rhi };
            let mut mss = None;
            for k in k0 + 1..=(k0 + 12).min(ltf_bars.len() - 1) {
                let bk = &ltf_bars[k];
                if bk.day as usize != e.day || bk.last > cap {
                    break;
                }
                let worse = if s > 0.0 { bk.l[x] } else { -bk.h[x] };
                if worse < sweep {
                    break; // the sweep extreme was exceeded before any MSS: setup invalid
                }
                let close = if s > 0.0 { bk.c[x] } else { -bk.c[x] };
                let rng = bk.h[x] - bk.l[x];
                let avg = (k - 20..k).map(|j| ltf_bars[j].h[x] - ltf_bars[j].l[x]).sum::<f64>() / 20.0;
                if close > structure && rng >= 1.5 * avg {
                    mss = Some(k);
                    break;
                }
            }
            let Some(km) = mss else { continue };
            let stop0 = if s > 0.0 { sweep - TICK } else { -sweep + TICK };
            let tgt_liq = if s > 0.0 { rhi } else { rlo - TICK };
            // entry A: market, next minute after the MSS bar
            let mut entries: [Option<(usize, f64)>; 2] = [None, None];
            let ea = ltf_bars[km].last + 1;
            if ea < cap && p.day_of[ea] as usize == e.day {
                entries[0] = Some((ea, p.px[x][ea].o));
            }
            // entry B: FVG around the MSS bar (candles km-1, km, km+1); limit at candle-1 extreme
            if km + 1 < ltf_bars.len() && ltf_bars[km + 1].last < cap {
                let (c1, c3) = (&ltf_bars[km - 1], &ltf_bars[km + 1]);
                let gap = if s > 0.0 { c3.l[x] > c1.h[x] } else { c3.h[x] < c1.l[x] };
                if gap {
                    let limit = if s > 0.0 { c1.h[x] } else { c1.l[x] };
                    let until = ltf_bars[(km + 13).min(ltf_bars.len() - 1)].last.min(cap);
                    for m in c3.last + 1..=until {
                        let b = &p.px[x][m];
                        let touched = if s > 0.0 { b.l <= limit } else { b.h >= limit };
                        if touched {
                            let fill = if s > 0.0 { b.o.min(limit) } else { b.o.max(limit) };
                            entries[1] = Some((m, fill));
                            break;
                        }
                    }
                }
            }
            for (en, ent) in entries.iter().enumerate() {
                let Some((ei, entry)) = *ent else { continue };
                let mut stop = stop0;
                if (entry - stop).abs() < minstop || s * (entry - stop) <= 0.0 {
                    stop = entry - s * minstop;
                }
                let r = (entry - stop).abs();
                if r <= 0.0 {
                    continue;
                }
                for (ti, tgt) in [entry + s * 2.0 * r, tgt_liq].into_iter().enumerate() {
                    if s * (tgt - entry) <= 0.0 {
                        continue;
                    }
                    // path from the fill minute (limit fills at `entry`, market at the open)
                    let mut res = None;
                    for k in ei..=cap {
                        let b = &p.px[x][k];
                        let (hs, ht) = if s > 0.0 { (b.l <= stop, b.h >= tgt) } else { (b.h >= stop, b.l <= tgt) };
                        if hs {
                            res = Some((k, stop));
                            break;
                        }
                        if ht && k > ei {
                            res = Some((k, tgt));
                            break;
                        }
                    }
                    let (k, px) = res.unwrap_or((cap, p.px[x][cap].c));
                    out[((i * 2 + x) * 2 + en) * 2 + ti] = Some((ei as u32, k as u32, (s * (px - entry)) as f32, entry as f32));
                }
            }
        }
    }
    out
}

// ───────────────────────────── layers & evaluation ─────────────────────────────

/// Rounds 1–3 use the first 20; round 4 adds 21 (order block) and 22 (ICT macro window).
pub const LAYERS: [(&str, &[&str]); 22] = [
    ("sweeper", &["ES sweeps", "NQ sweeps"]),
    ("side", &["lows (bullish SMT)", "highs (bearish SMT)"]),
    ("4h trend", &["aligned", "counter"]),
    ("daily trend", &["aligned", "counter"]),
    ("intraday trend", &["aligned", "counter"]),
    ("volume spike", &["yes", "no"]),
    ("value area", &["outside", "inside"]),
    ("VIX", &["low", "mid", "high"]),
    ("ATR regime", &["expanding", "contracting"]),
    ("session", &["Asia", "London", "NY AM", "lunch", "NY PM"]),
    ("weekday", &["Mon", "Tue", "Wed", "Thu", "Fri"]),
    ("premium/discount", &["aligned", "not"]),
    ("1h FVG", &["touched", "none"]),
    ("sweep excess", &["small", "large"]),
    ("holder distance", &["near", "far"]),
    ("level age", &["young", "old"]),
    ("equal lows/highs | level", &["equal", "single", "PD", "ON", "AS", "LO"]),
    ("reclaim", &["yes", "no"]),
    ("FOMC/NFP day", &["yes", "no"]),
    ("HTF SMT stack", &["yes", "no"]),
    ("1h order block", &["touched", "none"]),
    ("ICT macro window", &["in", "out"]),
];

pub struct Medians {
    pub excess: f64,
    pub dist: f64,
    pub age: f64,
}

pub fn medians(evs: &[Ev], p: &Pair, is1: NaiveDate) -> Medians {
    let med = |mut v: Vec<f64>| {
        v.retain(|x| x.is_finite());
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if v.is_empty() { f64::NAN } else { v[v.len() / 2] }
    };
    let is: Vec<&Ev> = evs.iter().filter(|e| p.days[e.day].date <= is1).collect();
    Medians { excess: med(is.iter().map(|e| e.excess).collect()), dist: med(is.iter().map(|e| e.dist).collect()), age: med(is.iter().map(|e| e.age).collect()) }
}

/// Value index of layer `l` for event `e`, traded instrument `x`, trade side `s` (+1 long).
pub fn layer_value(l: usize, e: &Ev, f: &Feat, x: usize, s: f64, m: &Medians, vix_t: (f64, f64)) -> u8 {
    let al = |up: bool| if (s > 0.0) == up { 0 } else { 1 };
    match l {
        0 => if e.sweeper == ES { 0 } else { 1 },
        1 => if e.side < 0 { 0 } else { 1 },
        2 => al(f.above_ema4h[x]),
        3 => al(f.above_sma20d[x]),
        4 => al(f.above_open[x]),
        5 => if e.volspike { 0 } else { 1 },
        6 => if f.outside_va { 0 } else { 1 },
        7 => if !f.vix.is_finite() { 1 } else if f.vix < vix_t.0 { 0 } else if f.vix < vix_t.1 { 1 } else { 2 },
        8 => if f.atr_expanding[x] { 0 } else { 1 },
        9 => f.session,
        10 => f.weekday,
        11 => if (s > 0.0 && f.pos_prev[x] < 0.5) || (s < 0.0 && f.pos_prev[x] > 0.5) { 0 } else { 1 },
        12 => if (s > 0.0 && f.fvg_bull[x]) || (s < 0.0 && f.fvg_bear[x]) { 0 } else { 1 },
        13 => if e.excess <= m.excess { 0 } else { 1 },
        14 => if e.dist <= m.dist { 0 } else { 1 },
        15 => if e.age <= m.age { 0 } else { 1 },
        16 => if e.base == 3 { 2 + e.level } else if e.equal { 0 } else { 1 },
        17 => if e.reclaim { 0 } else { 1 },
        18 => if f.fomc_nfp { 0 } else { 1 },
        19 => if f.mtf { 0 } else { 1 },
        20 => if (s > 0.0 && f.ob_bull[x]) || (s < 0.0 && f.ob_bear[x]) { 0 } else { 1 },
        21 => if f.macro_win { 0 } else { 1 },
        _ => 0,
    }
}

#[derive(Clone, Debug)]
pub struct Trade {
    pub ev: usize,
    pub date: NaiveDate,
    pub entry: usize,
    pub exit: usize,
    pub gross: f64,
    pub entry_px: f64,
}

/// Non-overlapping trades of a context for the events passing `keep`.
pub fn trades(p: &Pair, evs: &[Ev], outs: &[Out], slot: &dyn Fn(usize) -> usize, keep: &dyn Fn(usize) -> bool) -> Vec<Trade> {
    let mut busy = 0usize;
    let mut v = vec![];
    for (i, e) in evs.iter().enumerate() {
        if !keep(i) {
            continue;
        }
        if let Some((ei, xi, g, px)) = outs[slot(i)] {
            let (ei, xi) = (ei as usize, xi as usize);
            if ei <= busy {
                continue;
            }
            busy = xi;
            v.push(Trade { ev: i, date: p.days[e.day].date, entry: ei, exit: xi, gross: g as f64, entry_px: px as f64 });
        }
    }
    v
}

#[derive(Clone, Copy, Debug, Default)]
pub struct St {
    pub n: usize,
    pub gross: f64,
    pub net: f64,
    pub usd: f64,
    pub t: f64,
    pub win: f64,
}

pub fn st(tr: &[Trade], x: usize, from: NaiveDate, to: NaiveDate) -> St {
    let net: Vec<f64> = tr.iter().filter(|t| t.date >= from && t.date <= to).map(|t| t.gross - COST[x]).collect();
    let n = net.len();
    if n < 2 {
        return St { n, ..Default::default() };
    }
    let m = net.iter().sum::<f64>() / n as f64;
    let sd = (net.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
    St { n, gross: m + COST[x], net: m, usd: m * MULT[x], t: if sd > 0.0 { m / sd * (n as f64).sqrt() } else { 0.0 }, win: net.iter().filter(|v| **v > 0.0).count() as f64 / n as f64 }
}

pub fn st_json(s: &St) -> Value {
    json!({"n": s.n, "gross_pts": s.gross, "net_pts": s.net, "net_usd": s.usd, "t": s.t, "win": s.win})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pair::Ohlc;

    #[test]
    fn path_exit_stop_first_when_both_hit() {
        // a minimal pair: 3 minutes, NQ only matters
        let ts: Vec<chrono::DateTime<chrono::Utc>> = (0..3).map(|i| chrono::DateTime::from_timestamp(1_700_000_000 + 60 * i, 0).unwrap()).collect();
        let bar = |o: f64, h: f64, l: f64, c: f64| Ohlc { o, h, l, c };
        let px0 = vec![bar(100.0, 101.0, 99.5, 100.5), bar(100.5, 103.0, 98.0, 101.0), bar(101.0, 102.0, 100.0, 101.0)];
        let p = Pair { ts, px: [px0.clone(), px0], sm: vec![600, 601, 602], day_of: vec![0, 0, 0], days: vec![], cost: crate::sim::CostModel::Contract };
        // long from 100, stop 99, target 102: minute 1 hits both → stop
        let r = path_exit(&p, 0, 0, 2, 1.0, 99.0, 102.0).unwrap();
        assert_eq!(r, (1, 99.0));
        // target only
        let r = path_exit(&p, 0, 0, 2, 1.0, 97.0, 102.0).unwrap();
        assert_eq!(r, (1, 102.0));
        // nothing → close at cap
        let r = path_exit(&p, 0, 0, 2, 1.0, 90.0, 110.0).unwrap();
        assert_eq!(r, (2, 101.0));
        // break-even: +1R (trigger 101) is reached in minute 0, so minute 1's dip exits at entry
        assert_eq!(path_exit_be(&p, 0, 0, 2, 1.0, 99.0, 105.0, 1.0).unwrap(), (1, 100.0));
        // +3R is never reached: the original stop is hit
        assert_eq!(path_exit_be(&p, 0, 0, 2, 1.0, 99.0, 105.0, 5.0).unwrap(), (1, 99.0));
    }
}
