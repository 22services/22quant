//! Strategy factory (research/PREREGISTRATION.md, Addendum E): 40 entry ideas × 6 filters ×
//! 3 stops × 3 targets = 2,160 intraday NQ strategies pushed through 8 "agents" that try to
//! kill them. Every gate is fixed here; the caller only picks the cost model and a seed.
//!
//! * **Scout** – the 40 entry ideas ([`Rule`]).
//! * **Builder** – crosses them with filters, stops and targets ([`build`]).
//! * **Backtester** – runs everything on IS 2010–2018.
//! * **Risk** – net R > 0, max drawdown ≤ 8R.
//! * **Statistician** – t ≥ 3, Deflated Sharpe ≥ 0.95 over all trials.
//! * **Devil's advocate** – costs ×2, the same rule on ES, neighbours, years.
//! * **Judge** – opens OOS 2019–2026 once for ≤ 5 finalists (one per family).
//! * **Portfolio** – combines OOS survivors and simulates a LucidFlex 50K evaluation.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{json, Value};

use crate::pair::{Pair, ES, NQ, SM_RTH_OPEN};
use crate::sim::{simulate, Trade};

const TICK: f64 = 0.25;
const SM_LAST_SIGNAL: u16 = 1260; // 15:00 ET
/// Earlier registered trials (Addenda A–D) that count toward the Deflated Sharpe.
pub const PRIOR_TRIALS: usize = 1116;

// ───────────────────────────── Scout: entry ideas ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Orb(u16),
    PrevDay,
    Overnight,
    Gap(f64),
    Noise(f64),
    Twap(f64),
    Momentum(u16),
    Cycle(u16),
    Smt(bool), // true = prior-day levels, false = 30-minute opening range
    Burst(f64),
    // round 2 (Addendum F)
    TurnOfMonth,
    OvernightRet(f64),
    PrevLastHour,
    Nr7,
    InsideDay,
    PrevDayMove,
    OpenReversal,
    SmallOr,
    PrevCloseDev(u16),
    LateMomentum,
    // round 3 (Addendum H): economic calendar
    FomcPre,
    FomcPost,
    FomcNext,
    NfpOrb,
    NfpOpen,
    NfpEve,
    EventTrend,
}

impl Rule {
    /// Session minute of the time exit when it is not 15:55.
    fn exit_sm(&self) -> Option<u16> {
        matches!(self, Rule::FomcPre).then_some(1195) // 13:55 ET, before the 14:00 statement
    }
}

// ───────────────────────────── economic calendar (Addendum H) ─────────────────────────────

static CAL_PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Where the official FOMC decision dates live (default `data/calendar/fomc.csv`).
pub fn set_calendar_path(p: std::path::PathBuf) {
    let _ = CAL_PATH.set(p);
}

/// Per-session event flags. FOMC: official scheduled decision days. NFP: the BLS rule (third
/// Friday after the week containing the 12th; previous session if that Friday is not one).
#[derive(Clone, Debug, Default)]
pub struct Events {
    pub fomc: Vec<bool>,
    pub nfp: Vec<bool>,
    pub fomc_days: usize,
}

pub fn events(p: &Pair) -> Events {
    let n = p.days.len();
    let path = CAL_PATH.get().cloned().unwrap_or_else(|| "data/calendar/fomc.csv".into());
    let fomc_dates: std::collections::BTreeSet<NaiveDate> = std::fs::read_to_string(&path)
        .map(|t| t.lines().skip(1).filter_map(|l| l.split(',').next().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())).collect())
        .unwrap_or_default();
    let by_date: BTreeMap<NaiveDate, usize> = p.days.iter().enumerate().map(|(i, d)| (d.date, i)).collect();
    let mut fomc = vec![false; n];
    for dt in &fomc_dates {
        if let Some(&i) = by_date.get(dt) {
            fomc[i] = true;
        }
    }
    let mut nfp = vec![false; n];
    if let (Some(first), Some(last)) = (p.days.first(), p.days.last()) {
        let (mut y, mut m) = (first.date.year(), first.date.month());
        loop {
            let d12 = NaiveDate::from_ymd_opt(y, m, 12).unwrap();
            let sat = d12 + chrono::Duration::days(6 - d12.weekday().num_days_from_sunday() as i64);
            let rel = sat + chrono::Duration::days(20);
            if rel > last.date {
                break;
            }
            // the session on that date, or the latest one before it (holiday)
            if let Some((_, &i)) = by_date.range(..=rel).next_back() {
                if (rel - p.days[i].date).num_days() <= 3 {
                    nfp[i] = true;
                }
            }
            (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        }
    }
    Events { fomc_days: fomc.iter().filter(|x| **x).count(), fomc, nfp }
}

#[derive(Clone, Copy, Debug)]
pub struct Idea {
    pub rule: Rule,
    pub follow: bool,
}

impl Idea {
    pub fn family(&self) -> &'static str {
        match self.rule {
            Rule::Orb(_) => "orb",
            Rule::PrevDay => "prev_day",
            Rule::Overnight => "overnight",
            Rule::Gap(_) => "gap",
            Rule::Noise(_) => "noise",
            Rule::Twap(_) => "twap",
            Rule::Momentum(_) => "momentum",
            Rule::Cycle(_) => "cycle",
            Rule::Smt(_) => "smt",
            Rule::Burst(_) => "burst",
            Rule::TurnOfMonth => "calendar",
            Rule::OvernightRet(_) => "overnight_ret",
            Rule::PrevLastHour => "prev_last_hour",
            Rule::Nr7 => "nr7",
            Rule::InsideDay => "inside_day",
            Rule::PrevDayMove => "prev_day_move",
            Rule::OpenReversal => "open_reversal",
            Rule::SmallOr => "small_or",
            Rule::PrevCloseDev(_) => "prev_close_dev",
            Rule::LateMomentum => "late_momentum",
            Rule::FomcPre => "fomc_pre",
            Rule::FomcPost => "fomc_post",
            Rule::FomcNext => "fomc_next",
            Rule::NfpOrb => "nfp_orb",
            Rule::NfpOpen => "nfp_open",
            Rule::NfpEve => "nfp_eve",
            Rule::EventTrend => "event_trend",
        }
    }
    pub fn name(&self) -> String {
        let r = match self.rule {
            Rule::Orb(n) => format!("ORB {n}m"),
            Rule::PrevDay => "Prior-day H/L".into(),
            Rule::Overnight => "Overnight H/L".into(),
            Rule::Gap(g) => format!("Gap ≥{g:.2} ATR"),
            Rule::Noise(k) => format!("Noise band k={k}"),
            Rule::Twap(k) => format!("TWAP dev {k:.2} ATR"),
            Rule::Momentum(sm) => format!("Momentum @{}", clock(sm)),
            Rule::Cycle(l) => format!("Cycle {l}m break"),
            Rule::Smt(pd) => format!("NQ/ES divergence {}", if pd { "prior-day" } else { "OR30" }),
            Rule::Burst(k) => format!("15m burst ≥{k:.2} ATR"),
            Rule::TurnOfMonth => "Turn of month (long)".into(),
            Rule::OvernightRet(k) => format!("Overnight move ≥{k:.2} ATR"),
            Rule::PrevLastHour => "Prior day last hour".into(),
            Rule::Nr7 => "NR7 → OR30 break".into(),
            Rule::InsideDay => "Inside day → prior H/L break".into(),
            Rule::PrevDayMove => "Prior day move ≥1 ATR".into(),
            Rule::OpenReversal => "Opening move @10:00".into(),
            Rule::SmallOr => "Small OR30 (<0.25 ATR) break".into(),
            Rule::PrevCloseDev(sm) => format!("≥0.5 ATR from prior close @{}", clock(sm)),
            Rule::LateMomentum => "Late momentum @15:25".into(),
            Rule::FomcPre => "FOMC day long 09:30→13:55".into(),
            Rule::FomcPost => "FOMC 14:00→14:30 move".into(),
            Rule::FomcNext => "Day after FOMC (FOMC afternoon move)".into(),
            Rule::NfpOrb => "NFP day OR30 break".into(),
            Rule::NfpOpen => "NFP 08:30→09:30 move".into(),
            Rule::NfpEve => "Eve of NFP long".into(),
            Rule::EventTrend => "Event day ≥0.5 ATR from prior close @11:00".into(),
        };
        format!("{r} {}", if self.follow { "follow" } else { "fade" })
    }
}

fn clock(sm: u16) -> String {
    let m = (sm as u32 + 18 * 60) % 1440;
    format!("{:02}:{:02}", m / 60, m % 60)
}

