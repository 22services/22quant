//! "Time cycles" study (PREREGISTRATION.md, Addendum C).
//!
//! A session (18:00 → 17:00 New York) is cut into fixed cycles. Within each session, cycle k is
//! compared with cycle k−1:
//! * **C1 reach:** does cycle k trade through k−1's high or low? Measured against a *day-swap
//!   null*: cycle k's path from another day at the same time of day, scaled by the daily-ATR
//!   ratio and started at this cycle's open.
//! * **C2/C3 hold vs raid:** after the first take of k−1's high (or low), is price beyond the
//!   level W minutes later (hold → continuation) or back inside (raid → reversal)? Measured as
//!   the forward move in daily-ATR units, against the same rule applied to placebo levels.
//! * **Trades:** the raid reversal and the hold continuation, with stops, targets and costs.

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde::Serialize;

use crate::pair::{Pair, NAMES};
use crate::sim::{simulate, stats, Stats, Trade};

const TICK: f64 = 0.25;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct CycleSpec {
    pub name: &'static str,
    /// cycle length in minutes (session minutes, 0 = 18:00 ET)
    pub len: u16,
    /// confirmation window in minutes
    pub w: u16,
}

pub const SPECS: [CycleSpec; 3] = [CycleSpec { name: "6h sessions", len: 360, w: 60 }, CycleSpec { name: "90-min quarters", len: 90, w: 15 }, CycleSpec { name: "60-min", len: 60, w: 10 }];

/// Session end (17:00 ET) in session minutes.
pub(crate) const SM_END: u16 = 1380;

/// `[start, end)` bar indices of each cycle in day `d`, with its index; empty cycles skipped.
pub(crate) fn cycles(p: &Pair, d: usize, len: u16) -> Vec<(usize, usize, usize)> {
    let day = &p.days[d];
    let mut out = vec![];
    let mut k = 0usize;
    let mut s = day.start;
    while s < day.end {
        let lo = (k as u16) * len;
        if lo >= SM_END {
            break;
        }
        let hi = (lo + len).min(SM_END);
        let a = s + p.sm[s..day.end].partition_point(|&m| m < lo);
        let b = a + p.sm[a..day.end].partition_point(|&m| m < hi);
        // a cycle with less than a third of its minutes traded (holidays, halts) is dropped,
        // which also drops the transitions into and out of it
        if b > a && (b - a) as u16 >= (hi - lo) / 3 {
            out.push((k, a, b));
        }
        s = b;
        k += 1;
        if b == day.end {
            break;
        }
    }
    out
}

