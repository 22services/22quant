//! Addendum AA: the long-only Donchian ensemble of Zarattini, Pagani & Barbon (2025, SFI RP 25-80) on
//! every USDT pair Binance ever listed, held as perpetuals (funding paid), through the rules of a
//! crypto prop firm with a static drawdown and no time limit.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{json, Value};

pub const LOOKBACKS: [usize; 9] = [5, 10, 20, 30, 60, 90, 150, 250, 360];
/// The exchanges' default rate, 0.01% per 8 hours, when a coin has no perpetual yet.
pub const DEFAULT_FUNDING: f64 = 0.0003;
/// First month whose universe requires a listed perpetual: the funding archive starts in 2020-01.
const PERP_FROM: (i32, u32, u32) = (2020, 1, 31);

pub fn day0() -> NaiveDate {
    NaiveDate::from_ymd_opt(2017, 8, 17).unwrap()
}
pub fn idx(d: NaiveDate) -> usize {
    (d - day0()).num_days().max(0) as usize
}
pub fn date(i: usize) -> NaiveDate {
    day0() + Duration::days(i as i64)
}

/// Stablecoins, fiat, wrapped or staked coins, gold tokens and leveraged tokens are not coins.
pub fn excluded(base: &str, all: &HashSet<String>) -> bool {
    const NOT_COINS: &[&str] = &[
        "USDC", "BUSD", "TUSD", "PAX", "USDP", "USDS", "USDSB", "DAI", "FDUSD", "UST", "USTC", "SUSD", "XUSD", "USD1", "USDE", "BFUSD", "PYUSD", "RLUSD", "USDD", "FRAX", "GUSD", "LUSD", "VAI", "U", "KRWQ", "EURI", "AEUR", "EUR", "GBP", "AUD", "TRY", "BRL",
        "RUB", "UAH", "NGN", "ZAR", "BIDR", "IDRT", "BVND", "BKRW", "WBTC", "WBETH", "BETH", "BNSOL", "BBTC", "STETH", "WSTETH", "CBBTC", "PAXG", "XAUT",
    ];
    NOT_COINS.contains(&base) || ["UP", "DOWN", "BULL", "BEAR"].iter().any(|s| base.strip_suffix(s).is_some_and(|p| p.is_empty() || all.contains(p)))
}