pub fn scout() -> Vec<Idea> {
    let mut rules = vec![];
    for n in [5, 15, 30, 60] {
        rules.push(Rule::Orb(n));
    }
    rules.push(Rule::PrevDay);
    rules.push(Rule::Overnight);
    for g in [0.15, 0.30] {
        rules.push(Rule::Gap(g));
    }
    for k in [0.5, 1.0] {
        rules.push(Rule::Noise(k));
    }
    for k in [0.20, 0.35] {
        rules.push(Rule::Twap(k));
    }
    for t in [1200, 1260] {
        rules.push(Rule::Momentum(t));
    }
    for l in [60, 90] {
        rules.push(Rule::Cycle(l));
    }
    for pd in [true, false] {
        rules.push(Rule::Smt(pd));
    }
    for k in [0.25, 0.40] {
        rules.push(Rule::Burst(k));
    }
    // round 2 (Addendum F)
    rules.push(Rule::TurnOfMonth);
    for k in [0.25, 0.50] {
        rules.push(Rule::OvernightRet(k));
    }
    rules.extend([Rule::PrevLastHour, Rule::Nr7, Rule::InsideDay, Rule::PrevDayMove, Rule::OpenReversal, Rule::SmallOr]);
    for t in [1020, 1140] {
        rules.push(Rule::PrevCloseDev(t));
    }
    rules.push(Rule::LateMomentum);
    // round 3 (Addendum H)
    rules.extend([Rule::FomcPre, Rule::FomcPost, Rule::FomcNext, Rule::NfpOrb, Rule::NfpOpen, Rule::NfpEve, Rule::EventTrend]);
    rules.into_iter().flat_map(|rule| [true, false].map(|follow| Idea { rule, follow })).collect()
}

// ───────────────────────────── Builder ─────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Filter {
    None,
    PeerAgree,
    PeerDisagree,
    LowVol,
    HighVol,
    WithTrend,
    EventDay,
    NoEvent,
}
pub const FILTERS: [Filter; 8] = [Filter::None, Filter::PeerAgree, Filter::PeerDisagree, Filter::LowVol, Filter::HighVol, Filter::WithTrend, Filter::EventDay, Filter::NoEvent];
pub const STOPS: [f64; 3] = [0.10, 0.25, 0.50];
pub const TARGETS: [Option<f64>; 3] = [Some(1.0), Some(2.0), None];

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub id: usize,
    pub idea: usize,
    pub filter: Filter,
    pub stop: f64,
    pub target: Option<f64>,
}

pub fn build(ideas: &[Idea]) -> Vec<Spec> {
    let mut out = vec![];
    for i in 0..ideas.len() {
        for filter in FILTERS {
            for stop in STOPS {
                for target in TARGETS {
                    out.push(Spec { id: out.len(), idea: i, filter, stop, target });
                }
            }
        }
    }
    out
}

fn filter_name(f: Filter) -> &'static str {
    match f {
        Filter::None => "no filter",
        Filter::PeerAgree => "ES agrees",
        Filter::PeerDisagree => "ES disagrees",
        Filter::LowVol => "low vol",
        Filter::HighVol => "high vol",
        Filter::WithTrend => "with 20d trend",
        Filter::EventDay => "FOMC/NFP day",
        Filter::NoEvent => "no FOMC/NFP",
    }
}

fn target_name(t: Option<f64>) -> String {
    t.map(|r| format!("{r}R")).unwrap_or_else(|| "time exit".into())
}

pub fn spec_name(ideas: &[Idea], s: &Spec) -> String {
    format!("{} · {} · stop {:.2} ATR · {}", ideas[s.idea].name(), filter_name(s.filter), s.stop, target_name(s.target))
}

// ───────────────────────────── per-day context and signals ─────────────────────────────

#[derive(Clone, Debug, Default)]
struct DayCtx {
    ok: bool,
    /// a full 250-session history exists for the vol median (D-10)
    vol_known: bool,
    low_vol: bool,
    trend: f64,
}

fn contexts(p: &Pair, x: usize) -> Vec<DayCtx> {
    let n = p.days.len();
    let mut ratio = vec![f64::NAN; n];
    for d in 1..n {
        let c = p.days[d - 1].close[x];
        ratio[d] = p.days[d].atr[x] / c;
    }
    (0..n)
        .map(|d| {
            let day = &p.days[d];
            let ok = d > 20 && day.rth_start.is_some() && day.flat_idx.is_some() && day.atr[x].is_finite() && day.atr[x] > 0.0;
            if !ok {
                return DayCtx::default();
            }
            let lo = d.saturating_sub(250).max(1);
            let mut hist: Vec<f64> = ratio[lo..d].iter().copied().filter(|v| v.is_finite()).collect();
            hist.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let vol_known = hist.len() >= 250;
            let med = if hist.is_empty() { ratio[d] } else { hist[hist.len() / 2] };
            let dt = p.days[d - 1].close[x] - p.days[d - 21].close[x];
            DayCtx { ok, vol_known, low_vol: ratio[d] <= med, trend: if dt == 0.0 { 0.0 } else { dt.signum() } }
        })
        .collect()
}

fn hl(p: &Pair, x: usize, a: usize, b: usize) -> (f64, f64) {
    p.px[x][a..b].iter().fold((f64::MIN, f64::MAX), |(h, l), r| (h.max(r.h), l.min(r.l)))
}

/// Bars of day `d` with session minute in `[from, to)`.
fn range(p: &Pair, d: usize, from: u16, to: u16) -> (usize, usize) {
    let day = &p.days[d];
    let a = day.start + p.sm[day.start..day.end].partition_point(|&m| m < from);
    let b = a + p.sm[a..day.end].partition_point(|&m| m < to);
    (a, b)
}