pub(crate) fn hl(p: &Pair, x: usize, a: usize, b: usize) -> (f64, f64) {
    p.px[x][a..b].iter().fold((f64::MIN, f64::MAX), |(h, l), r| (h.max(r.h), l.min(r.l)))
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Reach {
    pub transitions: usize,
    pub any: f64,
    pub high: f64,
    pub low: f64,
    pub both: f64,
    /// registered null: the same cycle slot on random other days, scaled by the daily-ATR ratio
    pub null_any: f64,
    pub null_both: f64,
    /// stricter null (deviation D-8): scaled by the ratio of the *previous cycles'* ranges, so the
    /// null inherits today's intraday volatility clustering
    pub null_range_any: f64,
    pub null_range_both: f64,
}

/// C1: share of consecutive cycles where k takes k−1's high or low, against the day-swap nulls
/// (5 random donor days per transition).
pub fn reach(p: &Pair, x: usize, days: &[usize], spec: CycleSpec, seed: u64) -> Reach {
    let mut rng = StdRng::seed_from_u64(seed);
    let cyc: Vec<Vec<(usize, usize, usize)>> = days.iter().map(|&d| cycles(p, d, spec.len)).collect();
    let (mut n, mut any, mut hi, mut lo, mut both) = (0usize, 0, 0, 0, 0);
    // [atr-scaled, range-scaled] × (draws, any, both)
    let mut nul = [(0usize, 0usize, 0usize); 2];
    for (di, &d) in days.iter().enumerate() {
        let atr = p.days[d].atr[x];
        for w in cyc[di].windows(2) {
            let ((k0, a0, b0), (k1, a1, b1)) = (w[0], w[1]);
            if k1 != k0 + 1 {
                continue;
            }
            let (ph, pl) = hl(p, x, a0, b0);
            let (h, l) = hl(p, x, a1, b1);
            let (th, tl) = (h >= ph + TICK, l <= pl - TICK);
            n += 1;
            any += (th || tl) as usize;
            hi += th as usize;
            lo += tl as usize;
            both += (th && tl) as usize;
            let open = p.px[x][a1].o;
            let mut draws = 0;
            for _ in 0..50 {
                if draws == 5 {
                    break;
                }
                let dj = rng.gen_range(0..days.len());
                if dj == di {
                    continue;
                }
                let Some(pos) = cyc[dj].iter().position(|c| c.0 == k1) else { continue };
                if pos == 0 || cyc[dj][pos - 1].0 != k0 {
                    continue; // the donor needs the same transition, for the range-scaled null
                }
                let (_, sa, sb) = cyc[dj][pos];
                let (_, qa, qb) = cyc[dj][pos - 1];
                let (qh, ql) = hl(p, x, qa, qb);
                let scales = [atr / p.days[days[dj]].atr[x], (ph - pl) / (qh - ql)];
                if !scales.iter().all(|s| s.is_finite() && *s > 0.0) {
                    continue;
                }
                draws += 1;
                let o = p.px[x][sa].o;
                let (sh, sl) = hl(p, x, sa, sb);
                for (k, s) in scales.into_iter().enumerate() {
                    let (nh, nl) = (open + (sh - o) * s, open + (sl - o) * s);
                    let (a, b) = (nh >= ph + TICK, nl <= pl - TICK);
                    nul[k].0 += 1;
                    nul[k].1 += (a || b) as usize;
                    nul[k].2 += (a && b) as usize;
                }
            }
        }
    }
    let f = |v: usize, n: usize| if n > 0 { v as f64 / n as f64 } else { 0.0 };
    Reach {
        transitions: n,
        any: f(any, n),
        high: f(hi, n),
        low: f(lo, n),
        both: f(both, n),
        null_any: f(nul[0].1, nul[0].0),
        null_both: f(nul[0].2, nul[0].0),
        null_range_any: f(nul[1].1, nul[1].0),
        null_range_both: f(nul[1].2, nul[1].0),
    }
}

#[derive(Clone, Debug)]
pub struct TakeEvent {
    pub day: usize,
    pub cycle: usize,
    /// +1 = the previous high was taken, −1 = the previous low
    pub dir: f64,
    pub take_idx: usize,
    pub eval_idx: usize,
    /// last bar of the cycle
    pub end_idx: usize,
    pub level: f64,
    pub other_level: f64,
    pub prev_range: f64,
    pub held: bool,
    /// `[start, end)` bars of the previous cycle and first bar of this one
    pub prev: (usize, usize),
    pub start: usize,
}

/// First take of the previous cycle's high or low in each cycle, classified hold / raid.
/// `shift` moves both levels outward (+) or inward (−) by that fraction of the previous range
/// (0 = the real levels; ≠ 0 = placebo levels).
pub fn takes(p: &Pair, x: usize, days: &[usize], spec: CycleSpec, shift: &mut dyn FnMut() -> f64) -> Vec<TakeEvent> {
    let mut out = vec![];
    for &d in days {
        let cyc = cycles(p, d, spec.len);
        for w in cyc.windows(2) {
            let ((k0, a0, b0), (k1, a1, b1)) = (w[0], w[1]);
            if k1 != k0 + 1 {
                continue;
            }
            let (ph0, pl0) = hl(p, x, a0, b0);
            let range = ph0 - pl0;
            if range <= 0.0 {
                continue;
            }
            let sh = shift() * range;
            let (ph, pl) = (ph0 + sh, pl0 - sh);
            // the placebo must still sit beyond the cycle's open, like a real prior extreme
            let open = p.px[x][a1].o;
            if !(ph > open && pl < open) {
                continue;
            }
            let mut ev = None;
            for i in a1..b1 {
                let (th, tl) = (p.px[x][i].h >= ph + TICK, p.px[x][i].l <= pl - TICK);
                if th && tl {
                    break;
                }
                if th || tl {
                    ev = Some((i, if th { 1.0 } else { -1.0 }));
                    break;
                }
            }
            let Some((ti, dir)) = ev else { continue };
            let target_sm = p.sm[ti] + spec.w;
            let ei = ti + p.sm[ti..b1].partition_point(|&m| m < target_sm);
            if ei >= b1 {
                continue; // the cycle ended before the confirmation
            }
            let (level, other) = if dir > 0.0 { (ph, pl) } else { (pl, ph) };
            let held = dir * (p.px[x][ei].c - level) > 0.0;
            out.push(TakeEvent { day: d, cycle: k1, dir, take_idx: ti, eval_idx: ei, end_idx: b1 - 1, level, other_level: other, prev_range: range, held, prev: (a0, b0), start: a1 });
        }
    }
    out
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Drift {
    pub n: usize,
    /// mean signed move (daily-ATR units) in the predicted direction at +W, +2W, cycle end
    pub mean: [f64; 3],
    pub t: [f64; 3],
    /// share of events (ties excluded) where the move to the cycle end went the predicted way
    pub hit: f64,
}

/// Forward move after the confirmation bar, signed by the claim (hold → continuation, raid → reversal).
pub fn drift(p: &Pair, x: usize, evs: &[TakeEvent], spec: CycleSpec, held: bool) -> Drift {
    let mut acc: [Vec<f64>; 3] = Default::default();
    for e in evs.iter().filter(|e| e.held == held) {
        let atr = p.days[e.day].atr[x];
        let sign = if held { e.dir } else { -e.dir };
        let c0 = p.px[x][e.eval_idx].c;
        let at = |mins: u16| -> usize {
            let target = p.sm[e.eval_idx] + mins;
            (e.eval_idx + p.sm[e.eval_idx..=e.end_idx].partition_point(|&m| m <= target)).saturating_sub(1).min(e.end_idx)
        };
        for (k, i) in [at(spec.w), at(2 * spec.w), e.end_idx].into_iter().enumerate() {
            acc[k].push(sign * (p.px[x][i].c - c0) / atr);
        }
    }
    let mut d = Drift { n: acc[0].len(), ..Default::default() };
    for (k, v) in acc.iter().enumerate() {
        if v.len() > 1 {
            let m = v.iter().sum::<f64>() / v.len() as f64;
            let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt();
            d.mean[k] = m;
            d.t[k] = m / (sd / (v.len() as f64).sqrt());
        }
    }
    let moved: Vec<&f64> = acc[2].iter().filter(|x| **x != 0.0).collect();
    d.hit = if moved.is_empty() { 0.0 } else { moved.iter().filter(|x| ***x > 0.0).count() as f64 / moved.len() as f64 };
    d
}

/// Registered trades: raid → reversal toward the other side; hold → continuation, 2R.
pub fn trades(p: &Pair, x: usize, evs: &[TakeEvent], held: bool) -> Vec<Trade> {
    let mut out = vec![];
    for e in evs.iter().filter(|e| e.held == held) {
        let day = &p.days[e.day];
        let Some(flat) = day.flat_idx else { continue };
        let entry_idx = e.eval_idx + 1;
        let exit_idx = e.end_idx.min(flat);
        if entry_idx > exit_idx {
            continue;
        }
        let o = p.px[x][entry_idx].o;
        if held {
            let side = e.dir;
            let stop = e.level - side * 0.25 * e.prev_range;
            let risk = side * (o - stop);
            if risk <= 0.0 {
                continue;
            }
            out.push(Trade { day: e.day, asset: x, side, entry_idx, stop, target: Some(o + side * 2.0 * risk), exit_idx });
        } else {
            let side = -e.dir;
            // stop beyond the raid's extreme (since the take), target the opposite liquidity
            let ext = if e.dir > 0.0 { p.px[x][e.take_idx..=e.eval_idx].iter().map(|b| b.h).fold(f64::MIN, f64::max) + TICK } else { p.px[x][e.take_idx..=e.eval_idx].iter().map(|b| b.l).fold(f64::MAX, f64::min) - TICK };
            let target = e.other_level;
            // the target must be ahead of the entry and the stop behind it
            if side * (target - o) <= 0.0 || side * (o - ext) <= 0.0 {
                continue;
            }
            out.push(Trade { day: e.day, asset: x, side, entry_idx, stop: ext, target: Some(target), exit_idx });
        }
    }
    out
}

#[derive(Clone, Debug, Serialize)]
pub struct CycleReport {
    pub instrument: &'static str,
    pub period: String,
    pub spec: CycleSpec,
    pub reach: Reach,
    pub takes: usize,
    pub held_share: f64,
    pub hold: Drift,
    pub raid: Drift,
    pub placebo_hold: Drift,
    pub placebo_raid: Drift,
    pub raid_trades: Stats,
    pub raid_trades_gross_r: f64,
    pub hold_trades: Stats,
    pub hold_trades_gross_r: f64,
}

pub fn run(p: &Pair, x: usize, days: &[usize], spec: CycleSpec, period: &str, seed: u64) -> CycleReport {
    let reach = reach(p, x, days, spec, seed);
    let evs = takes(p, x, days, spec, &mut || 0.0);
    let mut rng = StdRng::seed_from_u64(seed ^ 0x9e37_79b9);
    let plac = takes(p, x, days, spec, &mut || {
        let m: f64 = rng.gen_range(0.10..0.50);
        if rng.gen_bool(0.5) { m } else { -m }
    });
    let tr = |held: bool| -> (Stats, f64) {
        let t = trades(p, x, &evs, held);
        let o: Vec<_> = t.iter().filter_map(|t| simulate(p, t, 1.0)).collect();
        let (r, u): (Vec<f64>, Vec<f64>) = o.iter().map(|o| (o.r, o.usd)).unzip();
        let g = if o.is_empty() { 0.0 } else { o.iter().map(|o| o.r_gross).sum::<f64>() / o.len() as f64 };
        (stats(&r, &u), g)
    };
    let (raid_trades, rg) = tr(false);
    let (hold_trades, hg) = tr(true);
    CycleReport {
        instrument: NAMES[x],
        period: period.to_string(),
        spec,
        reach,
        takes: evs.len(),
        held_share: if evs.is_empty() { 0.0 } else { evs.iter().filter(|e| e.held).count() as f64 / evs.len() as f64 },
        hold: drift(p, x, &evs, spec, true),
        raid: drift(p, x, &evs, spec, false),
        placebo_hold: drift(p, x, &plac, spec, true),
        placebo_raid: drift(p, x, &plac, spec, false),
        raid_trades,
        raid_trades_gross_r: rg,
        hold_trades,
        hold_trades_gross_r: hg,
    }
}

/// New York clock time of a session minute (0 = 18:00).
fn clock(sm: u16) -> String {
    let m = (sm as u32 + 18 * 60) % 1440;
    format!("{:02}:{:02}", m / 60, m % 60)
}

#[derive(Clone, Debug, Serialize)]
pub struct SlotRow {
    pub slot: String,
    pub takes: usize,
    pub held_share: f64,
    pub hold: Drift,
    pub raid: Drift,
}

/// Hold/raid drift per cycle slot (descriptive; D-8 replication rule: a slot counts only if
/// IS and OOS both show t ≥ 2 with the same sign).
pub fn by_slot(p: &Pair, x: usize, days: &[usize], spec: CycleSpec) -> Vec<SlotRow> {
    let evs = takes(p, x, days, spec, &mut || 0.0);
    let n = SM_END.div_ceil(spec.len) as usize;
    let six = ["Asia", "London", "NY AM", "NY PM"];
    (1..n)
        .map(|k| {
            let e: Vec<TakeEvent> = evs.iter().filter(|e| e.cycle == k).cloned().collect();
            let held = if e.is_empty() { 0.0 } else { e.iter().filter(|x| x.held).count() as f64 / e.len() as f64 };
            let slot = if spec.len == 360 { format!("{} → {}", six[k - 1], six[k]) } else { format!("{}–{}", clock(k as u16 * spec.len), clock(((k as u16 + 1) * spec.len).min(SM_END))) };
            SlotRow { slot, takes: e.len(), held_share: held, hold: drift(p, x, &e, spec, true), raid: drift(p, x, &e, spec, false) }
        })
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct SmtSplit {
    /// hold, and the peer also took its own previous-cycle level by the confirmation bar
    pub hold_confirmed: Drift,
    pub hold_unconfirmed: Drift,
    /// raid, and the peer never took its level: an SMT divergence at the cycle level
    pub raid_smt: Drift,
    pub raid_peer_took: Drift,
    /// `hold_unconfirmed` by cycle index (which transition carries it)
    pub hold_unconfirmed_by_cycle: Vec<(usize, Drift)>,
}

/// The ICT / Quarterly-Theory refinement (deviation D-8): split hold/raid events of `x` by
/// whether the peer index also took *its* previous-cycle level between the cycle open and the
/// confirmation bar.
pub fn smt_split(p: &Pair, x: usize, y: usize, days: &[usize], spec: CycleSpec) -> SmtSplit {
    let evs = takes(p, x, days, spec, &mut || 0.0);
    let peer_took = |e: &TakeEvent| -> bool {
        let (qh, ql) = hl(p, y, e.prev.0, e.prev.1);
        let (h, l) = hl(p, y, e.start, e.eval_idx + 1);
        if e.dir > 0.0 { h >= qh + TICK } else { l <= ql - TICK }
    };
    let (mut hc, mut hu, mut rs, mut rt) = (vec![], vec![], vec![], vec![]);
    for e in evs {
        match (e.held, peer_took(&e)) {
            (true, true) => hc.push(e),
            (true, false) => hu.push(e),
            (false, false) => rs.push(e),
            (false, true) => rt.push(e),
        }
    }
    let mut ks: Vec<usize> = hu.iter().map(|e| e.cycle).collect();
    ks.sort_unstable();
    ks.dedup();
    let by = ks.into_iter().map(|k| (k, drift(p, x, &hu.iter().filter(|e| e.cycle == k).cloned().collect::<Vec<_>>(), spec, true))).collect();
    SmtSplit { hold_confirmed: drift(p, x, &hc, spec, true), hold_unconfirmed: drift(p, x, &hu, spec, true), raid_smt: drift(p, x, &rs, spec, false), raid_peer_took: drift(p, x, &rt, spec, false), hold_unconfirmed_by_cycle: by }
}

#[derive(Clone, Debug, Serialize)]
pub struct TimingRow {
    pub bucket: String,
    /// share of sessions whose RTH high (low) printed in this bucket
    pub high: f64,
    pub low: f64,
    /// Lévy's arcsine law for a driftless random walk, in clock time and in volatility time
    pub arcsine_clock: f64,
    pub arcsine_vol: f64,
}

/// When do the RTH high and low print? Compared with Lévy's arcsine law — the argmax of a
/// random walk falls near the start or end of the window — in clock time and in *volatility
/// time* (the average intraday variance profile), which is what a "time cycle" must beat.
pub fn extreme_timing(p: &Pair, x: usize, days: &[usize], bucket: u16) -> (usize, Vec<TimingRow>) {
    const LEN: usize = 390; // 09:30 → 16:00
    let mut var = vec![0.0f64; LEN];
    let mut cnt = vec![0usize; LEN];
    let nb = LEN.div_ceil(bucket as usize);
    let (mut hi, mut lo, mut n) = (vec![0usize; nb], vec![0usize; nb], 0usize);
    for &d in days {
        let day = &p.days[d];
        let Some(s) = day.rth_start else { continue };
        let e = day.rth_end;
        if e - s < 380 || p.sm[s] != 930 {
            continue; // half days and gaps
        }
        let (mut ih, mut il) = (s, s);
        for i in s..e {
            let b = p.px[x][i];
            let off = (p.sm[i] - 930) as usize;
            if off >= LEN {
                break;
            }
            let prev = if i == s { b.o } else { p.px[x][i - 1].c };
            var[off] += (b.c / prev).ln().powi(2);
            cnt[off] += 1;
            if b.h > p.px[x][ih].h {
                ih = i;
            }
            if b.l < p.px[x][il].l {
                il = i;
            }
        }
        n += 1;
        hi[((p.sm[ih] - 930) / bucket) as usize] += 1;
        lo[((p.sm[il] - 930) / bucket) as usize] += 1;
    }
    let v: Vec<f64> = var.iter().zip(&cnt).map(|(v, c)| if *c > 0 { v / *c as f64 } else { 0.0 }).collect();
    let tot: f64 = v.iter().sum();
    let tau = |m: usize| -> f64 { v[..m.min(LEN)].iter().sum::<f64>() / tot };
    let arc = |a: f64, b: f64| (2.0 / std::f64::consts::PI) * (b.sqrt().asin() - a.sqrt().asin());
    let rows = (0..nb)
        .map(|k| {
            let (a, b) = (k * bucket as usize, ((k + 1) * bucket as usize).min(LEN));
            TimingRow {
                bucket: format!("{}–{}", clock(930 + a as u16), clock(930 + b as u16)),
                high: hi[k] as f64 / n as f64,
                low: lo[k] as f64 / n as f64,
                arcsine_clock: arc(a as f64 / LEN as f64, b as f64 / LEN as f64),
                arcsine_vol: arc(tau(a), tau(b)),
            }
        })
        .collect();
    (n, rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pair::{Ohlc, Series};

    /// One synthetic session from 18:00 ET: cycle 1 takes cycle 0's high and holds, cycle 2
    /// takes cycle 1's high and falls back inside (a raid), cycle 3 takes nothing.
    fn day() -> Pair {
        let t0 = 1_720_562_400i64; // 2024-07-09 22:00 UTC = 18:00 EDT
        let bar = |o: f64, h: f64, l: f64, c: f64| Ohlc { o, h, l, c };
        let px: Vec<Ohlc> = (0..1380)
            .map(|i| match i {
                100 => bar(100.0, 101.0, 99.5, 100.0),
                200 => bar(100.0, 100.5, 99.0, 100.0),
                0..=399 => bar(100.0, 100.5, 99.5, 100.0),
                400 => bar(100.0, 101.5, 100.0, 101.25),
                401..=719 => bar(101.5, 101.5, 101.5, 101.5),
                720..=729 => bar(101.4, 101.4, 101.4, 101.4),
                730 => bar(101.4, 101.75, 101.0, 101.0),
                _ => bar(100.0, 100.0, 100.0, 100.0),
            })
            .collect();
        let s = Series { ts: (0..1380).map(|i| t0 + 60 * i).collect(), px };
        Pair::align(&s, &Series { ts: s.ts.clone(), px: s.px.clone() })
    }

    #[test]
    fn six_hour_cycles_and_hold_vs_raid() {
        let p = day();
        assert_eq!(p.days.len(), 1);
        assert_eq!(cycles(&p, 0, 360), vec![(0, 0, 360), (1, 360, 720), (2, 720, 1080), (3, 1080, 1380)]);
        assert_eq!(cycles(&p, 0, 90).len(), 16);
        let ev = takes(&p, 0, &[0], SPECS[0], &mut || 0.0);
        assert_eq!(ev.len(), 2);
        assert_eq!((ev[0].cycle, ev[0].take_idx, ev[0].dir, ev[0].held), (1, 400, 1.0, true));
        assert_eq!(ev[0].eval_idx, 460);
        assert_eq!((ev[1].cycle, ev[1].take_idx, ev[1].dir, ev[1].held), (2, 730, 1.0, false));
        assert_eq!((ev[1].level, ev[1].other_level), (101.5, 99.5));
    }
}
