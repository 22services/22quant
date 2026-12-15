//! Addendum T: SMT divergence at swing points on 5-minute → daily bars, and "does the late index
//! follow?" (research/PREREGISTRATION.md).
//!
//! An SMT divergence at lows: one index (the *sweeper*) trades below its reference low by at least a
//! tick while the other (the *holder*) stays at or above its own. Highs are mirrored.

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Value};

use crate::pair::Pair;

/// Last minute a position may be held (LucidFlex: flat by 16:45 ET) — session minute of 16:44.
pub const FLAT_SM: u16 = 1364;
const TICK: f64 = 0.25;
/// Round-trip cost in points: MNQ (index 0) 1.0, MES (index 1) 0.7.
pub const COST_PTS: [f64; 2] = [1.0, 0.7];

#[derive(Clone, Copy, Debug)]
pub struct Bar {
    pub day: u32,
    pub first: usize,
    pub last: usize,
    pub h: [f64; 2],
    pub l: [f64; 2],
    pub c: [f64; 2],
}

/// Clock-aligned bars of `tf` minutes inside each Globex session (`tf == 0` → one bar per session).
pub fn bars(p: &Pair, tf: u16) -> Vec<Bar> {
    let n = p.ts.len();
    let key = |i: usize| (p.day_of[i], if tf == 0 { 0 } else { p.sm[i] / tf });
    let mut out = vec![];
    let mut i = 0;
    while i < n {
        let k = key(i);
        let mut b = Bar { day: p.day_of[i], first: i, last: i, h: [p.px[0][i].h, p.px[1][i].h], l: [p.px[0][i].l, p.px[1][i].l], c: [0.0; 2] };
        let mut j = i + 1;
        while j < n && key(j) == k {
            for x in 0..2 {
                b.h[x] = b.h[x].max(p.px[x][j].h);
                b.l[x] = b.l[x].min(p.px[x][j].l);
            }
            j += 1;
        }
        b.last = j - 1;
        for x in 0..2 {
            b.c[x] = p.px[x][b.last].c;
        }
        out.push(b);
        i = j;
    }
    out
}

/// Mean bar range of the previous 14 bars, per instrument.
pub fn atr(b: &[Bar]) -> Vec<[f64; 2]> {
    let mut out = vec![[f64::NAN; 2]; b.len()];
    for t in 14..b.len() {
        for x in 0..2 {
            out[t][x] = b[t - 14..t].iter().map(|z| z.h[x] - z.l[x]).sum::<f64>() / 14.0;
        }
    }
    out
}