/// The raw break direction (+1 up / −1 down) and the signal bar of `rule` on day `d` for `x`.
fn signal(p: &Pair, x: usize, d: usize, rule: Rule, ev: &Events) -> Option<(usize, f64)> {
    let day = &p.days[d];
    let rs = day.rth_start?;
    let atr = day.atr[x];
    let px = &p.px[x];
    let open = px[rs].o;
    let (a, b) = range(p, d, SM_RTH_OPEN, SM_LAST_SIGNAL + 1);
    if b <= a {
        return None;
    }
    let first_break = |from: usize, hi: f64, lo: f64| -> Option<(usize, f64)> {
        for i in from..b {
            // a *fresh* break: the previous bar was still inside the level (D-10)
            let prev_in_hi = i == 0 || px[i - 1].h < hi + TICK;
            let prev_in_lo = i == 0 || px[i - 1].l > lo - TICK;
            let (u, dn) = (px[i].h >= hi + TICK && prev_in_hi, px[i].l <= lo - TICK && prev_in_lo);
            if u && dn {
                return None;
            }
            if u {
                return Some((i, 1.0));
            }
            if dn {
                return Some((i, -1.0));
            }
        }
        None
    };
    match rule {
        Rule::Orb(n) => {
            let (oa, ob) = range(p, d, SM_RTH_OPEN, SM_RTH_OPEN + n);
            if ob <= oa {
                return None;
            }
            let (h, l) = hl(p, x, oa, ob);
            (ob..b).find_map(|i| if px[i].c > h { Some((i, 1.0)) } else if px[i].c < l { Some((i, -1.0)) } else { None })
        }
        Rule::PrevDay => {
            let pd = &p.days[d - 1];
            first_break(a, pd.high[x], pd.low[x])
        }
        Rule::Overnight => {
            if rs <= day.start {
                return None;
            }
            let (h, l) = hl(p, x, day.start, rs);
            first_break(a, h, l)
        }
        Rule::Gap(g) => {
            let gap = open - p.days[d - 1].close[x];
            (gap.abs() >= g * atr).then_some((rs, gap.signum()))
        }
        Rule::Noise(k) => {
            for cp in (960..=SM_LAST_SIGNAL).step_by(30) {
                let i = p.at_minute(d, cp)?;
                if p.sm[i] != cp {
                    continue;
                }
                let band = k * atr * (((cp - SM_RTH_OPEN) as f64) / 390.0).sqrt();
                let c = px[i].c;
                if c > open + band {
                    return Some((i, 1.0));
                }
                if c < open - band {
                    return Some((i, -1.0));
                }
            }
            None
        }
        Rule::Twap(k) => {
            let mut sum = 0.0;
            for (n, i) in (a..b).enumerate() {
                sum += px[i].c;
                let twap = sum / (n + 1) as f64;
                if p.sm[i] >= 960 {
                    let dev = px[i].c - twap;
                    if dev.abs() >= k * atr {
                        return Some((i, dev.signum()));
                    }
                }
            }
            None
        }
        Rule::Momentum(t) => {
            let i = p.at_minute(d, t)?;
            if p.sm[i] != t {
                return None;
            }
            let m = px[i].c - open;
            (m != 0.0).then_some((i, m.signum()))
        }
        Rule::Cycle(len) => {
            let mut cache: Option<(u16, f64, f64)> = None;
            for i in a..b {
                let k = p.sm[i] / len;
                if k == 0 {
                    continue;
                }
                if cache.map(|c| c.0) != Some(k) {
                    let (ca, cb) = range(p, d, (k - 1) * len, k * len);
                    if cb <= ca {
                        cache = None;
                        continue;
                    }
                    let (h, l) = hl(p, x, ca, cb);
                    cache = Some((k, h, l));
                }
                let (_, h, l) = cache.unwrap();
                let (u, dn) = (px[i].h >= h + TICK && px[i - 1].h < h + TICK, px[i].l <= l - TICK && px[i - 1].l > l - TICK);
                if u && dn {
                    return None;
                }
                if u || dn {
                    return Some((i, if u { 1.0 } else { -1.0 }));
                }
            }
            None
        }
        Rule::Smt(prior_day) => {
            let y = 1 - x;
            let lv = |z: usize| -> Option<(f64, f64)> {
                if prior_day {
                    Some((p.days[d - 1].high[z], p.days[d - 1].low[z]))
                } else {
                    let (oa, ob) = range(p, d, SM_RTH_OPEN, SM_RTH_OPEN + 30);
                    (ob > oa).then(|| hl(p, z, oa, ob))
                }
            };
            let (lx, ly) = (lv(x)?, lv(y)?);
            let from = if prior_day { a } else { range(p, d, SM_RTH_OPEN + 30, SM_LAST_SIGNAL + 1).0 };
            let mut took = [[false; 2]; 2];
            for i in from..b {
                took[0][0] |= px[i].h >= lx.0 + TICK;
                took[0][1] |= px[i].l <= lx.1 - TICK;
                took[1][0] |= p.px[y][i].h >= ly.0 + TICK;
                took[1][1] |= p.px[y][i].l <= ly.1 - TICK;
                if took[0][0] != took[1][0] && took[0][1] != took[1][1] {
                    return None;
                }
                if took[0][0] != took[1][0] {
                    return Some((i, 1.0));
                }
                if took[0][1] != took[1][1] {
                    return Some((i, -1.0));
                }
                if took[0][0] && took[1][0] && took[0][1] && took[1][1] {
                    return None;
                }
            }
            None
        }
        Rule::TurnOfMonth => {
            let m = day.date.month();
            let last = p.days.get(d + 1).map_or(false, |n| n.date.month() != m); // the trading calendar is known in advance
            let nth = (0..=d).rev().take_while(|&j| p.days[j].date.month() == m).count();
            (last || nth <= 3).then_some((rs, 1.0))
        }
        Rule::OvernightRet(k) => {
            let m = open - px[day.start].o;
            (m.abs() >= k * atr && m != 0.0).then_some((rs, m.signum()))
        }
        Rule::PrevLastHour => {
            let a1 = p.at_minute(d - 1, 1260)?;
            let (_, b1) = range(p, d - 1, 1260, 1320);
            if b1 <= a1 + 30 {
                return None;
            }
            let m = p.px[x][b1 - 1].c - p.px[x][a1].o;
            (m != 0.0).then_some((rs, m.signum()))
        }
        Rule::Nr7 | Rule::SmallOr => {
            if let Rule::Nr7 = rule {
                if d < 7 {
                    return None;
                }
                let r = |j: usize| p.days[j].high[x] - p.days[j].low[x];
                if !((d - 7)..(d - 1)).all(|j| r(d - 1) < r(j)) {
                    return None;
                }
            }
            let (oa, ob) = range(p, d, SM_RTH_OPEN, SM_RTH_OPEN + 30);
            if ob <= oa {
                return None;
            }
            let (h, l) = hl(p, x, oa, ob);
            if matches!(rule, Rule::SmallOr) && h - l >= 0.25 * atr {
                return None;
            }
            (ob..b).find_map(|i| if px[i].c > h { Some((i, 1.0)) } else if px[i].c < l { Some((i, -1.0)) } else { None })
        }
        Rule::InsideDay => {
            if d < 2 {
                return None;
            }
            let (a1, b1) = (&p.days[d - 1], &p.days[d - 2]);
            if !(a1.high[x] < b1.high[x] && a1.low[x] > b1.low[x]) {
                return None;
            }
            first_break(a, a1.high[x], a1.low[x])
        }
        Rule::PrevDayMove => {
            if d < 2 {
                return None;
            }
            let m = p.days[d - 1].close[x] - p.days[d - 2].close[x];
            (m.abs() >= atr).then_some((rs, m.signum()))
        }
        Rule::OpenReversal | Rule::LateMomentum => {
            let t = if matches!(rule, Rule::OpenReversal) { 960 } else { 1285 };
            let i = p.at_minute(d, t)?;
            if p.sm[i] != t {
                return None;
            }
            let m = px[i].c - open;
            (m != 0.0).then_some((i, m.signum()))
        }
        Rule::PrevCloseDev(t) => {
            let i = p.at_minute(d, t)?;
            if p.sm[i] != t {
                return None;
            }
            let m = px[i].c - p.days[d - 1].close[x];
            (m.abs() >= 0.5 * atr).then_some((i, m.signum()))
        }
        Rule::FomcPre => ev.fomc[d].then_some((rs, 1.0)),
        Rule::FomcPost => {
            if !ev.fomc[d] {
                return None;
            }
            let (i0, i1) = (p.at_minute(d, 1199)?, p.at_minute(d, 1230)?);
            if p.sm[i1] != 1230 {
                return None;
            }
            let m = px[i1].c - px[i0].c;
            (m != 0.0).then_some((i1, m.signum()))
        }
        Rule::FomcNext => {
            if !ev.fomc[d - 1] {
                return None;
            }
            let i0 = p.at_minute(d - 1, 1200)?;
            let (_, b1) = range(p, d - 1, 1200, 1320);
            if b1 <= i0 + 10 {
                return None;
            }
            let m = p.px[x][b1 - 1].c - p.px[x][i0].o;
            (m != 0.0).then_some((rs, m.signum()))
        }
        Rule::NfpOrb => {
            if !ev.nfp[d] {
                return None;
            }
            let (oa, ob) = range(p, d, SM_RTH_OPEN, SM_RTH_OPEN + 30);
            if ob <= oa {
                return None;
            }
            let (h, l) = hl(p, x, oa, ob);
            (ob..b).find_map(|i| if px[i].c > h { Some((i, 1.0)) } else if px[i].c < l { Some((i, -1.0)) } else { None })
        }
        Rule::NfpOpen => {
            if !ev.nfp[d] {
                return None;
            }
            let (pa, pb) = range(p, d, 860, 870); // 08:20–08:29
            if pb <= pa {
                return None;
            }
            let m = open - px[pb - 1].c;
            (m != 0.0).then_some((rs, m.signum()))
        }
        Rule::NfpEve => (d + 1 < ev.nfp.len() && ev.nfp[d + 1]).then_some((rs, 1.0)),
        Rule::EventTrend => {
            if !(ev.fomc[d] || ev.nfp[d]) {
                return None;
            }
            let i = p.at_minute(d, 1020)?;
            if p.sm[i] != 1020 {
                return None;
            }
            let m = px[i].c - p.days[d - 1].close[x];
            (m.abs() >= 0.5 * atr).then_some((i, m.signum()))
        }
        Rule::Burst(k) => {
            for i in (a + 15)..b {
                if p.sm[i] < 960 {
                    continue;
                }
                let m = px[i].c - px[i - 15].c;
                if m.abs() >= k * atr {
                    return Some((i, m.signum()));
                }
            }
            None
        }
    }
}

/// `signals[idea][day] = Some((signal_idx, side))`, side already oriented (follow / fade).
type Sigs = Vec<Vec<Option<(usize, f64)>>>;