pub struct Coin {
    pub base: String,
    /// closes, forward-filled over gaps of up to three days; NaN without data
    pub c: Vec<f64>,
    pub l: Vec<f64>,
    /// days of uninterrupted history at this close (0 = no data)
    pub age: Vec<u32>,
    /// how many of the nine models are long after this close
    pub on: Vec<u8>,
    /// annualised volatility of the last 90 daily returns
    pub vol: Vec<f64>,
    /// 30-day median dollar volume and median absolute daily move
    pub qv30: Vec<f64>,
    pub move30: Vec<f64>,
    /// the day's funding (sum of its rates); NaN without a perpetual
    pub fund: Vec<f64>,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

/// How many of the nine Donchian models are long after each close. On negated prices: how many of the
/// exact mirror images are short.
pub fn ensemble(c: &[f64], age: &[u32]) -> Vec<u8> {
    let mut on = vec![0u8; c.len()];
    let (mut long, mut stop) = ([false; 9], [0.0f64; 9]);
    for t in 0..c.len() {
        let a = age[t] as usize;
        if a <= 1 {
            long = [false; 9];
        }
        if a == 0 {
            continue;
        }
        for (m, &n) in LOOKBACKS.iter().enumerate() {
            if a < n {
                continue;
            }
            let (up, dn) = c[t + 1 - n..=t].iter().fold((f64::MIN, f64::MAX), |(u, d), &x| (u.max(x), d.min(x)));
            let mid = 0.5 * (up + dn);
            if long[m] {
                if c[t] <= stop[m] {
                    long[m] = false;
                } else {
                    stop[m] = stop[m].max(mid); // the stop in force tomorrow
                }
            } else if c[t] >= up && up > dn {
                (long[m], stop[m]) = (true, mid);
            }
        }
        on[t] = long.iter().filter(|x| **x).count() as u8;
    }
    on
}

impl Coin {
    /// rows: (day index, close, low, dollar volume), ascending.
    pub fn new(base: &str, rows: &[(usize, f64, f64, f64)], nd: usize) -> Coin {
        let (mut c, mut l, mut qv, mut age) = (vec![f64::NAN; nd], vec![f64::NAN; nd], vec![0.0; nd], vec![0u32; nd]);
        let mut prev: Option<(usize, f64)> = None;
        for &(t, close, low, v) in rows.iter().filter(|r| r.0 < nd && r.1 > 0.0) {
            let mut before = 0;
            if let Some((p, pc)) = prev {
                let (gap, ratio) = (t - p - 1, close / pc);
                if gap == 0 || (gap <= 3 && ratio < 3.0 && ratio > 1.0 / 3.0) {
                    for k in p + 1..t {
                        (c[k], l[k], age[k]) = (pc, pc, age[k - 1] + 1);
                    }
                    before = age[t - 1];
                }
            }
            (c[t], l[t], qv[t], age[t]) = (close, low.min(close), v, before + 1);
            prev = Some((t, close));
        }
        let (mut on, mut vol, mut qv30, mut move30) = (vec![0u8; nd], vec![f64::NAN; nd], vec![0.0; nd], vec![0.0; nd]);
        on.copy_from_slice(&ensemble(&c, &age));
        for t in 0..nd {
            let a = age[t] as usize;
            let ret = |k: usize| c[k] / c[k - 1] - 1.0;
            if a >= 91 {
                let r: Vec<f64> = (t - 89..=t).map(ret).collect();
                let m = r.iter().sum::<f64>() / 90.0;
                vol[t] = (r.iter().map(|x| (x - m).powi(2)).sum::<f64>() / 89.0 * 365.0).sqrt();
            }
            if a >= 31 {
                qv30[t] = median(&mut qv[t - 29..=t].to_vec());
                move30[t] = median(&mut (t - 29..=t).map(|k| ret(k).abs()).collect::<Vec<_>>());
            }
        }
        Coin { base: base.into(), c, l, age, on, vol, qv30, move30, fund: vec![f64::NAN; nd] }
    }

    pub fn has_perp(&self, t: usize) -> bool {
        self.fund[t.saturating_sub(40)..=t].iter().any(|x| x.is_finite())
    }