/// Last minute index ≤ 16:44 ET of every session.
pub fn flat_index(p: &Pair) -> Vec<Option<usize>> {
    let mut out = vec![None; p.days.len()];
    for i in 0..p.ts.len() {
        if p.sm[i] <= FLAT_SM {
            out[p.day_of[i] as usize] = Some(i);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ref {
    N(usize),
    Swing,
}

impl Ref {
    pub fn name(&self) -> String {
        match self {
            Ref::N(k) => format!("N{k}"),
            Ref::Swing => "SW".into(),
        }
    }
}

/// What happened at bar t on one side (lows: side −1, highs: +1) for a given sweeper.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub t: usize,
    pub side: i8,
    pub sweeper: usize,
    pub holder: usize,
    /// sweeper closed back inside its reference
    pub reclaim: bool,
    pub ref_sw: f64,
    pub ref_ho: f64,
    /// bar index of the swing (SW) or of the window start (N)
    pub ref_bar: usize,
    /// holder's distance to its reference at the close of t, in ATR units (≥ 0 when it held)
    pub dist_atr: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Divergence,
    BothSwept,
    /// neither broke its reference (control bar)
    Neither,
}

/// Classify every bar for one reference kind, sweeper and side.
pub fn scan(b: &[Bar], a: &[[f64; 2]], r: Ref, sweeper: usize, side: i8) -> Vec<(Kind, Event)> {
    let holder = 1 - sweeper;
    // signed "beyond": for lows a break is lower, for highs higher; work with `ext` = low or −high
    let ext = |t: usize, x: usize| if side < 0 { b[t].l[x] } else { -b[t].h[x] };
    let cl = |t: usize, x: usize| if side < 0 { b[t].c[x] } else { -b[t].c[x] };
    let mut out = vec![];
    for t in 14..b.len() {
        if !a[t][holder].is_finite() || a[t][holder] <= 0.0 {
            continue;
        }
        let found: Option<(f64, f64, usize)> = match r {
            Ref::N(k) => {
                if t < k {
                    None
                } else {
                    let rs = (t - k..t).map(|s| ext(s, sweeper)).fold(f64::INFINITY, f64::min);
                    let rh = (t - k..t).map(|s| ext(s, holder)).fold(f64::INFINITY, f64::min);
                    Some((rs, rh, t - k))
                }
            }
            Ref::Swing => {
                // The most recent confirmed swing of the sweeper (lower than 2 bars on each side,
                // s + 2 ≤ t − 1) that nothing has traded through between s + 1 and t − 1.
                let lo = t.saturating_sub(64).max(2);
                // m_sw = min ext of the sweeper over s+1 ..= t-1 (starts with t-2, t-1 for s = t-3)
                let mut m_sw = ext(t - 1, sweeper).min(ext(t - 2, sweeper));
                let mut res = None;
                let mut s = t - 3;
                while s >= lo {
                    let v = ext(s, sweeper);
                    let is_swing = v < ext(s - 1, sweeper) && v < ext(s - 2, sweeper) && v <= ext(s + 1, sweeper) && v <= ext(s + 2, sweeper);
                    if is_swing && m_sw >= v {
                        // holder's reference: its own extreme over the swing bar ± 1, which must
                        // also be intact until t − 1 (otherwise the holder already broke first)
                        let rh = ext(s - 1, holder).min(ext(s, holder)).min(ext(s + 1, holder));
                        if (s + 2..t).all(|u| ext(u, holder) >= rh) {
                            res = Some((v, rh, s));
                        }
                        break;
                    }
                    m_sw = m_sw.min(v);
                    s -= 1;
                }
                res
            }
        };
        let Some((rs, rh, rb)) = found else { continue };
        let sw_broke = ext(t, sweeper) <= rs - TICK;
        let ho_held = ext(t, holder) >= rh;
        let ho_broke = ext(t, holder) <= rh - TICK;
        let kind = if sw_broke && ho_held {
            Kind::Divergence
        } else if sw_broke && ho_broke {
            Kind::BothSwept
        } else if ext(t, sweeper) >= rs && ho_held {
            Kind::Neither
        } else {
            continue;
        };
        let dist = (cl(t, holder) - rh) / a[t][holder];
        let reclaim = cl(t, sweeper) > rs;
        let sgn = |v: f64| if side < 0 { v } else { -v };
        out.push((kind, Event { t, side, sweeper, holder, reclaim, ref_sw: sgn(rs), ref_ho: sgn(rh), ref_bar: rb, dist_atr: dist }));
    }
    out
}

/// Did the holder break its own reference within `h` bars (same session for intraday)?
pub fn follows(b: &[Bar], e: &Event, h: usize, daily: bool) -> bool {
    for u in e.t + 1..=(e.t + h).min(b.len() - 1) {
        if !daily && b[u].day != b[e.t].day {
            break;
        }
        let broke = if e.side < 0 { b[u].l[e.holder] <= e.ref_ho - TICK } else { b[u].h[e.holder] >= e.ref_ho + TICK };
        if broke {
            return true;
        }
    }
    false
}

/// A trade on instrument `x` after event `e`, held `h` bars (REV sign: long after lows, short after
/// highs). Returns (entry minute, exit minute, gross points).
pub fn trade(p: &Pair, b: &[Bar], flat: &[Option<usize>], e: &Event, x: usize, h: usize, daily: bool) -> Option<(usize, usize, f64)> {
    let t = e.t;
    let (ei, xi) = if daily {
        let nb = b.get(t + 1)?;
        let xi = flat[nb.day as usize]?;
        (nb.first, xi)
    } else {
        let ei = b[t].last + 1;
        if ei >= p.ts.len() || p.day_of[ei] != b[t].day || p.sm[ei] >= FLAT_SM || (p.ts[ei] - p.ts[b[t].last]).num_minutes() > 5 {
            return None;
        }
        let fl = flat[b[t].day as usize]?;
        let u = t + h;
        let xi = if u < b.len() && b[u].day == b[t].day { b[u].last.min(fl) } else { fl };
        (ei, xi)
    };
    if xi <= ei {
        return None;
    }
    let g = p.px[x][xi].c - p.px[x][ei].o;
    Some((ei, xi, if e.side < 0 { g } else { -g }))
}

#[derive(Clone, Debug)]
pub struct Tr {
    pub date: NaiveDate,
    pub ts: DateTime<Utc>,
    pub gross: f64,
    pub gross_atr: f64,
    /// round-trip cost in points and $ per point of the micro contract traded
    pub cost: f64,
    pub mult: f64,
}

/// $ per point of the micro contracts: MNQ 2, MES 5.
pub const MULT: [f64; 2] = [2.0, 5.0];

/// Non-overlapping trades of one variant (events must be in time order).
#[allow(clippy::too_many_arguments)]
pub fn variant_trades(p: &Pair, b: &[Bar], a: &[[f64; 2]], flat: &[Option<usize>], evs: &[Event], traded_holder: bool, h: usize, reclaim_only: bool, daily: bool) -> Vec<Tr> {
    let mut out = vec![];
    let mut busy_until = 0usize;
    for e in evs {
        if reclaim_only && !e.reclaim {
            continue;
        }
        let x = if traded_holder { e.holder } else { e.sweeper };
        if let Some((ei, xi, g)) = trade(p, b, flat, e, x, h, daily) {
            if ei <= busy_until {
                continue;
            }
            busy_until = xi;
            out.push(Tr { date: p.days[b[e.t].day as usize].date, ts: p.ts[ei], gross: g, gross_atr: g / a[e.t][x], cost: COST_PTS[x], mult: MULT[x] });
        }
    }
    out
}

/// Stats of trades in [from, to] for direction `dir` (+1 REV, −1 FOLLOW) and a round-trip cost.
pub fn stats(tr: &[Tr], from: NaiveDate, to: NaiveDate, dir: f64, cost: f64) -> Value {
    let v: Vec<&Tr> = tr.iter().filter(|t| t.date >= from && t.date <= to).collect();
    let n = v.len() as f64;
    if n < 10.0 {
        return json!({"n": v.len()});
    }
    let g: Vec<f64> = v.iter().map(|t| dir * t.gross).collect();
    let net: Vec<f64> = g.iter().map(|x| x - cost).collect();
    let mg = g.iter().sum::<f64>() / n;
    let mn = net.iter().sum::<f64>() / n;
    let sd = (net.iter().map(|x| (x - mn).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let ga = v.iter().map(|t| dir * t.gross_atr).filter(|x| x.is_finite()).collect::<Vec<_>>();
    let mga = ga.iter().sum::<f64>() / ga.len().max(1) as f64;
    let sda = (ga.iter().map(|x| (x - mga).powi(2)).sum::<f64>() / (ga.len().max(2) - 1) as f64).sqrt();
    json!({"n": v.len(), "gross_pts": mg, "net_pts": mn, "t": mn / sd * n.sqrt(), "win": net.iter().filter(|x| **x > 0.0).count() as f64 / n,
           "gross_atr": mga, "t_gross_atr": mga / sda * (ga.len() as f64).sqrt()})
}

/// Stats in $ per micro contract, each trade with its own cost (for books mixing MNQ and MES).
pub fn stats_usd(tr: &[Tr], from: NaiveDate, to: NaiveDate, dir: f64) -> Value {
    let v: Vec<&Tr> = tr.iter().filter(|t| t.date >= from && t.date <= to).collect();
    let n = v.len() as f64;
    if n < 10.0 {
        return json!({"n": v.len()});
    }
    let g: Vec<f64> = v.iter().map(|t| dir * t.gross * t.mult).collect();
    let net: Vec<f64> = v.iter().map(|t| t.mult * (dir * t.gross - t.cost)).collect();
    let (mg, mn) = (g.iter().sum::<f64>() / n, net.iter().sum::<f64>() / n);
    let sd = (net.iter().map(|x| (x - mn).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let ga: Vec<f64> = v.iter().map(|t| dir * t.gross_atr).filter(|x| x.is_finite()).collect();
    let mga = ga.iter().sum::<f64>() / ga.len().max(1) as f64;
    let sda = (ga.iter().map(|x| (x - mga).powi(2)).sum::<f64>() / (ga.len().max(2) - 1) as f64).sqrt();
    json!({"n": v.len(), "gross_usd": mg, "net_usd": mn, "t": mn / sd * n.sqrt(), "win": net.iter().filter(|x| **x > 0.0).count() as f64 / n,
           "gross_datr": mga, "t_gross": mga / sda * (ga.len() as f64).sqrt()})
}

// ───────────────────── Addendum U: SMT at session liquidity in the NY AM killzone ─────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    Pd,
    On,
    As,
    Lo,
}

impl Level {
    pub fn name(&self) -> &'static str {
        match self {
            Level::Pd => "PD prev-day RTH",
            Level::On => "ON overnight",
            Level::As => "AS Asia",
            Level::Lo => "LO London",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SessEvent {
    pub date: NaiveDate,
    pub day: usize,
    pub entry: usize,
    pub side: i8,
    pub sweeper: usize,
    pub reclaim: bool,
}

/// NY AM killzone 08:30 → 11:00 ET in session minutes.
pub const KZ: (u16, u16) = (870, 1020);

pub fn session_events(p: &Pair, lv: Level) -> Vec<SessEvent> {
    let mut out = vec![];
    for d in 1..p.days.len() {
        let day = &p.days[d];
        let at = |x: u16| (day.start..day.end).find(|&i| p.sm[i] >= x);
        let (Some(w0), Some(w1)) = (at(KZ.0), at(KZ.1)) else { continue };
        let (a, b) = match lv {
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
        if b <= a || b > w0 {
            continue;
        }
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut lo = [f64::INFINITY; 2];
        for i in a..b {
            for x in 0..2 {
                hi[x] = hi[x].max(p.px[x][i].h);
                lo[x] = lo[x].min(p.px[x][i].l);
            }
        }
        for side in [-1i8, 1] {
            let lvl = |x: usize| if side < 0 { lo[x] } else { hi[x] };
            let took = |x: usize, i: usize| if side < 0 { p.px[x][i].l <= lvl(x) - TICK } else { p.px[x][i].h >= lvl(x) + TICK };
            if (b..w0).any(|i| took(0, i) || took(1, i)) {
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
                        let cl = p.px[sw][last].c;
                        let reclaim = if side < 0 { cl > lvl(sw) } else { cl < lvl(sw) };
                        let entry = last + 1;
                        if entry < day.end && p.sm[entry] < FLAT_SM && (p.ts[entry] - p.ts[last]).num_minutes() <= 5 {
                            out.push(SessEvent { date: day.date, day: d, entry, side, sweeper: sw, reclaim });
                        }
                    }
                    break;
                }
                i = j;
            }
        }
    }
    out.sort_by_key(|e| e.entry);
    out
}

/// Non-overlapping trades: exit after `exit_min` minutes (0 = at 15:59), REV sign.
pub fn session_trades(p: &Pair, evs: &[SessEvent], keep: &dyn Fn(&SessEvent) -> bool, traded_holder: bool, exit_min: i64, reclaim_only: bool) -> Vec<Tr> {
    let mut out = vec![];
    let mut busy = 0usize;
    for e in evs {
        if !keep(e) || (reclaim_only && !e.reclaim) || e.entry <= busy {
            continue;
        }
        let x = if traded_holder { 1 - e.sweeper } else { e.sweeper };
        let day = &p.days[e.day];
        let lim = if exit_min == 0 { 1319 } else { FLAT_SM };
        let mut xi = None;
        for k in e.entry..day.end {
            if p.sm[k] > lim || (exit_min > 0 && (p.ts[k] - p.ts[e.entry]).num_minutes() > exit_min) {
                break;
            }
            xi = Some(k);
        }
        let Some(xi) = xi.filter(|k| *k > e.entry) else { continue };
        busy = xi;
        let g = p.px[x][xi].c - p.px[x][e.entry].o;
        let g = if e.side < 0 { g } else { -g };
        out.push(Tr { date: e.date, ts: p.ts[e.entry], gross: g, gross_atr: g / day.atr[x], cost: COST_PTS[x], mult: MULT[x] });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(day: u32, l: [f64; 2], h: [f64; 2]) -> Bar {
        Bar { day, first: 0, last: 0, h, l, c: [(l[0] + h[0]) / 2.0, (l[1] + h[1]) / 2.0] }
    }

    #[test]
    fn swing_divergence_detected() {
        // 20 flat bars, a swing low at bar 16 on both, then bar 19 breaks it on ES (1) only
        let mut b: Vec<Bar> = (0..20).map(|_| bar(0, [100.0, 50.0], [102.0, 52.0])).collect();
        b[16].l = [99.0, 49.0];
        b[19].l = [99.5, 48.0]; // NQ (0) holds above 99, ES (1) below 49
        let a = atr(&b);
        let ev = scan(&b, &a, Ref::Swing, 1, -1);
        let div: Vec<_> = ev.iter().filter(|e| e.0 == Kind::Divergence).collect();
        assert_eq!(div.len(), 1);
        assert_eq!(div[0].1.t, 19);
        assert_eq!(div[0].1.ref_sw, 49.0);
        assert_eq!(div[0].1.ref_ho, 99.0);
    }

    #[test]
    fn both_swept_is_not_divergence() {
        let mut b: Vec<Bar> = (0..20).map(|_| bar(0, [100.0, 50.0], [102.0, 52.0])).collect();
        b[16].l = [99.0, 49.0];
        b[19].l = [98.0, 48.0];
        let a = atr(&b);
        let ev = scan(&b, &a, Ref::Swing, 1, -1);
        assert!(ev.iter().any(|e| e.0 == Kind::BothSwept && e.1.t == 19));
        assert!(!ev.iter().any(|e| e.0 == Kind::Divergence));
    }

    #[test]
    fn range_reference_highs() {
        let mut b: Vec<Bar> = (0..20).map(|_| bar(0, [100.0, 50.0], [102.0, 52.0])).collect();
        b[19].h = [103.0, 52.0]; // NQ (0) makes a higher high, ES holds
        let a = atr(&b);
        let ev = scan(&b, &a, Ref::N(4), 0, 1);
        let e = ev.iter().find(|e| e.1.t == 19).unwrap();
        assert_eq!(e.0, Kind::Divergence);
        assert_eq!(e.1.ref_sw, 102.0);
    }
}