fn all_signals(p: &Pair, x: usize, ideas: &[Idea], days: &[usize], ev: &Events) -> Sigs {
    let rules: Vec<Rule> = {
        let mut r: Vec<Rule> = vec![];
        for i in ideas {
            if !r.contains(&i.rule) {
                r.push(i.rule);
            }
        }
        r
    };
    let mut raw: Vec<Vec<Option<(usize, f64)>>> = vec![vec![]; rules.len()];
    std::thread::scope(|sc| {
        let hs: Vec<_> = rules.iter().map(|&rule| sc.spawn(move || days.iter().map(|&d| signal(p, x, d, rule, ev)).collect::<Vec<_>>())).collect();
        for (k, h) in hs.into_iter().enumerate() {
            raw[k] = h.join().expect("signal thread");
        }
    });
    ideas
        .iter()
        .map(|i| {
            let k = rules.iter().position(|r| *r == i.rule).unwrap();
            raw[k].iter().map(|s| s.map(|(idx, dir)| (idx, if i.follow { dir } else { -dir }))).collect()
        })
        .collect()
}

// ───────────────────────────── simulation ─────────────────────────────

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub n: usize,
    pub mean_r: f64,
    pub t: f64,
    pub win: f64,
    pub sr: f64,
    pub maxdd_r: f64,
    pub total_r: f64,
    #[serde(skip)]
    pub skew: f64,
    #[serde(skip)]
    pub kurt: f64,
}

fn stats(r: &[f64]) -> Stats {
    let n = r.len();
    if n < 2 {
        return Stats { n, ..Default::default() };
    }
    let m = r.iter().sum::<f64>() / n as f64;
    let sd = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt();
    let (mut eq, mut peak, mut dd) = (0.0f64, 0.0f64, 0.0f64);
    for x in r {
        eq += x;
        peak = peak.max(eq);
        dd = dd.max(peak - eq);
    }
    let (skew, kurt) = if sd > 0.0 { (r.iter().map(|x| ((x - m) / sd).powi(3)).sum::<f64>() / n as f64, r.iter().map(|x| ((x - m) / sd).powi(4)).sum::<f64>() / n as f64) } else { (0.0, 3.0) };
    Stats { n, mean_r: m, t: if sd > 0.0 { m / (sd / (n as f64).sqrt()) } else { 0.0 }, win: r.iter().filter(|x| **x > 0.0).count() as f64 / n as f64, sr: if sd > 0.0 { m / sd } else { 0.0 }, maxdd_r: dd, total_r: eq, skew, kurt }
}

struct Env<'a> {
    p: &'a Pair,
    x: usize,
    days: &'a [usize],
    sigs: Sigs,
    ctx: Vec<DayCtx>,
    ev: Events,
    exits: Vec<Option<u16>>,
}

impl<'a> Env<'a> {
    fn new(p: &'a Pair, x: usize, ideas: &[Idea], days: &'a [usize]) -> Self {
        let ev = events(p);
        Env { p, x, days, sigs: all_signals(p, x, ideas, days, &ev), ctx: contexts(p, x), exits: ideas.iter().map(|i| i.rule.exit_sm()).collect(), ev }
    }

    /// (day, R) per trade.
    fn run(&self, s: &Spec, cost_mult: f64) -> Vec<(usize, f64)> {
        let (p, x) = (self.p, self.x);
        let y = 1 - x;
        let mut out = vec![];
        for (k, &d) in self.days.iter().enumerate() {
            let Some((sig, side)) = self.sigs[s.idea][k] else { continue };
            let c = &self.ctx[d];
            if !c.ok {
                continue;
            }
            let day = &p.days[d];
            let (Some(rs), Some(flat)) = (day.rth_start, day.flat_idx) else { continue };
            let keep = match s.filter {
                Filter::None => true,
                Filter::PeerAgree | Filter::PeerDisagree => {
                    let dm = p.px[y][sig].c - p.px[y][rs].o;
                    dm != 0.0 && ((dm.signum() == side) == (s.filter == Filter::PeerAgree))
                }
                Filter::LowVol => c.vol_known && c.low_vol,
                Filter::HighVol => c.vol_known && !c.low_vol,
                Filter::WithTrend => c.trend == side,
                Filter::EventDay => self.ev.fomc[d] || self.ev.nfp[d],
                Filter::NoEvent => !(self.ev.fomc[d] || self.ev.nfp[d]),
            };
            if !keep || sig + 1 > flat {
                continue;
            }
            let o = p.px[x][sig + 1].o;
            let risk = s.stop * day.atr[x];
            let exit_idx = self.exits[s.idea].and_then(|sm| p.at_minute(d, sm)).map_or(flat, |i| i.min(flat));
            if sig + 1 > exit_idx {
                continue;
            }
            let t = Trade { day: d, asset: x, side, entry_idx: sig + 1, stop: o - side * risk, target: s.target.map(|m| o + side * m * risk), exit_idx };
            if let Some(r) = simulate(p, &t, cost_mult) {
                out.push((d, r.r));
            }
        }
        out
    }
}

fn years_positive(p: &Pair, rows: &[(usize, f64)]) -> (f64, Vec<Value>) {
    let mut y: BTreeMap<i32, (usize, f64)> = BTreeMap::new();
    for (d, r) in rows {
        let e = y.entry(p.days[*d].date.year()).or_default();
        e.0 += 1;
        e.1 += r;
    }
    let el: Vec<_> = y.values().filter(|v| v.0 >= 10).collect();
    let frac = if el.is_empty() { 0.0 } else { el.iter().filter(|v| v.1 > 0.0).count() as f64 / el.len() as f64 };
    (frac, y.into_iter().map(|(year, (n, r))| json!({"year": year, "n": n, "r": r})).collect())
}

// ───────────────────────────── the pipeline ─────────────────────────────

pub trait Reporter: Sync {
    fn phase(&self, agent: &str, progress: f64);
    fn log(&self, agent: &str, en: String, fr: String);
}

pub const GATES: [&str; 10] = ["trades", "positive", "drawdown", "t3", "dsr", "costs2", "es", "plateau", "years", "oos"];