    /// Weight of the nine-model ensemble with all of a unit of capital on this coin.
    pub fn weight(&self, t: usize) -> f64 {
        if self.vol[t] > 0.0 { (0.25 / self.vol[t]).min(2.0) * self.on[t] as f64 / 9.0 } else { 0.0 }
    }
}

/// `sym,base,date,open,high,low,close,quote_volume` → coins, exclusions removed.
pub fn load(path: &Path, last: NaiveDate) -> Result<Vec<Coin>> {
    let s = std::fs::read_to_string(path).with_context(|| format!("{} (run `q22 fetch-crypto-daily`)", path.display()))?;
    let nd = idx(last) + 1;
    let mut rows: BTreeMap<String, Vec<(usize, f64, f64, f64)>> = BTreeMap::new();
    for line in s.lines().skip(1) {
        let p: Vec<&str> = line.split(',').collect();
        let bad = || anyhow!("bad row {line}");
        let d: NaiveDate = p.get(2).ok_or_else(bad)?.parse()?;
        rows.entry(p[1].to_string()).or_default().push((idx(d), p.get(6).ok_or_else(bad)?.parse()?, p[5].parse()?, p.get(7).ok_or_else(bad)?.parse()?));
    }
    let all: HashSet<String> = rows.keys().cloned().collect();
    let mut todo: Vec<(String, Vec<_>)> = rows.into_iter().filter(|(b, _)| !excluded(b, &all)).collect();
    todo.iter_mut().for_each(|x| x.1.sort_by_key(|r| r.0));
    let chunk = todo.len().div_ceil(4).max(1);
    Ok(std::thread::scope(|s| {
        let h: Vec<_> = todo.chunks(chunk).map(|c| s.spawn(move || c.iter().map(|(b, r)| Coin::new(b, r, nd)).collect::<Vec<_>>())).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    }))
}

/// `base,date,rate` (the day's sum).
pub fn load_funding(path: &Path, coins: &mut [Coin]) -> Result<usize> {
    let at: HashMap<String, usize> = coins.iter().enumerate().map(|(i, c)| (c.base.clone(), i)).collect();
    let mut n = 0;
    for line in std::fs::read_to_string(path).with_context(|| path.display().to_string())?.lines().skip(1) {
        let p: Vec<&str> = line.split(',').collect();
        if let (Some(&i), Ok(d), Ok(r)) = (at.get(p[0]), p[1].parse::<NaiveDate>(), p[2].parse::<f64>()) {
            if let Some(x) = coins[i].fund.get_mut(idx(d)) {
                *x = r;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// The `top` coins by 30-day median dollar volume that qualify at the close of day `t`.
pub fn pick(coins: &[Coin], t: usize, top: usize, need_perp: bool) -> Vec<usize> {
    let mut v: Vec<(f64, usize)> =
        coins.iter().enumerate().filter(|(_, x)| x.age[t] >= 365 && x.qv30[t] >= 2e6 && x.move30[t] >= 0.005 && (!need_perp || x.has_perp(t))).map(|(i, x)| (x.qv30[t], i)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().take(top).map(|x| x.1).collect()
}

pub fn month_end(t: usize) -> bool {
    date(t + 1).month() != date(t).month()
}

#[derive(Clone, Copy, Debug)]
pub enum Book {
    One(usize),
    Top(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    pub book: Book,
    /// multiple of the paper's weights
    pub k: f64,
    /// ceiling on the sum of positions, in units of the initial balance
    pub cap: f64,
    /// per trade, as a fraction of what is traded
    pub cost: f64,
    /// extra days between signal and trade
    pub delay: usize,
    pub funding: bool,
}

/// One day of the book, as fractions of the initial balance.
#[derive(Clone, Copy, Debug)]
pub struct Day {
    pub date: NaiveDate,
    pub net: f64,
    /// open result if every coin had hit its low at the same moment
    pub worst: f64,
    /// largest fall from the day's high (start included); the same as `-worst` where only daily bars are known
    pub drop: f64,
    /// positions after the close
    pub gross: f64,
    pub coins: u32,
    pub fund: f64,
    pub cost: f64,
}

pub fn run(coins: &[Coin], cfg: &Cfg, from: NaiveDate, to: NaiveDate) -> Vec<Day> {
    let (from, to) = (idx(from), idx(to));
    let perp_from = idx(NaiveDate::from_ymd_opt(PERP_FROM.0, PERP_FROM.1, PERP_FROM.2).unwrap());
    let mut val = vec![0.0f64; coins.len()];
    let mut was_on = vec![0u8; coins.len()];
    let mut uni: Vec<usize> = vec![];
    let mut n_uni = 1.0;
    let mut out = Vec::with_capacity(to - from + 1);
    let mut setup_cost = 0.0;
    for t in from - 1..=to {
        let (mut gain, mut fund, mut worst, mut cost) = (0.0, 0.0, 0.0, 0.0);
        if t >= from {
            for (i, v) in val.iter_mut().enumerate().filter(|(_, v)| **v != 0.0) {
                let x = &coins[i];
                if x.age[t] <= 1 {
                    // stopped trading: out at the last price seen
                    cost += cfg.cost * *v;
                    *v = 0.0;
                    was_on[i] = 0;
                    continue;
                }
                let r = x.c[t] / x.c[t - 1] - 1.0;
                gain += *v * r;
                worst += *v * (x.l[t] / x.c[t - 1] - 1.0);
                if cfg.funding {
                    fund += *v * if x.fund[t].is_finite() { x.fund[t] } else { DEFAULT_FUNDING };
                }
                *v *= 1.0 + r;
            }
        }
        match cfg.book {
            Book::One(i) => uni = vec![i],
            Book::Top(top) => {
                if t + 1 == from || month_end(t) {
                    uni = pick(coins, t, top, t >= perp_from);
                    n_uni = uni.len().max(1) as f64;
                } else {
                    uni.retain(|&i| coins[i].qv30[t] >= 1e6 && coins[i].move30[t] >= 0.005);
                }
            }
        }
        let s = t - cfg.delay;
        let mut target = vec![0.0f64; coins.len()];
        for &i in &uni {
            if coins[i].age[t] > 1 {
                target[i] = cfg.k * coins[i].weight(s) / n_uni;
            }
        }
        let scale = (cfg.cap / target.iter().sum::<f64>().max(1e-12)).min(1.0);
        for i in 0..coins.len() {
            let (tg, v) = (target[i] * scale, val[i]);
            if tg == 0.0 && v == 0.0 {
                continue;
            }
            let on = coins[i].on[s];
            // signal changes at once; volatility and drift only beyond 20% of the target
            if tg == 0.0 || v == 0.0 || on != was_on[i] || (v - tg).abs() > 0.2 * tg {
                cost += cfg.cost * (tg - v).abs();
                val[i] = tg;
            }
            was_on[i] = if tg == 0.0 { 0 } else { on };
        }
        let gross: f64 = val.iter().sum();
        if gross > cfg.cap * 1.000001 {
            cost += cfg.cost * (gross - cfg.cap);
            val.iter_mut().for_each(|v| *v *= cfg.cap / gross);
        }
        if t < from {
            setup_cost = cost;
            continue;
        }
        cost += std::mem::take(&mut setup_cost);
        out.push(Day { date: date(t), net: gain - fund - cost, worst: worst.min(0.0) - fund.max(0.0), drop: fund.max(0.0) - worst.min(0.0), gross: gross.min(cfg.cap), coins: val.iter().filter(|v| **v > 0.0).count() as u32, fund, cost });
    }
    out
}

/// Annual figures of a daily series; `mdd` on the running sum, `cagr` and `mdd_comp` compounded.
pub fn stats(v: &[Day]) -> Value {
    if v.len() < 2 {
        return json!({"days": v.len()});
    }
    let n = v.len() as f64;
    let m = v.iter().map(|d| d.net).sum::<f64>() / n;
    let sd = (v.iter().map(|d| (d.net - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let (mut e, mut pk, mut dd, mut w, mut wpk, mut wdd) = (0.0f64, 0.0f64, 0.0f64, 1.0f64, 1.0f64, 0.0f64);
    for d in v {
        e += d.net;
        pk = pk.max(e);
        dd = dd.max(pk - e);
        w *= 1.0 + d.net;
        wpk = wpk.max(w);
        wdd = wdd.max(1.0 - w / wpk);
    }
    let year = |f: &dyn Fn(&Day) -> f64| v.iter().map(f).sum::<f64>() / n * 365.0;
    json!({
        "days": v.len(), "mean_year": m * 365.0, "vol_year": sd * 365f64.sqrt(), "sharpe": m / sd * 365f64.sqrt(), "t": m / sd * n.sqrt(),
        "mdd": dd, "mdd_comp": wdd, "cagr": w.powf(365.0 / n) - 1.0, "worst_day": v.iter().map(|d| d.net).fold(0.0, f64::min), "worst_open": v.iter().map(|d| d.worst).fold(0.0, f64::min),
        "gross": v.iter().map(|d| d.gross).sum::<f64>() / n, "coins": v.iter().map(|d| d.coins as f64).sum::<f64>() / n, "funding_year": year(&|d| d.fund), "cost_year": year(&|d| d.cost),
    })
}

#[derive(Clone, Copy, Debug)]
pub struct Firm {
    pub size: f64,
    pub fee: f64,
    /// the fee comes back with the first payout
    pub refund: bool,
    pub stages: u8,
    pub target: [f64; 2],
    pub max_loss: f64,
    pub trailing: bool,
    pub daily: f64,
    /// the daily limit follows the day's high instead of its start
    pub daily_from_high: bool,
    /// sensitivity: nothing is ever paid after the first payout
    pub one_payout: bool,
    /// a day's profit above this share of the target does not count towards it
    pub day_share: f64,
    pub min_days: u32,
    pub split: f64,
    pub pay_cap: f64,
    pub pay_min: f64,
    /// trading cost for closing and reopening the book
    pub cost: f64,
}

/// HyroTrader Two-Step $100K, rules as read on 2026-12-27 (sources in Addendum AA).
pub const HYRO_2STEP_100K: Firm =
    Firm { size: 100_000.0, fee: 579.0, refund: true, stages: 2, target: [0.10, 0.05], max_loss: 0.10, trailing: false, daily: 0.05, daily_from_high: false, one_payout: false, day_share: 0.40, min_days: 4, split: 0.80, pay_cap: 0.05, pay_min: 0.01, cost: 0.001 };

#[derive(Clone, Copy, Debug, Default)]
pub struct Attempt {
    pub pass1: Option<u32>,
    pub funded: Option<u32>,
    pub first_pay: Option<u32>,
    pub payouts: u32,
    /// received after the split, refund included, $
    pub paid: f64,
    /// (day, stage 0/1/2)
    pub failed: Option<(u32, u8)>,
}

/// One evaluation, from the first day given to its breach or to the end of the days given.
pub fn attempt<'a>(days: impl Iterator<Item = &'a Day>, f: &Firm) -> Attempt {
    // four trades of 5% of the balance, in and out, make the qualifying days of a phase
    let qualify = 4.0 * 0.05 * 2.0 * f.cost;
    let mut a = Attempt::default();
    let (mut stage, mut e, mut counted, mut traded, mut idle, mut peak, mut since) = (0u8, -qualify, -qualify, 0u32, 0u32, 0.0f64, 0u32);
    for (n, d) in days.enumerate() {
        let n = n as u32 + 1;
        if idle > 0 {
            idle -= 1;
            continue;
        }
        let floor = if f.trailing { peak - f.max_loss } else { -f.max_loss };
        let low = d.worst.min(d.net);
        if low <= -f.daily || (f.daily_from_high && d.drop >= f.daily) || e + low <= floor {
            a.failed = Some((n, stage));
            break;
        }
        e += d.net;
        peak = peak.max(e);
        traded += 1;
        let reopen = 2.0 * f.cost * d.gross;
        if stage < f.stages {
            let target = f.target[stage as usize];
            counted += d.net.min(f.day_share * target);
            if counted >= target && traded >= f.min_days {
                stage += 1;
                if stage == 1 {
                    a.pass1 = Some(n);
                }
                if stage == f.stages {
                    a.funded = Some(n);
                }
                e = -reopen - if stage < f.stages { qualify } else { 0.0 };
                (counted, peak, traded, since, idle) = (e, 0.0, 0, 0, 3);
            }
        } else {
            since += 1;
            if e >= f.pay_cap || (since >= 30 && e >= f.pay_min) {
                a.paid += e.min(f.pay_cap) * f.split * f.size + if a.payouts == 0 && f.refund { f.fee } else { 0.0 };
                a.payouts += 1;
                a.first_pay = a.first_pay.or(Some(n));
                (e, peak, since, idle) = (-reopen, 0.0, 0, 1);
                if f.one_payout {
                    break;
                }
            }
        }
    }
    a
}

pub fn summary(v: &[Attempt], f: &Firm) -> Value {
    let n = v.len().max(1) as f64;
    let share = |g: &dyn Fn(&Attempt) -> bool| v.iter().filter(|a| g(a)).count() as f64 / n;
    let med = |g: &dyn Fn(&Attempt) -> Option<u32>| {
        let mut x: Vec<u32> = v.iter().filter_map(g).collect();
        x.sort_unstable();
        x.get(x.len() / 2).copied()
    };
    let paid = v.iter().map(|a| a.paid).sum::<f64>() / n;
    json!({
        "attempts": v.len(), "pass1": share(&|a| a.pass1.is_some()), "funded": share(&|a| a.funded.is_some()), "any_payout": share(&|a| a.payouts > 0), "failed": share(&|a| a.failed.is_some()),
        "failed_eval": share(&|a| matches!(a.failed, Some((_, s)) if s < f.stages)), "paid": paid, "ev": paid - f.fee, "payouts": v.iter().map(|a| a.payouts as f64).sum::<f64>() / n,
        "days_to_funded": med(&|a| a.funded), "days_to_first_payout": med(&|a| a.first_pay),
    })
}

/// (a) a start every `step` days whose whole horizon fits in the days given.
pub fn rolling(days: &[Day], f: &Firm, horizon: usize, step: usize) -> Vec<Attempt> {
    (0..=days.len().saturating_sub(horizon)).step_by(step).filter(|s| s + horizon <= days.len()).map(|s| attempt(days[s..s + horizon].iter(), f)).collect()
}

/// xorshift64*: deterministic and enough for resampling.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 11) as f64 / (1u64 << 53) as f64 * n as f64) as usize
    }
}

/// Stationary bootstrap (Politis & Romano 1994): blocks of random length, mean `block`.
pub fn resample(n: usize, len: usize, block: usize, rng: &mut Rng) -> Vec<usize> {
    let mut i = rng.below(n);
    (0..len)
        .map(|k| {
            if k > 0 {
                i = if rng.below(block) == 0 { rng.below(n) } else { (i + 1) % n };
            }
            i
        })
        .collect()
}

/// (b) `paths` attempts on resampled days.
pub fn bootstrap(days: &[Day], f: &Firm, horizon: usize, paths: usize, seed: u64) -> Vec<Attempt> {
    bootstrap_blocks(days, f, horizon, paths, seed, 20)
}

/// The same, drawing `block` days in a row on average.
pub fn bootstrap_blocks(days: &[Day], f: &Firm, horizon: usize, paths: usize, seed: u64, block: usize) -> Vec<Attempt> {
    let per = paths.div_ceil(4);
    std::thread::scope(|s| {
        let h: Vec<_> = (0..4u64)
            .map(|w| {
                s.spawn(move || {
                    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (w + 1));
                    (0..per).map(|_| attempt(resample(days.len(), horizon, block, &mut rng).iter().map(|&i| &days[i]), f)).collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

/// (c) the history itself resampled `outer` times: the spread of the EV due to having seen only one history.
pub fn ev_uncertainty(days: &[Day], f: &Firm, horizon: usize, outer: usize, inner: usize, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed | 1);
    let mut v: Vec<f64> = (0..outer)
        .map(|k| {
            let h: Vec<Day> = resample(days.len(), days.len(), 20, &mut rng).iter().map(|&i| days[i]).collect();
            bootstrap(&h, f, horizon, inner, seed + 1 + k as u64).iter().map(|a| a.paid).sum::<f64>() / inner.div_ceil(4) as f64 / 4.0 - f.fee
        })
        .collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coin(closes: &[f64]) -> Coin {
        let rows: Vec<_> = closes.iter().enumerate().map(|(i, &c)| (i, c, c, 1e9)).collect();
        Coin::new("X", &rows, closes.len())
    }

    #[test]
    fn a_new_high_opens_and_the_ratcheted_midpoint_closes() {
        // 5-day model alone: a high of 5 days on day 4; then a slow fall
        let x = coin(&[10.0, 9.0, 9.5, 9.2, 11.0, 12.0, 11.6, 11.5, 10.2, 10.1]);
        assert_eq!(&x.on[..4], &[0, 0, 0, 0]);
        assert_eq!(x.on[4], 1); // 11 is the highest of 5; stop = (11 + 9) / 2 = 10
        assert_eq!(x.on[5], 1); // stop becomes (12 + 9) / 2 = 10.5
        assert_eq!((x.on[6], x.on[7]), (1, 1)); // stop (12 + 9.2) / 2 = 10.6, then (12 + 11) / 2 = 11.5 after day 7's close
        assert_eq!(x.on[8], 0); // 10.2 ≤ 11.5
    }

    #[test]
    fn a_long_gap_or_a_redenomination_restarts_the_history() {
        let rows = |gap: usize, px: f64| {
            let mut v: Vec<_> = (0..400).map(|i| (i, 1.0 + (i % 7) as f64 * 0.01, 1.0, 1e9)).collect();
            v.extend((400 + gap..420).map(|i| (i, px, px, 1e9)));
            Coin::new("X", &v, 420).age[419]
        };
        assert_eq!(rows(0, 5.0), 420); // no gap: a real move
        assert_eq!(rows(3, 1.0), 420); // short halt: filled
        assert_eq!(rows(3, 5.0), 17); // halted and repriced: another coin
        assert_eq!(rows(4, 1.0), 16); // long halt
    }

    #[test]
    fn only_real_leveraged_tokens_are_dropped() {
        let all: HashSet<String> = ["BTC", "BTCUP", "JUP", "SYRUP", "BULL"].iter().map(|s| s.to_string()).collect();
        assert!(excluded("BTCUP", &all) && excluded("BULL", &all) && excluded("USDC", &all) && excluded("WBTC", &all));
        assert!(!excluded("JUP", &all) && !excluded("SYRUP", &all) && !excluded("BTC", &all));
    }

    fn day(net: f64, worst: f64) -> Day {
        Day { date: day0(), net, worst, drop: -worst, gross: 0.0, coins: 1, fund: 0.0, cost: 0.0 }
    }

    #[test]
    fn the_firm_rules_are_applied_in_order() {
        let f = HYRO_2STEP_100K;
        // +1% a day: phase 1 on day 11 (0.04% of qualifying costs), 3 idle, phase 2 (+5%) 6 days later, 3 idle,
        // then a 5% payout after 5 funded days
        let up = vec![day(0.01, 0.0); 40];
        let a = attempt(up.iter(), &f);
        assert_eq!((a.pass1, a.funded, a.first_pay), (Some(11), Some(20), Some(28)));
        assert!((a.paid - (a.payouts as f64 * 4000.0 + 579.0)).abs() < 1e-6 && a.failed.is_none());
        // one +9% day counts for 4% only
        let mut v = vec![day(0.09, 0.0)];
        v.extend(vec![day(0.01, 0.0); 10]);
        assert_eq!(attempt(v.iter(), &f).pass1, Some(8));
        // daily loss is judged on the open low, even if the day ends flat
        assert_eq!(attempt([day(0.0, -0.05)].iter(), &f).failed, Some((1, 0)));
        // the 10% floor is static: it does not follow a gain
        let v = [day(0.03, 0.0), day(-0.04, -0.04), day(-0.04, -0.04), day(-0.04, -0.04), day(-0.02, -0.02)];
        assert_eq!(attempt(v.iter(), &f).failed, Some((5, 0)));
        assert_eq!(attempt(v.iter(), &Firm { trailing: true, ..f }).failed, Some((4, 0)));
    }

    #[test]
    fn positions_pay_costs_and_funding_and_respect_the_cap() {
        let closes: Vec<f64> = (0..500).map(|i| 100.0 * 1.002f64.powi(i) * if i % 2 == 0 { 1.0 } else { 1.001 }).collect();
        let mut x = coin(&closes);
        x.fund = vec![0.0003; 500];
        let c = [x];
        let cfg = Cfg { book: Book::One(0), k: 1.0, cap: 1.0, cost: 0.001, delay: 0, funding: true };
        let v = run(&c, &cfg, date(400), date(499));
        assert!(v.iter().all(|d| d.gross <= 1.0 + 1e-9 && d.coins == 1));
        // capped at 1× the balance: +0.2% a day less 0.03% funding (daily noise averages out)
        let m = v[1..].iter().map(|d| d.net + d.cost).sum::<f64>() / 99.0;
        assert!((m - 0.0017).abs() < 2e-4, "{m}");
        assert!((v[0].cost - 0.001).abs() < 2e-5);
    }
}