fn par_map<T: Send, F: Fn(usize) -> T + Sync>(n: usize, f: F, done: &AtomicUsize) -> Vec<T> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let next = AtomicUsize::new(0);
    let mut parts: Vec<Vec<(usize, T)>> = vec![];
    std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                sc.spawn(|| {
                    let mut v = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            break;
                        }
                        v.push((i, f(i)));
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                    v
                })
            })
            .collect();
        for h in hs {
            parts.push(h.join().expect("worker"));
        }
    });
    let mut all: Vec<(usize, T)> = parts.into_iter().flatten().collect();
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// Run all 8 agents. `p` must use the chosen cost model. Returns the `Result` JSON of
/// docs/lab_api.md.
pub fn run(p: &Pair, cost: &str, seed: u64, rep: &dyn Reporter) -> Value {
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let (is_from, is_to, oos_from, oos_to) = (d(2010, 6, 7), d(2018, 12, 31), d(2019, 1, 2), d(2026, 7, 9));
    let is_days = p.usable_days(is_from, is_to);
    let oos_days = p.usable_days(oos_from, oos_to);
    let t0 = std::time::Instant::now();

    // 1. Scout
    rep.phase("scout", 0.0);
    let ideas = scout();
    let fams: std::collections::BTreeSet<&str> = ideas.iter().map(|i| i.family()).collect();
    rep.log("scout", format!("{} entry ideas from {} documented intraday effects (round 1: ORB, gaps, prior-day & overnight levels, noise band, TWAP, momentum, time cycles, NQ/ES divergence, bursts; round 2: turn of month, overnight move, prior last hour, NR7, inside day, prior-day move, opening reversal, small OR, distance to prior close, last-half-hour momentum), each traded with or against the move.", ideas.len(), fams.len()), format!("{} idées d'entrée issues de {} effets intraday documentés (tour 1 : ORB, gaps, niveaux de la veille et de la nuit, bande de bruit, TWAP, momentum, cycles temporels, divergence NQ/ES, accélérations ; tour 2 : tournant du mois, mouvement de nuit, dernière heure de la veille, NR7, inside day, mouvement de la veille, retournement d'ouverture, petit OR, écart à la clôture de la veille, momentum de dernière demi-heure), chacune dans le sens du mouvement ou à contre-sens.", ideas.len(), fams.len()));

    // 2. Builder
    rep.phase("builder", 0.05);
    let specs = build(&ideas);
    let n_trials = specs.len() + PRIOR_TRIALS;
    rep.log("builder", format!("{} strategies = {} ideas × 8 filters × 3 stops × 3 targets. Deflated Sharpe will count {} trials (this run + {} earlier).", specs.len(), ideas.len(), n_trials, PRIOR_TRIALS), format!("{} stratégies = {} idées × 8 filtres × 3 stops × 3 objectifs. Le Sharpe dégonflé comptera {} essais (ce run + {} antérieurs).", specs.len(), ideas.len(), n_trials, PRIOR_TRIALS));

    // 3. Backtester (IS only)
    rep.phase("backtester", 0.08);
    rep.log("backtester", format!("Computing signals on {} in-sample sessions (2010-06 → 2018-12), NQ and ES. The 2019–2026 data stays sealed.", is_days.len()), format!("Calcul des signaux sur {} séances in-sample (2010-06 → 2018-12), NQ et ES. Les données 2019–2026 restent scellées.", is_days.len()));
    let env = Env::new(p, NQ, &ideas, &is_days);
    let done = AtomicUsize::new(0);
    let total = specs.len();
    let progress = std::sync::Mutex::new(0usize);
    let tick = |i: usize| {
        let mut last = progress.lock().unwrap();
        if i >= *last + total / 40 {
            *last = i;
            rep.phase("backtester", 0.10 + 0.55 * i as f64 / total as f64);
        }
    };
    let runs: Vec<(Stats, Vec<(usize, f64)>)> = par_map(
        total,
        |i| {
            let rows = env.run(&specs[i], 1.0);
            tick(done.load(Ordering::Relaxed));
            let r: Vec<f64> = rows.iter().map(|x| x.1).collect();
            (stats(&r), rows)
        },
        &done,
    );
    let total_trades: usize = runs.iter().map(|r| r.0.n).sum();
    rep.log("backtester", format!("{} strategies backtested, {} simulated trades in {:.1} s (Rust, {} threads).", total, total_trades, t0.elapsed().as_secs_f64(), std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)), format!("{} stratégies backtestées, {} trades simulés en {:.1} s (Rust, {} threads).", total, total_trades, t0.elapsed().as_secs_f64(), std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)));

    // gate bookkeeping
    let mut gates: Vec<BTreeMap<&str, bool>> = vec![BTreeMap::new(); total];
    let alive = |g: &BTreeMap<&str, bool>| g.values().all(|v| *v);
    for (i, (s, _)) in runs.iter().enumerate() {
        gates[i].insert("trades", s.n >= 150);
    }
    let count = |gates: &[BTreeMap<&str, bool>]| gates.iter().filter(|g| alive(g)).count();
    let mut agents = vec![json!({"id": "scout", "in": 0, "out": ideas.len()}), json!({"id": "builder", "in": ideas.len(), "out": total})];
    let mut funnel = vec![];
    let n_bt = count(&gates);
    funnel.push(json!({"gate": "trades", "passed": n_bt}));
    agents.push(json!({"id": "backtester", "in": total, "out": n_bt}));

    // 4. Risk
    rep.phase("risk", 0.66);
    for (i, (s, _)) in runs.iter().enumerate() {
        if alive(&gates[i]) {
            gates[i].insert("positive", s.mean_r > 0.0);
        }
    }
    funnel.push(json!({"gate": "positive", "passed": count(&gates)}));
    // Addendum J: drawdown is a sizing question. Size = $1,500 / IS max DD (R); tradable if that
    // covers the risk of one MNQ contract at the strategy's stop at today's NQ ATR.
    let atr_now = p.days.iter().rev().find(|d| d.atr[NQ].is_finite()).map(|d| d.atr[NQ]).unwrap_or(f64::NAN);
    let usd_per_r: Vec<f64> = runs.iter().map(|r| if r.0.maxdd_r > 0.0 { 1500.0 / r.0.maxdd_r } else { 1500.0 }).collect();
    let one_mnq: Vec<f64> = specs.iter().map(|s| s.stop * atr_now * 2.0).collect();
    for i in 0..total {
        if alive(&gates[i]) {
            gates[i].insert("drawdown", usd_per_r[i] >= one_mnq[i]);
        }
    }
    let n_risk = count(&gates);
    funnel.push(json!({"gate": "drawdown", "passed": n_risk}));
    agents.push(json!({"id": "risk", "in": n_bt, "out": n_risk}));
    let pos = runs.iter().filter(|r| r.0.n >= 150 && r.0.mean_r > 0.0).count();
    rep.log("risk", format!("{} of {} strategies with enough trades lose money after costs. Of the {} profitable ones, {} can be sized so their in-sample drawdown stays within $1,500 while risking at least one MNQ contract (today's NQ ATR {:.0} pts).", n_bt - pos, n_bt, pos, n_risk, atr_now), format!("{} des {} stratégies avec assez de trades perdent de l'argent après coûts. Sur les {} rentables, {} peuvent être dimensionnées pour garder leur drawdown in-sample sous 1 500 $ en risquant au moins un contrat MNQ (ATR NQ actuel {:.0} pts).", n_bt - pos, n_bt, pos, n_risk, atr_now));

    // 5. Statistician
    rep.phase("statistician", 0.70);
    // Addendum J: Deflated Sharpe in daily units, with the effective number of independent trials.
    let dser: Vec<Stats> = runs.iter().map(|r| stats(&daily(&r.1, &is_days))).collect();
    let srs: Vec<f64> = (0..total).filter(|&i| runs[i].0.n >= 30).map(|i| dser[i].sr).collect();
    let msr = srs.iter().sum::<f64>() / srs.len().max(1) as f64;
    let var_sr = srs.iter().map(|x| (x - msr).powi(2)).sum::<f64>() / (srs.len().max(2) - 1) as f64;
    let n_eff = {
        let mut cells: BTreeMap<(usize, usize), Vec<f64>> = BTreeMap::new();
        for (i, sp) in specs.iter().enumerate() {
            if runs[i].0.n == 0 {
                continue;
            }
            let fi = FILTERS.iter().position(|f| *f == sp.filter).unwrap();
            let e = cells.entry((sp.idea, fi)).or_insert_with(|| vec![0.0; is_days.len()]);
            for (k, v) in daily(&runs[i].1, &is_days).into_iter().enumerate() {
                e[k] += v;
            }
        }
        let ser: Vec<Vec<f64>> = cells.into_values().collect();
        let n = ser.len();
        let mut sum_c2 = 0.0;
        for a in 0..n {
            for b in 0..n {
                let c = if a == b { 1.0 } else { corr(&ser[a], &ser[b]) };
                sum_c2 += c * c;
            }
        }
        if sum_c2 > 0.0 { ((n * n) as f64 / sum_c2).round() as usize } else { n }
    };
    let n_trials_eff = n_eff + PRIOR_TRIALS;
    let bench = q22_core::stats::expected_max_sharpe(n_trials_eff, var_sr);
    let dsr: Vec<f64> = (0..total).map(|i| if runs[i].0.n >= 2 { q22_core::stats::deflated_sharpe(dser[i].sr, is_days.len(), n_trials_eff, var_sr, dser[i].skew, dser[i].kurt).0 } else { 0.0 }).collect();
    rep.log("statistician", format!("Luck correction in daily units: {} nominal trials behave like {} independent ones (correlation of the 624 idea×filter cells), + {} earlier = {}. Best-of-noise daily Sharpe: {:.4} (≈ {:.2} annualised).", total, n_eff, PRIOR_TRIALS, n_trials_eff, q22_core::stats::expected_max_sharpe(n_trials_eff, var_sr), q22_core::stats::expected_max_sharpe(n_trials_eff, var_sr) * 252f64.sqrt()), format!("Correction de chance en unités journalières : {} essais nominaux équivalent à {} essais indépendants (corrélation des 624 cellules idée×filtre), + {} antérieurs = {}. Meilleur Sharpe journalier du hasard : {:.4} (≈ {:.2} annualisé).", total, n_eff, PRIOR_TRIALS, n_trials_eff, q22_core::stats::expected_max_sharpe(n_trials_eff, var_sr), q22_core::stats::expected_max_sharpe(n_trials_eff, var_sr) * 252f64.sqrt()));
    for (i, (s, _)) in runs.iter().enumerate() {
        if alive(&gates[i]) {
            gates[i].insert("t3", s.t >= 3.0);
        }
    }
    funnel.push(json!({"gate": "t3", "passed": count(&gates)}));
    for i in 0..total {
        if alive(&gates[i]) {
            gates[i].insert("dsr", dsr[i] >= 0.95);
        }
    }
    let n_stat = count(&gates);
    funnel.push(json!({"gate": "dsr", "passed": n_stat}));
    agents.push(json!({"id": "statistician", "in": n_risk, "out": n_stat}));
    let best_t = runs.iter().filter(|r| r.0.n >= 150).map(|r| r.0.t).fold(f64::MIN, f64::max);
    rep.log("statistician", format!("With {} effective trials, pure luck alone produces a best daily Sharpe around {:.4}. Best t-stat in the grid: {:.2}. {} strategies clear t ≥ 3 and the Deflated Sharpe.", n_trials_eff, bench, best_t, n_stat), format!("Avec {} essais effectifs, la chance seule produit un meilleur Sharpe journalier autour de {:.4}. Meilleur t-stat de la grille : {:.2}. {} stratégies passent t ≥ 3 et le Sharpe dégonflé.", n_trials_eff, bench, best_t, n_stat));

    // 6. Devil's advocate
    rep.phase("devil", 0.74);
    let need_devil: Vec<usize> = (0..total).filter(|&i| alive(&gates[i])).collect();
    let env_es = if need_devil.is_empty() { None } else { Some(Env::new(p, ES, &ideas, &is_days)) };
    let sib_median = |i: usize| -> f64 {
        let s = &specs[i];
        let mut v: Vec<f64> = specs.iter().filter(|o| o.idea == s.idea && o.filter == s.filter).map(|o| runs[o.id].0.mean_r).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    let mut extra: BTreeMap<usize, (f64, f64, f64, f64)> = BTreeMap::new(); // costs2, es, plateau, years
    for &i in &need_devil {
        let c2: Vec<f64> = env.run(&specs[i], 2.0).iter().map(|x| x.1).collect();
        let es: Vec<f64> = env_es.as_ref().unwrap().run(&specs[i], 1.0).iter().map(|x| x.1).collect();
        let (yp, _) = years_positive(p, &runs[i].1);
        extra.insert(i, (stats(&c2).mean_r, stats(&es).mean_r, sib_median(i), yp));
    }
    for (g, test) in [("costs2", 0usize), ("es", 1), ("plateau", 2), ("years", 3)] {
        for &i in &need_devil {
            if alive(&gates[i]) {
                let e = extra[&i];
                let v = [e.0, e.1, e.2, e.3][test];
                gates[i].insert(g, if test == 3 { v >= 0.6 } else { v > 0.0 });
            }
        }
        funnel.push(json!({"gate": g, "passed": count(&gates)}));
    }
    let survivors: Vec<usize> = (0..total).filter(|&i| alive(&gates[i])).collect();
    agents.push(json!({"id": "devil", "in": n_stat, "out": survivors.len()}));
    rep.log("devil", format!("Stress-tested {} survivors: costs ×2, same rule on ES, neighbouring stops/targets, year by year. {} still standing.", need_devil.len(), survivors.len()), format!("{} survivants mis à l'épreuve : coûts ×2, même règle sur ES, stops/objectifs voisins, année par année. {} tiennent encore debout.", need_devil.len(), survivors.len()));

    // 7. Judge: ≤ 5 finalists, one per family, OOS once
    rep.phase("judge", 0.82);
    let mut order = survivors.clone();
    order.sort_by(|a, b| runs[*b].0.t.partial_cmp(&runs[*a].0.t).unwrap());
    let mut finalists = vec![];
    let mut used = std::collections::BTreeSet::new();
    for i in order {
        if finalists.len() == 5 {
            break;
        }
        if used.insert(ideas[specs[i].idea].family()) {
            finalists.push(i);
        }
    }
    let env_oos = if finalists.is_empty() { None } else { Some(Env::new(p, NQ, &ideas, &oos_days)) };
    let mut fin_json = vec![];
    let mut passers = vec![];
    let mut oos_rows: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
    for &i in &finalists {
        let rows = env_oos.as_ref().unwrap().run(&specs[i], 1.0);
        let r: Vec<f64> = rows.iter().map(|x| x.1).collect();
        let st = stats(&r);
        let pass = st.mean_r > 0.0 && st.t >= 2.33;
        gates[i].insert("oos", pass);
        if pass {
            passers.push(i);
        }
        let mut eq = vec![];
        let mut cum = 0.0;
        let mut by_day: BTreeMap<usize, f64> = BTreeMap::new();
        for (dd, r) in runs[i].1.iter().chain(rows.iter()) {
            *by_day.entry(*dd).or_default() += r;
        }
        for (dd, r) in by_day {
            cum += r;
            eq.push(json!({"time": p.days[dd].date.to_string(), "value": cum}));
        }
        let (_, years) = years_positive(p, &runs[i].1.iter().chain(rows.iter()).copied().collect::<Vec<_>>());
        rep.log("judge", format!("Unsealed OOS for « {} »: {} trades, {:+.3} R/trade, t {:.2} → {}.", spec_name(&ideas, &specs[i]), st.n, st.mean_r, st.t, if pass { "PASS" } else { "FAIL" }), format!("Données OOS ouvertes pour « {} » : {} trades, {:+.3} R/trade, t {:.2} → {}.", spec_name(&ideas, &specs[i]), st.n, st.mean_r, st.t, if pass { "VALIDÉE" } else { "ÉCHEC" }));
        fin_json.push(json!({"id": i, "name": spec_name(&ideas, &specs[i]), "is": runs[i].0, "oos": st, "oos_pass": pass, "years": years, "equity": eq, "split": oos_from.to_string()}));
        oos_rows.insert(i, rows);
    }
    funnel.push(json!({"gate": "oos", "passed": passers.len()}));
    agents.push(json!({"id": "judge", "in": survivors.len(), "out": passers.len()}));
    if finalists.is_empty() {
        rep.log("judge", "No finalist: the sealed 2019–2026 data was not opened.".into(), "Aucun finaliste : les données scellées 2019–2026 n'ont pas été ouvertes.".into());
    }

    // 8. Portfolio
    rep.phase("portfolio", 0.92);
    let portfolio = if passers.is_empty() {
        rep.log("portfolio", "Nothing to combine. Verdict: no edge survived every gate — an honest result, not a bug.".into(), "Rien à combiner. Verdict : aucun avantage n'a survécu à tous les filtres — un résultat honnête, pas un bug.".into());
        Value::Null
    } else {
        let mut daily: BTreeMap<usize, f64> = oos_days.iter().map(|&d| (d, 0.0)).collect();
        for i in &passers {
            for (d, r) in &oos_rows[i] {
                *daily.entry(*d).or_default() += r;
            }
        }
        let series: Vec<(usize, f64)> = daily.into_iter().collect();
        let trades: Vec<f64> = passers.iter().flat_map(|i| oos_rows[i].iter().map(|x| x.1)).collect();
        let mut st = stats(&trades);
        let dr: Vec<f64> = series.iter().map(|x| x.1).collect();
        st.maxdd_r = stats(&dr).maxdd_r;
        let usd = 250.0;
        let mut cum = 0.0;
        let eq: Vec<Value> = series
            .iter()
            .map(|(d, r)| {
                cum += r;
                json!({"time": p.days[*d].date.to_string(), "value": cum})
            })
            .collect();
        // LucidFlex 50K: +$3,000 target, $2,000 EOD trailing drawdown that stops at start + $100
        let (mut att, mut pass, mut fail) = (0usize, 0usize, 0usize);
        let off = (seed % 5) as usize;
        for s in (off..series.len()).step_by(5) {
            att += 1;
            let (mut bal, mut peak) = (0.0f64, 0.0f64);
            for (_, r) in &series[s..] {
                bal += r * usd;
                if bal >= 3000.0 {
                    pass += 1;
                    break;
                }
                peak = peak.max(bal);
                let floor = (peak - 2000.0).min(100.0);
                if bal <= floor {
                    fail += 1;
                    break;
                }
            }
        }
        let open = att - pass - fail;
        let pr = pass as f64 / att.max(1) as f64;
        rep.log("portfolio", format!("{} strateg{} combined at $250 per R. OOS: {:+.1} R total, max drawdown {:.1} R. LucidFlex 50K: {:.0}% of {} evaluations passed, {:.0}% failed.", passers.len(), if passers.len() == 1 { "y" } else { "ies" }, st.total_r, st.maxdd_r, pr * 100.0, att, 100.0 * fail as f64 / att.max(1) as f64), format!("{} stratégie(s) combinée(s) à 250 $ par R. OOS : {:+.1} R au total, drawdown max {:.1} R. LucidFlex 50K : {:.0} % de {} évaluations réussies, {:.0} % échouées.", passers.len(), st.total_r, st.maxdd_r, pr * 100.0, att, 100.0 * fail as f64 / att.max(1) as f64));
        json!({"members": passers, "oos": st, "usd_per_r": usd, "equity": eq, "prop": {"firm": "LucidFlex 50K", "attempts": att, "pass_rate": pr, "fail_rate": fail as f64 / att.max(1) as f64, "unfinished": open, "pass_rate_resolved": pass as f64 / (pass + fail).max(1) as f64}})
    };
    agents.push(json!({"id": "portfolio", "in": passers.len(), "out": passers.len()}));

    // 8b. Portfolio manager v2 (Addendum H): several strategies at once, selected on IS only
    rep.phase("portfolio", 0.95);
    let portfolio_v2 = portfolio_v2(p, &ideas, &specs, &runs, &is_days, &oos_days, seed, rep);

    // leaderboard: top 300 by IS t
    let stage = |g: &BTreeMap<&str, bool>| -> &'static str {
        let failed = GATES.iter().find(|k| g.get(*k) == Some(&false));
        match failed.copied() {
            Some("trades") => "builder",
            Some("positive") | Some("drawdown") => "backtester",
            Some("t3") | Some("dsr") => "risk",
            Some("costs2") | Some("es") | Some("plateau") | Some("years") => "statistician",
            Some("oos") => "devil",
            _ if g.get("oos") == Some(&true) => "portfolio",
            _ if g.contains_key("years") => "devil",
            _ => "builder",
        }
    };
    let mut lb: Vec<usize> = (0..total).filter(|&i| runs[i].0.n >= 30).collect();
    lb.sort_by(|a, b| runs[*b].0.t.partial_cmp(&runs[*a].0.t).unwrap());
    let strategies: Vec<Value> = lb
        .iter()
        .take(300)
        .map(|&i| {
            let s = &specs[i];
            let st = &runs[i].0;
            let e = extra.get(&i);
            let span = (is_to - is_from).num_days() as f64 / 365.25;
            json!({
                "id": i, "name": spec_name(&ideas, s), "family": ideas[s.idea].family(), "entry": ideas[s.idea].name(),
                "filter": s.filter, "stop": format!("{:.2}ATR", s.stop), "target": target_name(s.target),
                "n": st.n, "per_year": st.n as f64 / span, "mean_r": st.mean_r, "t": st.t, "win": st.win, "sr": st.sr, "dsr": dsr[i],
                "years_pos": years_positive(p, &runs[i].1).0, "costs2_r": e.map(|e| e.0), "es_r": e.map(|e| e.1), "plateau_r": Some(sib_median(i)),
                "maxdd_r": st.maxdd_r, "gates": gates[i], "stage": stage(&gates[i])
            })
        })
        .collect();
    rep.phase("portfolio", 1.0);
    let verdict = if passers.is_empty() { "no_edge" } else { "edge_found" };
    rep.log("portfolio", format!("Done in {:.1} s. {} tested, {} killed, {} passed.", t0.elapsed().as_secs_f64(), total, total - passers.len(), passers.len()), format!("Terminé en {:.1} s. {} testées, {} éliminées, {} validées.", t0.elapsed().as_secs_f64(), total, total - passers.len(), passers.len()));
    json!({
        "cost": cost, "seed": seed,
        "is": {"from": is_from.to_string(), "to": is_to.to_string(), "days": is_days.len()},
        "oos": {"from": oos_from.to_string(), "to": oos_to.to_string(), "days": oos_days.len()},
        "n_strategies": total, "n_trials": n_trials, "n_trials_effective": n_trials_eff, "dsr_benchmark_sr": bench, "dsr_units": "daily", "atr_now_nq": atr_now,
        "agents": agents, "funnel": funnel, "strategies": strategies, "finalists": fin_json,
        "portfolio": portfolio, "portfolio_v2": portfolio_v2, "verdict": verdict, "elapsed_s": t0.elapsed().as_secs_f64()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_registered_size() {
        let ideas = scout();
        assert_eq!(ideas.len(), 78);
        assert_eq!(build(&ideas).len(), 5616);
        let fams: std::collections::BTreeSet<&str> = ideas.iter().map(|i| i.family()).collect();
        assert_eq!(fams.len(), 27);
    }

    #[test]
    fn stats_drawdown() {
        let s = stats(&[1.0, -2.0, -1.0, 3.0]);
        assert_eq!(s.maxdd_r, 3.0);
        assert_eq!(s.total_r, 1.0);
    }
}

/// Addendum G: evaluate given spec ids once on OOS (NQ, and the same rule on ES), plus IS for
/// reference. Returns one JSON object per id.
pub fn confirm(p: &Pair, ids: &[usize]) -> Vec<Value> {
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let is_days = p.usable_days(d(2010, 6, 7), d(2018, 12, 31));
    let oos_days = p.usable_days(d(2019, 1, 2), d(2026, 7, 9));
    let ideas = scout();
    let specs = build(&ideas);
    let envs = [Env::new(p, NQ, &ideas, &is_days), Env::new(p, NQ, &ideas, &oos_days), Env::new(p, ES, &ideas, &oos_days)];
    ids.iter()
        .filter(|&&i| i < specs.len())
        .map(|&i| {
            let r: Vec<Vec<(usize, f64)>> = envs.iter().map(|e| e.run(&specs[i], 1.0)).collect();
            let st: Vec<Stats> = r.iter().map(|rows| stats(&rows.iter().map(|x| x.1).collect::<Vec<_>>())).collect();
            let (_, years) = years_positive(p, &r[1]);
            json!({"id": i, "name": spec_name(&ideas, &specs[i]), "is": st[0], "oos": st[1], "oos_es": st[2], "oos_years": years})
        })
        .collect()
}

/// Daily R series on `days` (0 on days without a trade).
fn daily(rows: &[(usize, f64)], days: &[usize]) -> Vec<f64> {
    let mut m: BTreeMap<usize, f64> = BTreeMap::new();
    for (d, r) in rows {
        *m.entry(*d).or_default() += r;
    }
    days.iter().map(|d| m.get(d).copied().unwrap_or(0.0)).collect()
}

fn corr(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
    let (mut c, mut va, mut vb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        c += (x - ma) * (y - mb);
        va += (x - ma).powi(2);
        vb += (y - mb).powi(2);
    }
    if va > 0.0 && vb > 0.0 { c / (va * vb).sqrt() } else { 0.0 }
}

/// Dollar-P&L statistics of a daily series.
fn dollar_stats(p: &Pair, days: &[usize], usd: &[f64]) -> Value {
    let n = usd.len().max(1) as f64;
    let m = usd.iter().sum::<f64>() / n;
    let sd = (usd.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt();
    let (mut eq, mut peak, mut dd) = (0.0f64, 0.0f64, 0.0f64);
    let mut curve = vec![];
    let mut years: BTreeMap<i32, f64> = BTreeMap::new();
    for (d, x) in days.iter().zip(usd) {
        eq += x;
        peak = peak.max(eq);
        dd = dd.max(peak - eq);
        *years.entry(p.days[*d].date.year()).or_default() += x;
        curve.push(json!({"time": p.days[*d].date.to_string(), "value": eq}));
    }
    let losing = years.values().filter(|v| **v < 0.0).count();
    json!({
        "days": usd.len(), "total_usd": eq, "mean_day_usd": m, "t": if sd > 0.0 { m / (sd / n.sqrt()) } else { 0.0 },
        "sharpe_annual": if sd > 0.0 { m / sd * 252f64.sqrt() } else { 0.0 }, "maxdd_usd": dd,
        "years": years.iter().map(|(y, v)| json!({"year": y, "usd": v})).collect::<Vec<_>>(), "losing_years": losing, "equity": curve
    })
}

/// LucidFlex 50K rolling starts every 5 sessions: +$3,000 target, $2,000 EOD trailing that stops
/// at start + $100.
fn lucid(usd: &[f64], seed: u64) -> Value {
    let (mut att, mut pass, mut fail, mut days_to_pass) = (0usize, 0usize, 0usize, vec![]);
    for s in ((seed % 5) as usize..usd.len()).step_by(5) {
        att += 1;
        let (mut bal, mut peak) = (0.0f64, 0.0f64);
        for (k, x) in usd[s..].iter().enumerate() {
            bal += x;
            if bal >= 3000.0 {
                pass += 1;
                days_to_pass.push(k + 1);
                break;
            }
            peak = peak.max(bal);
            if bal <= (peak - 2000.0).min(100.0) {
                fail += 1;
                break;
            }
        }
    }
    days_to_pass.sort_unstable();
    json!({"firm": "LucidFlex 50K", "attempts": att, "passed": pass, "failed": fail, "unfinished": att - pass - fail,
           "pass_rate_resolved": pass as f64 / (pass + fail).max(1) as f64, "median_days_to_pass": days_to_pass.get(days_to_pass.len() / 2)})
}

#[allow(clippy::too_many_arguments)]
fn portfolio_v2(p: &Pair, ideas: &[Idea], specs: &[Spec], runs: &[(Stats, Vec<(usize, f64)>)], is_days: &[usize], oos_days: &[usize], seed: u64, rep: &dyn Reporter) -> Value {
    // 1. candidates (IS only)
    let pre: Vec<usize> = (0..specs.len()).filter(|&i| runs[i].0.n >= 100 && runs[i].0.mean_r > 0.0 && runs[i].0.t >= 2.5).collect();
    let env_es = Env::new(p, ES, ideas, is_days);
    let sib = |i: usize| -> f64 {
        let s = &specs[i];
        let mut v: Vec<f64> = specs.iter().filter(|o| o.idea == s.idea && o.filter == s.filter).map(|o| runs[o.id].0.mean_r).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[v.len() / 2]
    };
    let mut cands: Vec<usize> = pre
        .into_iter()
        .filter(|&i| {
            let es = stats(&env_es.run(&specs[i], 1.0).iter().map(|x| x.1).collect::<Vec<_>>());
            es.mean_r > 0.0 && sib(i) > 0.0 && years_positive(p, &runs[i].1).0 >= 0.7
        })
        .collect();
    cands.sort_by(|a, b| runs[*b].0.t.partial_cmp(&runs[*a].0.t).unwrap());
    // 2. greedy diversification
    let mut chosen: Vec<usize> = vec![];
    let mut series: Vec<Vec<f64>> = vec![];
    let mut fams = std::collections::BTreeSet::new();
    for &i in &cands {
        if chosen.len() == 8 {
            break;
        }
        let f = ideas[specs[i].idea].family();
        if fams.contains(f) {
            continue;
        }
        let s = daily(&runs[i].1, is_days);
        if series.iter().all(|o| corr(o, &s) <= 0.30) {
            fams.insert(f);
            chosen.push(i);
            series.push(s);
        }
    }
    rep.log("portfolio", format!("Portfolio v2: {} candidates pass the component gates (IS t ≥ 2.5, ES > 0, neighbours > 0, ≥ 70% winning years); {} diversified components chosen (one per family, correlation ≤ 0.30).", cands.len(), chosen.len()), format!("Portefeuille v2 : {} candidates passent les filtres de composante (t IS ≥ 2,5, ES > 0, voisins > 0, ≥ 70 % d'années gagnantes) ; {} composantes diversifiées retenues (une par famille, corrélation ≤ 0,30).", cands.len(), chosen.len()));
    if chosen.is_empty() {
        return Value::Null;
    }
    // 3. weights: inverse IS daily vol, scaled to a $1,500 IS max drawdown
    let vol = |v: &[f64]| {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt().max(1e-9)
    };
    let w: Vec<f64> = series.iter().map(|s| 1.0 / vol(s)).collect();
    let combine = |ser: &[Vec<f64>]| -> Vec<f64> { (0..ser[0].len()).map(|k| ser.iter().zip(&w).map(|(s, wi)| s[k] * wi).sum()).collect() };
    let is_port = combine(&series);
    let mut eq = 0.0f64;
    let mut peak = 0.0f64;
    let mut dd = 0.0f64;
    for x in &is_port {
        eq += x;
        peak = peak.max(eq);
        dd = dd.max(peak - eq);
    }
    let k = if dd > 0.0 { 1500.0 / dd } else { 1.0 };
    let is_usd: Vec<f64> = is_port.iter().map(|x| x * k).collect();
    // 4. OOS once, frozen weights
    let env_oos = Env::new(p, NQ, ideas, oos_days);
    let oos_series: Vec<Vec<f64>> = chosen.iter().map(|&i| daily(&env_oos.run(&specs[i], 1.0), oos_days)).collect();
    let oos_usd: Vec<f64> = combine(&oos_series).iter().map(|x| x * k).collect();
    let is_s = dollar_stats(p, is_days, &is_usd);
    let oos_s = dollar_stats(p, oos_days, &oos_usd);
    let pass = oos_s["mean_day_usd"].as_f64().unwrap_or(0.0) > 0.0 && oos_s["t"].as_f64().unwrap_or(0.0) >= 2.0 && oos_s["maxdd_usd"].as_f64().unwrap_or(1e9) <= 2000.0;
    let comps: Vec<Value> = chosen
        .iter()
        .enumerate()
        .map(|(j, &i)| {
            let o: Vec<f64> = env_oos.run(&specs[i], 1.0).iter().map(|x| x.1).collect();
            json!({"id": i, "name": spec_name(ideas, &specs[i]), "family": ideas[specs[i].idea].family(), "usd_per_r": w[j] * k, "is": runs[i].0, "oos": stats(&o)})
        })
        .collect();
    let mut corrs = vec![];
    for a in 0..series.len() {
        for b in (a + 1)..series.len() {
            corrs.push(corr(&oos_series[a], &oos_series[b]));
        }
    }
    let avg_corr_oos = if corrs.is_empty() { 0.0 } else { corrs.iter().sum::<f64>() / corrs.len() as f64 };
    rep.log("portfolio", format!("Portfolio v2 OOS 2019–26 (weights frozen on IS): {:+.0} $ total, Sharpe {:.2}/yr, t {:.2}, max DD {:.0} $, losing years {} of {} → {}.", oos_s["total_usd"].as_f64().unwrap_or(0.0), oos_s["sharpe_annual"].as_f64().unwrap_or(0.0), oos_s["t"].as_f64().unwrap_or(0.0), oos_s["maxdd_usd"].as_f64().unwrap_or(0.0), oos_s["losing_years"], oos_s["years"].as_array().map_or(0, |a| a.len()), if pass { "PASS" } else { "FAIL" }), format!("Portefeuille v2 hors échantillon 2019–26 (poids figés sur l'IS) : {:+.0} $ au total, Sharpe {:.2}/an, t {:.2}, DD max {:.0} $, années perdantes {} sur {} → {}.", oos_s["total_usd"].as_f64().unwrap_or(0.0), oos_s["sharpe_annual"].as_f64().unwrap_or(0.0), oos_s["t"].as_f64().unwrap_or(0.0), oos_s["maxdd_usd"].as_f64().unwrap_or(0.0), oos_s["losing_years"], oos_s["years"].as_array().map_or(0, |a| a.len()), if pass { "VALIDÉ" } else { "ÉCHEC" }));
    json!({"candidates": cands.len(), "components": comps, "scale_usd_per_unit": k, "is": is_s, "oos": oos_s, "oos_avg_corr": avg_corr_oos, "prop_oos": lucid(&oos_usd, seed), "pass": pass})
}

/// Reporting only (Addendum H): how often the rule-based NFP days show an 08:30 NQ spike
/// (1-minute range ≥ 3× the prior 30-minute mean), against other Fridays.
pub fn calendar_check(p: &Pair) -> Value {
    let ev = events(p);
    let spike = |d: usize| -> Option<bool> {
        let i = p.at_minute(d, 870)?;
        if p.sm[i] != 870 {
            return None;
        }
        let (a, b) = range(p, d, 840, 870);
        if b < a + 20 {
            return None;
        }
        let m = p.px[0][a..b].iter().map(|x| x.h - x.l).sum::<f64>() / (b - a) as f64;
        Some(p.px[0][i].h - p.px[0][i].l >= 3.0 * m)
    };
    let (mut nfp_n, mut nfp_s, mut fri_n, mut fri_s) = (0, 0, 0, 0);
    let mut misses = vec![];
    for d in 0..p.days.len() {
        let Some(s) = spike(d) else { continue };
        if ev.nfp[d] {
            nfp_n += 1;
            nfp_s += s as usize;
            if !s {
                misses.push(p.days[d].date.to_string());
            }
        } else if p.days[d].date.weekday() == chrono::Weekday::Fri {
            fri_n += 1;
            fri_s += s as usize;
        }
    }
    json!({"fomc_days": ev.fomc_days, "nfp_days": ev.nfp.iter().filter(|x| **x).count(), "nfp_spike_share": nfp_s as f64 / nfp_n.max(1) as f64, "other_friday_spike_share": fri_s as f64 / fri_n.max(1) as f64, "nfp_without_spike": misses})
}
