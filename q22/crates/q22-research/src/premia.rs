//! Addendum AC: four documented premia in one account (crypto trend, cross-sectional momentum and carry on
//! perpetuals, trend on gold, silver, oil and US indices), at equal risk, against random portfolios.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use chrono::NaiveDate;

use crate::crypto_trend::{date, excluded, idx, month_end};

/// ETF, group
pub const ETFS: [(&str, usize); 7] = [("GLD", 0), ("SLV", 0), ("USO", 1), ("BNO", 1), ("SPY", 2), ("QQQ", 2), ("IWM", 2)];
/// three contracts on an ounce of gold (Addendum AD, observation)
pub const GOLD: [&str; 3] = ["XAUUSDT", "PAXGUSDT", "XAUTUSDT"];
pub const TOP: usize = 50;
const MIN_AGE: u32 = 90;
pub const MIN_VOLUME: f64 = 5e6;

/// One USDT perpetual on the daily grid of `crypto_trend::idx`.
pub struct Perp {
    pub sym: String,
    /// the coin behind it, empty when it has no spot pair
    pub base: String,
    /// closes; NaN when the contract does not trade
    pub c: Vec<f64>,
    /// days since listing (0 = not trading)
    pub age: Vec<u32>,
    /// 30-day median dollar volume of the perpetual
    pub qv30: Vec<f64>,
    /// the coin also trades on Binance spot that day, and is neither a stablecoin nor an index
    pub spot: Vec<bool>,
    /// market cap in dollars, NaN when unknown
    pub cap: Vec<f64>,
    /// false = the firm's contract does not let the coin be held at this close (Addendum AD)
    pub allowed: Vec<bool>,
    pub fund: Vec<f64>,
    /// (high, low, close) of each hour, as multiples of the previous day's close
    pub hours: HashMap<usize, Box<[[f32; 3]; 24]>>,
    /// funding used to rank the contract when it is not `fund` (Addendum AE: another exchange's)
    pub signal: Option<Vec<f64>>,
    /// false = not to be held on the exchange where the account trades (Addendum AE)
    pub venue: Option<Vec<bool>>,
    /// log growth of the coin's supply over the last year, NaN when unknown (Addendum AH, `load_supply`)
    pub growth: Vec<f64>,
    /// ln(bought / sold by the impatient side over the last 7 days) ÷ the deviation of its last 30 daily values, NaN when unknown
    /// (Addendum AK, `load_flow`)
    pub flow: Vec<f64>,
    /// the same flow in dollars, bought minus sold
    pub dollars: Vec<f64>,
    /// dollars traded each day, NaN on a day without a candle
    pub volume: Vec<f64>,
    /// any other score, highest long (Addendum AL, `rank`)
    pub given: Vec<f64>,
}

/// The coin behind a contract: `1000SHIBUSDT` → `SHIB`.
pub fn base_of(sym: &str, spot: &HashSet<String>) -> Option<String> {
    let b = sym.strip_suffix("USDT")?;
    if spot.contains(b) {
        return Some(b.to_string());
    }
    ["1000000", "1000", "1M"].iter().filter_map(|m| b.strip_prefix(m)).find(|b| spot.contains(*b)).map(str::to_string)
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let n = v.len();
    if n % 2 == 1 { v[n / 2] } else { 0.5 * (v[n / 2 - 1] + v[n / 2]) }
}

/// Daily candles of the perpetuals; `spot` is the daily spot file of Addendum AA.
pub fn load(daily: &Path, spot: &Path) -> Result<Vec<Perp>> {
    let read = |p: &Path| std::fs::read_to_string(p).with_context(|| format!("{} (run `q22 fetch-perps`)", p.display()));
    let mut on_spot: HashMap<String, HashSet<usize>> = HashMap::new();
    for l in read(spot)?.lines().skip(1) {
        let p: Vec<&str> = l.split(',').collect();
        on_spot.entry(p[1].to_string()).or_default().insert(idx(p[2].parse()?));
    }
    let bases: HashSet<String> = on_spot.keys().cloned().collect();
    let mut rows: BTreeMap<String, Vec<(usize, f64, f64)>> = BTreeMap::new();
    let mut last = 0;
    for l in read(daily)?.lines().skip(1) {
        let p: Vec<&str> = l.split(',').collect();
        let bad = || anyhow!("bad row {l}");
        let t = idx(p.get(1).ok_or_else(bad)?.parse::<NaiveDate>()?);
        last = last.max(t);
        rows.entry(p[0].to_string()).or_default().push((t, p.get(5).ok_or_else(bad)?.parse()?, p.get(6).ok_or_else(bad)?.parse()?));
    }
    Ok(rows
        .into_iter()
        .map(|(sym, r)| {
            let n = last + 1;
            let mut x = Perp { c: vec![f64::NAN; n], age: vec![0; n], qv30: vec![0.0; n], spot: vec![false; n], cap: vec![f64::NAN; n], allowed: vec![true; n], fund: vec![f64::NAN; n], hours: HashMap::new(), signal: None, venue: None, growth: vec![f64::NAN; n], flow: vec![f64::NAN; n], dollars: vec![f64::NAN; n], volume: vec![], given: vec![], base: base_of(&sym, &bases).unwrap_or_default(), sym };
            let mut qv = vec![0.0; n];
            let (mut first, mut prev): (usize, Option<(usize, f64)>) = (0, None);
            for &(t, c, q) in &r {
                // a contract that no longer trades keeps printing flat candles without volume
                if c > 0.0 && q > 0.0 {
                    // a new listing, a ticker given to another coin, or a redenomination (rule of Addendum AA)
                    if prev.is_none_or(|(u, y)| t - u > 4 || (t - u > 1 && !(1.0 / 3.0..=3.0).contains(&(c / y)))) {
                        first = t;
                    }
                    (x.c[t], qv[t], x.age[t], prev) = (c, q, (t - first + 1) as u32, Some((t, c)));
                }
            }
            for t in 29..n {
                if x.age[t] >= 30 {
                    x.qv30[t] = median(&mut qv[t - 29..=t].to_vec());
                }
            }
            x.volume = qv.into_iter().map(|q| if q > 0.0 { q } else { f64::NAN }).collect();
            if !x.base.is_empty() && !excluded(&x.base, &bases) {
                for &t in &on_spot[&x.base] {
                    if t < n {
                        x.spot[t] = true;
                    }
                }
            }
            x
        })
        .collect())
}

/// Month ends → the contracts of S2 and S3 from that close on.
pub fn universe(p: &[Perp]) -> BTreeMap<usize, Vec<usize>> {
    let n = p.iter().map(|x| x.c.len()).max().unwrap_or(0);
    (idx(NaiveDate::from_ymd_opt(2020, 1, 31).unwrap())..n)
        .filter(|&t| month_end(t))
        .map(|t| {
            let mut v: Vec<(f64, usize)> = p.iter().enumerate().filter(|(_, x)| x.age[t] >= MIN_AGE && x.spot[t] && x.qv30[t] >= MIN_VOLUME).map(|(i, x)| (x.qv30[t], i)).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            (t, v.into_iter().take(TOP).map(|x| x.1).collect())
        })
        .collect()
}


pub const MIN_CAP: f64 = 1e8;

/// `base,date,cap`: market caps, kept for up to 7 days without a value; then the contract's low-cap rule
/// (HyroTrader S2.A5: market cap below $100M or volume below $5M a day) decides what may be held.
pub fn load_caps(path: &Path, p: &mut [Perp]) -> Result<()> {
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    p.iter().enumerate().filter(|x| !x.1.base.is_empty()).for_each(|(i, x)| at.entry(x.base.clone()).or_default().push(i));
    for l in std::fs::read_to_string(path).with_context(|| format!("{} (run `q22 fetch-market-caps`)", path.display()))?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        for &i in at.get(r[0]).into_iter().flatten() {
            if let Some(x) = p[i].cap.get_mut(idx(r[1].parse()?)) {
                *x = r[2].parse()?;
            }
        }
    }
    for x in p.iter_mut() {
        let (mut last, mut old) = (f64::NAN, 0);
        for t in 0..x.cap.len() {
            (last, old) = if x.cap[t].is_finite() { (x.cap[t], 0) } else { (last, old + 1) };
            x.cap[t] = if old <= 7 { last } else { f64::NAN };
        }
    }
    allow(p, CapRule::Known);
    Ok(())
}

const YEAR: usize = 365;

/// Log growth of a coin's supply over a year, from its daily market cap and price: supply = cap / price, each end being
/// the median of seven days, four of them known. The history restarts when the price moves by more than ×3 in a day
/// and the market cap does not: the coin was redenominated.
pub fn supply_growth(cap: &[f64], price: &[f64]) -> Vec<f64> {
    let known = |t: usize| cap[t].is_finite() && price[t].is_finite() && cap[t] > 0.0 && price[t] > 0.0;
    let (mut start, mut last): (usize, Option<usize>) = (0, None);
    let mut m: Vec<(f64, usize)> = Vec::with_capacity(cap.len());
    for t in 0..cap.len() {
        if known(t) {
            if last.is_some_and(|u| !(1.0 / 3.0..=3.0).contains(&(price[t] / price[u])) && (0.5..=2.0).contains(&(cap[t] / cap[u]))) {
                start = t;
            }
            last = Some(t);
        }
        let mut v: Vec<f64> = (t.saturating_sub(6).max(start)..=t).filter(|&u| known(u)).map(|u| cap[u] / price[u]).collect();
        m.push((if v.len() >= 4 { median(&mut v) } else { f64::NAN }, start));
    }
    (0..cap.len()).map(|t| if t >= YEAR && t - YEAR >= m[t].1 { (m[t].0 / m[t - YEAR].0).ln() } else { f64::NAN }).collect()
}

/// Growth of each coin's supply, from the market caps and the spot closes on disk.
pub fn load_supply(caps: &Path, spot: &Path, p: &mut [Perp]) -> Result<()> {
    let n = p[0].c.len();
    let mut at: HashMap<String, [Vec<f64>; 2]> = p.iter().filter(|x| !x.base.is_empty()).map(|x| (x.base.clone(), [vec![f64::NAN; n], vec![f64::NAN; n]])).collect();
    // (coin, date, value) columns of the two files
    for (k, (path, col)) in [(caps, [0, 1, 2]), (spot, [1, 2, 6])].into_iter().enumerate() {
        for l in std::fs::read_to_string(path).with_context(|| path.display().to_string())?.lines().skip(1) {
            let r: Vec<&str> = l.split(',').collect();
            if let Some(x) = at.get_mut(r[col[0]]).and_then(|x| x[k].get_mut(idx(r[col[1]].parse().ok()?))) {
                *x = r[col[2]].parse()?;
            }
        }
    }
    let g: HashMap<&String, Vec<f64>> = at.iter().map(|(b, x)| (b, supply_growth(&x[0], &x[1]))).collect();
    for x in p.iter_mut().filter(|x| !x.base.is_empty()) {
        x.growth = g[&x.base].clone();
    }
    Ok(())
}

/// (standardised log ratio of the last 7 days, dollars) from each day's net flow and volume in dollars; a window with an
/// unknown day has no value.
pub fn taker_flow(net: &[f64], volume: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = net.len();
    let ratio = |net: f64, volume: f64| ((volume + net) / (volume - net)).ln();
    let daily: Vec<f64> = (0..n).map(|t| ratio(net[t], volume[t])).collect();
    let (mut flow, mut dollars) = (vec![f64::NAN; n], vec![f64::NAN; n]);
    for t in 6..n {
        dollars[t] = net[t - 6..=t].iter().sum();
        if t >= 29 {
            let d = &daily[t - 29..=t];
            let m = d.iter().sum::<f64>() / 30.0;
            flow[t] = ratio(dollars[t], volume[t - 6..=t].iter().sum()) / (d.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / 29.0).sqrt();
        }
    }
    (flow, dollars)
}

/// `sym,date,net,volume` of `q22 fetch-flow` (Addendum AK).
pub fn load_flow(path: &Path, p: &mut [Perp]) -> Result<()> {
    let n = p[0].c.len();
    let at: HashMap<String, usize> = p.iter().enumerate().map(|(i, x)| (x.sym.clone(), i)).collect();
    let mut raw = vec![[vec![f64::NAN; n], vec![f64::NAN; n]]; p.len()];
    for l in std::fs::read_to_string(path).with_context(|| format!("{} (run `q22 fetch-flow`)", path.display()))?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        let (Some(&i), t) = (at.get(r[0]), idx(r[1].parse()?)) else { continue };
        if t < n {
            (raw[i][0][t], raw[i][1][t]) = (r[2].parse()?, r[3].parse()?);
        }
    }
    p.iter_mut().zip(raw).for_each(|(x, r)| (x.flow, x.dollars) = taker_flow(&r[0], &r[1]));
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CapRule {
    /// a coin without a known market cap may not be held (as registered)
    Known,
    /// the opposite bound: it may
    KnownOrUnknown,
    /// market caps ignored, dead and small coins included
    Ignore,
}

/// What may be held at each close: volume ≥ $5M a day, and the market cap as `rule` says.
pub fn allow(p: &mut [Perp], rule: CapRule) {
    for x in p {
        x.allowed = x
            .qv30
            .iter()
            .zip(&x.cap)
            .enumerate()
            .map(|(t, (v, c))| {
                *v >= MIN_VOLUME
                    && x.venue.as_ref().is_none_or(|v| v[t])
                    && match rule {
                        CapRule::Known => *c >= MIN_CAP,
                        CapRule::KnownOrUnknown => c.is_nan() || *c >= MIN_CAP,
                        CapRule::Ignore => true,
                    }
            })
            .collect();
    }
}

/// Addendum AE: a contract's twin on Bybit, by day, prices in Binance's units.
#[derive(Clone, Default)]
pub struct Twin {
    /// it traded that day (Bybit's own calendar)
    pub on: Vec<bool>,
    /// NaN where the uploaded history has nothing
    pub c: Vec<f64>,
    pub volume: Vec<f64>,
    pub rate: Vec<f64>,
}

/// `sym,date,bybit,close,quote_volume,rate`: one row for every day a contract traded on Bybit.
pub fn load_twins(path: &Path, p: &[Perp]) -> Result<Vec<Twin>> {
    let at: HashMap<&str, usize> = p.iter().enumerate().map(|(i, x)| (x.sym.as_str(), i)).collect();
    let n = p[0].c.len();
    let mut out = vec![Twin { on: vec![false; n], c: vec![f64::NAN; n], volume: vec![f64::NAN; n], rate: vec![f64::NAN; n] }; p.len()];
    for l in std::fs::read_to_string(path).with_context(|| format!("{} (run `q22 fetch-bybit`)", path.display()))?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        let (Some(&i), t) = (at.get(r[0]), idx(r[1].parse()?)) else { continue };
        if t < n {
            let v = |k: usize| r[k].parse().unwrap_or(f64::NAN);
            let x = &mut out[i];
            (x.on[t], x.c[t], x.volume[t], x.rate[t]) = (true, v(3), v(4), v(5));
        }
    }
    Ok(out)
}

/// The contracts with Bybit's closes, hours and funding instead of Binance's (which stand in where the uploaded
/// history has a hole), still ranked on Binance's funding. Returns the days on which each may be held: it traded on
/// Bybit the last seven days and the next one, at ≥ $5M a day; the second mask also forbids the holes.
pub fn on_bybit(p: &mut [Perp], tw: &[Twin], hours: &Path) -> Result<[Vec<Vec<bool>>; 2]> {
    let n = p[0].c.len();
    let (mut all, mut known) = (vec![], vec![]);
    for (x, y) in p.iter_mut().zip(tw) {
        let ok: Vec<bool> = (0..n)
            .map(|t| {
                t >= 29 && (t - 6..=(t + 1).min(n - 1)).all(|u| y.on[u]) && {
                    let mut v: Vec<f64> = y.volume[t - 29..=t].iter().copied().filter(|v| v.is_finite()).collect();
                    // no volume known: Binance's alone decides
                    if v.len() >= 15 { median(&mut v) >= MIN_VOLUME } else { (t - 29..=t).all(|u| y.on[u]) }
                }
            })
            .collect();
        known.push((0..n).map(|t| ok[t] && y.c[t].is_finite() && y.rate[t].is_finite()).collect());
        all.push(ok);
        x.signal = Some(x.fund.clone());
        for t in 0..n {
            if y.c[t].is_finite() {
                x.c[t] = y.c[t];
            }
            if y.rate[t].is_finite() {
                x.fund[t] = y.rate[t];
            }
        }
    }
    // hours relative to Bybit's previous close; a day keeps Binance's where Bybit's previous close is unknown
    let theirs: Vec<Vec<f64>> = p.iter_mut().zip(tw).map(|(x, y)| std::mem::replace(&mut x.c, y.c.clone())).collect();
    load_hours(hours, p)?;
    p.iter_mut().zip(theirs).for_each(|(x, c)| x.c = c);
    Ok([all, known])
}

/// Addendum AJ: the days at whose close a contract was in Bybit's Innovation Zone. `zone`: `contract,from,to,notice`, the day it
/// entered and the day it left (nothing when it is still there); `twins`: the file of `load_twins`, for Bybit's name each day.
pub fn load_zone(zone: &Path, twins: &Path, p: &[Perp]) -> Result<Vec<Vec<bool>>> {
    let read = |f: &Path, how: &str| std::fs::read_to_string(f).with_context(|| format!("{} (run `q22 {how}`)", f.display()));
    let mut stays: HashMap<String, Vec<(usize, usize)>> = HashMap::new();
    for l in read(zone, "fetch-zone")?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        stays.entry(r[0].to_string()).or_default().push((idx(r[1].parse()?), if r[2].is_empty() { usize::MAX } else { idx(r[2].parse()?) }));
    }
    let at: HashMap<&str, usize> = p.iter().enumerate().map(|(i, x)| (x.sym.as_str(), i)).collect();
    let mut out = vec![vec![false; p[0].c.len()]; p.len()];
    for l in read(twins, "fetch-bybit")?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        let (Some(&i), Some(v)) = (at.get(r[0]), stays.get(r[2])) else { continue };
        let t = idx(r[1].parse()?);
        if t < out[i].len() {
            out[i][t] = v.iter().any(|x| x.0 <= t && t < x.1);
        }
    }
    Ok(out)
}

/// What each contract added to a book at volatility `sigma`, before trading costs, over `days`.
pub fn by_contract(world: &World, s: &Sleeve, sigma: f64, days: std::ops::RangeInclusive<usize>) -> Vec<f64> {
    let mut out = vec![0.0; world.perps.len()];
    for t in days {
        for &(i, w) in &s.w[t - 1] {
            let p = &world.perps[i];
            if p.c[t].is_finite() {
                out[i] += w * s.k[t - 1] * sigma * (p.c[t] / p.c[t - 1] - 1.0 - Some(p.fund[t]).filter(|f| f.is_finite()).unwrap_or(0.0));
            }
        }
    }
    out
}

/// What a book at volatility `sigma` earned over `days` before trading costs, and the part of it that its standing positions
/// earn: each contract's average weight over the days it could be held (`members`), held on every one of those days (the
/// static part of a strategy in Koijen, Moskowitz, Pedersen & Vrugt 2018).
pub fn standing_part(world: &World, s: &Sleeve, members: &[Vec<usize>], sigma: f64, days: std::ops::RangeInclusive<usize>) -> (f64, f64) {
    // of every contract: sum of its weights, days, sum of its returns
    let mut sum = vec![(0.0, 0.0, 0.0); world.perps.len()];
    for t in days.clone() {
        let open = members[t - 1].iter().filter(|&&i| world.perps[i].allowed[t - 1]).map(|&i| (i, 0.0));
        let mut today: HashMap<usize, f64> = open.collect();
        today.extend(s.w[t - 1].iter().map(|&(i, w)| (i, w * s.k[t - 1] * sigma)));
        for (i, w) in today {
            let p = &world.perps[i];
            if p.c[t].is_finite() && p.c[t - 1].is_finite() {
                let r = p.c[t] / p.c[t - 1] - 1.0 - Some(p.fund[t]).filter(|f| f.is_finite()).unwrap_or(0.0);
                (sum[i].0, sum[i].1, sum[i].2) = (sum[i].0 + w, sum[i].1 + 1.0, sum[i].2 + r);
            }
        }
    }
    (by_contract(world, s, sigma, days).iter().sum(), sum.iter().filter(|x| x.1 > 0.0).map(|x| x.0 / x.1 * x.2).sum())
}

/// Addendum AD: month ends → every allowed contract, and those of them that Addendum AC did not use.
pub fn allowed_universe(p: &[Perp]) -> (BTreeMap<usize, Vec<usize>>, BTreeMap<usize, Vec<usize>>) {
    let ac = universe(p);
    let all: BTreeMap<usize, Vec<usize>> = ac.keys().map(|&t| (t, (0..p.len()).filter(|&i| p[i].age[t] >= MIN_AGE && p[i].spot[t] && p[i].allowed[t]).collect())).collect();
    let new = all.iter().map(|(t, v)| (*t, v.iter().copied().filter(|i| !ac[t].contains(i)).collect())).collect();
    (all, new)
}

/// Month ends → who is a member after every close.
pub fn daily_members(u: &BTreeMap<usize, Vec<usize>>, n: usize) -> Vec<Vec<usize>> {
    let mut out = vec![vec![]; n];
    for (t, m) in u {
        out[*t..].iter_mut().for_each(|x| *x = m.clone());
    }
    out
}

/// `sym,date,rate` → each contract's funding of the day (NaN where unknown). Returns the contracts without a row.
pub fn load_funding(path: &Path, p: &mut [Perp]) -> Result<BTreeMap<String, BTreeMap<usize, f64>>> {
    let at: HashMap<String, usize> = p.iter().enumerate().map(|(i, x)| (x.sym.clone(), i)).collect();
    let mut all: BTreeMap<String, BTreeMap<usize, f64>> = BTreeMap::new();
    for l in std::fs::read_to_string(path).with_context(|| path.display().to_string())?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        let (t, v) = (idx(r[1].parse()?), r[2].parse::<f64>()?);
        all.entry(r[0].to_string()).or_default().insert(t, v);
        if let Some(x) = at.get(r[0]).and_then(|&i| p[i].fund.get_mut(t)) {
            *x = v;
        }
    }
    Ok(all)
}

/// `sym,ts,high,low,close` → multiples of the previous day's close; hours without a trade repeat the last close.
pub fn load_hours(path: &Path, p: &mut [Perp]) -> Result<usize> {
    let at: HashMap<String, usize> = p.iter().enumerate().map(|(i, x)| (x.sym.clone(), i)).collect();
    let base = crate::crypto_trend::day0().and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
    let s = std::fs::read_to_string(path).with_context(|| format!("{} (run `q22 fetch-perps`)", path.display()))?;
    let mut n = 0;
    for l in s.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        let (Some(&i), ts) = (at.get(r[0]), r[1].parse::<i64>()?) else { continue };
        let (t, h) = (((ts - base) / 86_400) as usize, ((ts - base) % 86_400 / 3600) as usize);
        let x = &mut p[i];
        if t == 0 || t >= x.c.len() || !(x.c[t - 1] > 0.0) {
            continue;
        }
        let y = x.c[t - 1];
        let v = |k: usize| r[k].parse::<f64>().map(|v| (v / y) as f32);
        x.hours.entry(t).or_insert_with(|| Box::new([[f32::NAN; 3]; 24]))[h] = [v(2)?, v(3)?, v(4)?];
        n += 1;
    }
    for x in p.iter_mut() {
        for h in x.hours.values_mut() {
            let mut last = 1.0;
            for v in h.iter_mut() {
                if v[2].is_finite() { last = v[2] } else { *v = [last; 3] }
            }
        }
    }
    Ok(n)
}

#[derive(Clone)]
pub struct Etf {
    /// adjusted close on trading days, NaN otherwise
    pub c: Vec<f64>,
    /// return of the day, and its extremes against the previous close
    pub day: Vec<[f64; 3]>,
    pub dir: Vec<i8>,
    pub vol: Vec<f64>,
    pub group: usize,
}

fn ls_direction(c: &[f64], age: &[u32]) -> Vec<i8> {
    use crate::crypto_trend::ensemble;
    let neg: Vec<f64> = c.iter().map(|p| -p).collect();
    ensemble(c, age).iter().zip(ensemble(&neg, age)).map(|(&l, s)| (l as i8 - s as i8).signum()).collect()
}

/// `sym,date,open,high,low,close,adjclose`; signals are computed on trading days and carried over weekends.
pub fn load_etfs(path: &Path, n: usize) -> Result<Vec<Etf>> {
    let s = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
    ETFS.iter()
        .map(|&(name, group)| {
            let mut r: Vec<(NaiveDate, f64, f64, f64)> = vec![]; // date, close, high, low, all adjusted
            for l in s.lines().filter(|l| l.starts_with(name) && l.as_bytes()[name.len()] == b',') {
                let p: Vec<&str> = l.split(',').collect();
                let g = |k: usize| p[k].parse::<f64>();
                let f = g(6)? / g(5)?;
                r.push((p[1].parse()?, g(6)?, g(3)? * f, g(4)? * f));
            }
            let c: Vec<f64> = r.iter().map(|x| x.1).collect();
            let age: Vec<u32> = (1..=c.len() as u32).collect();
            let (d, v) = (ls_direction(&c, &age), crate::contract_book::riskmetrics(&c, &age));
            let mut e = Etf { c: vec![f64::NAN; n], day: vec![[0.0; 3]; n], dir: vec![0; n], vol: vec![f64::NAN; n], group };
            for k in 1..r.len() {
                let (t, y) = ((r[k].0 - crate::crypto_trend::day0()).num_days(), r[k - 1].1);
                if (0..n as i64).contains(&t) {
                    let t = t as usize;
                    (e.c[t], e.dir[t], e.vol[t]) = (r[k].1, d[k], v[k]);
                    e.day[t] = [r[k].1 / y - 1.0, r[k].2 / y - 1.0, r[k].3 / y - 1.0];
                }
            }
            for t in 1..n {
                if !e.c[t].is_finite() {
                    (e.dir[t], e.vol[t]) = (e.dir[t - 1], e.vol[t - 1]);
                }
            }
            Ok(e)
        })
        .collect()
}

pub struct World {
    pub perps: Vec<Perp>,
    /// members of S2 and S3 after each close
    pub members: Vec<Vec<usize>>,
    /// BTC and ETH: contract, direction and volatility (signals from the spot history, as in AB)
    pub trend: Vec<(usize, Vec<i8>, Vec<f64>)>,
    pub etfs: Vec<Etf>,
    /// 13-week T-bill, a year
    pub tbill: Vec<f64>,
    /// daily volatility of every contract: weights are then proportional to its inverse (Addendum AF)
    pub risk: Option<Vec<Vec<f64>>>,
    /// a coin stays selected until it leaves this outer share of the ranking on its side. 0.3, the share it is
    /// chosen in: it leaves at once; 0.5: when it crosses the median (Addendum AG)
    pub leave: f64,
}

impl World {
    pub fn new(perps: Vec<Perp>, coins: &[&crate::crypto_trend::Coin], etfs: Vec<Etf>, tbill: Vec<f64>) -> World {
        let n = perps[0].c.len();
        let members = daily_members(&universe(&perps), n);
        let trend = coins
            .iter()
            .map(|c| (perps.iter().position(|p| p.sym == format!("{}USDT", c.base)).unwrap(), ls_direction(&c.c, &c.age), crate::contract_book::riskmetrics(&c.c, &c.age)))
            .collect();
        World { perps, members, trend, etfs, tbill, risk: None, leave: ENTER }
    }
    /// The same world, weighting each coin by the inverse of its volatility.
    pub fn by_risk(mut self) -> World {
        self.risk = Some(self.perps.iter().map(|p| volatility(&p.c, &p.age)).collect());
        self
    }
    /// The same world, keeping a coin until its score crosses the median.
    pub fn until_median(mut self) -> World {
        self.leave = 0.5;
        self
    }
    /// financing of a position in an ETF perpetual, per day and unit held (positive = paid)
    fn finance(&self, long: bool, t: usize) -> f64 {
        (if long { self.tbill[t] + 0.01 } else { 0.01 - self.tbill[t] }) / 365.0
    }
}

/// Raw weights after each close (instrument, weight), their daily return before trading costs, and the scale that
/// brings them to a daily volatility of 1.
pub struct Sleeve {
    pub w: Vec<Vec<(usize, f64)>>,
    pub r: Vec<f64>,
    pub k: Vec<f64>,
}

impl Sleeve {
    fn new(world: &World, w: Vec<Vec<(usize, f64)>>) -> Sleeve {
        let (n, np) = (w.len(), world.perps.len());
        let mut r = vec![0.0; n];
        for t in 1..n {
            r[t] = w[t - 1]
                .iter()
                .map(|&(i, x)| {
                    if i >= np {
                        return x * world.etfs[i - np].day[t][0] - x.abs() * world.finance(x > 0.0, t);
                    }
                    let p = &world.perps[i];
                    if p.c[t].is_finite() { x * (p.c[t] / p.c[t - 1] - 1.0 - Some(p.fund[t]).filter(|f| f.is_finite()).unwrap_or(0.0)) } else { 0.0 }
                })
                .sum();
        }
        // RiskMetrics volatility of the sleeve's own returns, started on its first 30 days
        let mut k = vec![0.0; n];
        if let Some(a) = (0..n).find(|&t| !w[t].is_empty()) {
            let mut var = f64::NAN;
            for t in a + 30..n {
                var = if var.is_finite() { 0.94 * var + 0.06 * r[t] * r[t] } else { (a + 1..=a + 30).map(|u| r[u] * r[u]).sum::<f64>() / 30.0 };
                k[t] = 1.0 / var.sqrt();
            }
        }
        Sleeve { w, r, k }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Score {
    /// past 7 days without the last one, highest long
    Momentum,
    /// average funding of the past 7 days, lowest long
    Carry,
    /// growth of the supply over a year, lowest long (Addendum AH)
    Issuance,
    /// net taker flow over 7 days as a standardised log ratio, highest long (Addendum AK)
    Flow,
    /// the same flow in dollars, highest long (Addendum AK, reported only)
    Dollars,
    /// whatever `Perp::given` holds, highest long (Addendum AL)
    Given,
}

fn score(p: &Perp, s: Score, t: usize) -> f64 {
    match s {
        Score::Momentum => p.c[t - 1] / p.c[t - 7] - 1.0,
        Score::Issuance => -p.growth[t],
        Score::Flow => p.flow[t],
        Score::Dollars => p.dollars[t],
        Score::Given => p.given[t],
        Score::Carry => -p.signal.as_ref().unwrap_or(&p.fund)[t - 6..=t].iter().sum::<f64>(),
    }
}

/// The documented rankings of Addendum AL. Each is a score at every close, highest = long.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ranking {
    /// highest return of the last three weeks
    Mom3w,
    /// smallest market cap
    Small,
    /// lowest dollar volume
    Quiet,
    /// lowest volatility over 30 days
    Calm,
    /// highest volatility over 30 days
    Wild,
    /// highest single-day return of the last 30 days
    Max,
    /// lowest skewness over 30 days
    Skew,
    /// highest Amihud ratio over 30 days
    Illiq,
    /// lowest return of the last day
    Revert,
    /// highest return of the last day
    Follow,
}

impl Ranking {
    pub const ALL: [Ranking; 10] = [Ranking::Mom3w, Ranking::Small, Ranking::Quiet, Ranking::Calm, Ranking::Wild, Ranking::Max, Ranking::Skew, Ranking::Illiq, Ranking::Revert, Ranking::Follow];
}

/// A ranking's score at each close; NaN when a day of its window is missing.
pub fn rank(p: &Perp, r: Ranking) -> Vec<f64> {
    let day = |t: usize| if t > 0 && p.age[t] >= 2 { p.c[t] / p.c[t - 1] - 1.0 } else { f64::NAN };
    let month = |t: usize, f: &dyn Fn(&[f64]) -> f64| if t >= 30 && p.age[t] >= 31 { f(&(t - 29..=t).map(day).collect::<Vec<_>>()) } else { f64::NAN };
    // central moment of order k
    let moment = |v: &[f64], k: i32| {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        v.iter().map(|x| (x - m).powi(k)).sum::<f64>() / v.len() as f64
    };
    let score = |t: usize| match r {
        Ranking::Mom3w if t >= 21 && p.age[t] >= 22 => p.c[t] / p.c[t - 21] - 1.0,
        Ranking::Mom3w => f64::NAN,
        Ranking::Small => -p.cap[t],
        Ranking::Quiet => -p.qv30[t],
        Ranking::Calm => month(t, &|v| -moment(v, 2)),
        Ranking::Wild => month(t, &|v| moment(v, 2)),
        Ranking::Max => month(t, &|v| v.iter().fold(f64::MIN, |a, &b| if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) })),
        Ranking::Skew => month(t, &|v| -moment(v, 3) / moment(v, 2).powf(1.5)),
        Ranking::Illiq => month(t, &|v| v.iter().zip(&p.volume[t - 29..=t]).map(|(r, q)| r.abs() / q).sum::<f64>() / 30.0),
        Ranking::Revert => -day(t),
        Ranking::Follow => day(t),
    };
    (0..p.c.len()).map(score).collect()
}

/// RiskMetrics volatility (λ = 0.94, started on the first 30 returns); a day without a price is skipped.
pub fn volatility(c: &[f64], age: &[u32]) -> Vec<f64> {
    let mut out = vec![f64::NAN; c.len()];
    let mut var = f64::NAN;
    for t in 1..c.len() {
        if age[t] == 1 {
            var = f64::NAN;
        }
        if age[t] < 31 {
            continue;
        }
        let r = c[t] / c[t - 1] - 1.0;
        if !var.is_finite() {
            let v: Vec<f64> = (t - 29..=t).map(|k| c[k] / c[k - 1] - 1.0).filter(|r| r.is_finite()).collect();
            if v.len() >= 20 {
                var = v.iter().map(|r| r * r).sum::<f64>() / v.len() as f64;
            }
        } else if r.is_finite() {
            var = 0.94 * var + 0.06 * r * r;
        }
        out[t] = var.sqrt();
    }
    out
}

/// A coin is chosen when its score is in the outer 30%.
pub const ENTER: f64 = 0.3;

/// Long the highest 30% of the scores, short the lowest 30%, half of the book on each side, equal weights. A coin
/// that was in `before`, the previous selection, stays on its side until it leaves the outer `leave` of the ranking.
pub fn long_short(mut v: Vec<(f64, usize)>, leave: f64, before: &[(usize, f64)]) -> Vec<(usize, f64)> {
    v.retain(|x| x.0.is_finite());
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let n = v.len();
    if n < 10 {
        return vec![];
    }
    let k = (ENTER * n as f64).round() as usize;
    let far = ((leave * n as f64).floor() as usize).max(k);
    let was = |i: usize, side: f64| before.iter().any(|b| b.0 == i && b.1 * side > 0.0);
    let side = |s: f64, near: &dyn Fn(usize) -> usize| -> Vec<(usize, f64)> {
        let x: Vec<usize> = v.iter().enumerate().filter(|(r, x)| near(*r) < k || (near(*r) < far && was(x.1, s))).map(|(_, x)| x.1).collect();
        let w = s * 0.5 / x.len() as f64;
        x.into_iter().map(|i| (i, w)).collect()
    };
    let mut x = side(1.0, &|r| r);
    x.extend(side(-1.0, &|r| n - 1 - r));
    x
}

/// The same book with weights in inverse proportion to `vol` inside each side; a coin without a volatility gets the
/// average weight of its side.
pub fn weigh_by_risk(mut x: Vec<(usize, f64)>, vol: impl Fn(usize) -> f64) -> Vec<(usize, f64)> {
    for side in [1.0, -1.0] {
        let known: Vec<f64> = x.iter().filter(|y| y.1 * side > 0.0).map(|y| 1.0 / vol(y.0)).filter(|k| k.is_finite()).collect();
        if known.is_empty() {
            continue;
        }
        let mean = known.iter().sum::<f64>() / known.len() as f64;
        let of = |i: usize| Some(1.0 / vol(i)).filter(|k| k.is_finite()).unwrap_or(mean);
        let sum: f64 = x.iter().filter(|y| y.1 * side > 0.0).map(|y| of(y.0)).sum();
        x.iter_mut().filter(|y| y.1 * side > 0.0).for_each(|y| y.1 = side * 0.5 * of(y.0) / sum);
    }
    x
}

pub const HOLD: usize = 7;

/// S2 and S3. `swap` gives every coin the score of another one (control books); identity otherwise.
pub fn cross_section(world: &World, members: &[Vec<usize>], s: Score, swap: Option<&[HashMap<usize, usize>]>) -> Sleeve {
    cross_section_late(world, members, s, swap, 0)
}

/// The same with every trade made `lag` days after its signal.
pub fn cross_section_late(world: &World, members: &[Vec<usize>], s: Score, swap: Option<&[HashMap<usize, usize>]>, lag: usize) -> Sleeve {
    let n = members.len();
    let open = |i: usize, t: usize| world.perps[i].c[t].is_finite() && world.perps[i].allowed[t];
    let mut tr: Vec<Vec<(usize, f64)>> = vec![vec![]; n];
    for t in HOLD..n - lag {
        let v = members[t]
            .iter()
            .filter(|&&i| open(i, t))
            .map(|&i| (score(&world.perps[swap.map_or(i, |m| m[t].get(&i).copied().unwrap_or(i))], s, t), i))
            .collect();
        let x = long_short(v, world.leave, &tr[t + lag - 1]);
        tr[t + lag] = match &world.risk {
            Some(r) => weigh_by_risk(x, |i| r[i][t]),
            None => x,
        };
    }
    let w = (0..n)
        .map(|t| {
            let mut m: BTreeMap<usize, f64> = BTreeMap::new();
            for u in t.saturating_sub(HOLD - 1)..=t {
                for &(i, x) in &tr[u] {
                    if open(i, t) {
                        *m.entry(i).or_default() += x / HOLD as f64;
                    }
                }
            }
            m.into_iter().filter(|x| x.1.abs() > 1e-12).collect()
        })
        .collect();
    Sleeve::new(world, w)
}

/// The altcoin market: average daily return of the contracts that could be held at the close of the day before (NaN with fewer than ten).
pub fn market(world: &World, members: &[Vec<usize>]) -> Vec<f64> {
    let mut out = vec![f64::NAN; members.len()];
    for t in 1..members.len() {
        let v: Vec<f64> = members[t - 1].iter().map(|&i| &world.perps[i]).filter(|p| p.allowed[t - 1]).map(|p| p.c[t] / p.c[t - 1] - 1.0).filter(|r| r.is_finite()).collect();
        if v.len() >= 10 {
            out[t] = v.iter().sum::<f64>() / v.len() as f64;
        }
    }
    out
}

/// Slope of a contract's daily returns on the market's over the 60 days that end at `t` (1 with fewer than 40 of them), brought
/// towards 1 as in Frazzini & Pedersen (2014).
pub fn beta(p: &Perp, market: &[f64], t: usize) -> f64 {
    let x: Vec<(f64, f64)> = (t.saturating_sub(59).max(1)..=t).filter(|&u| p.age[u] > 1).map(|u| (market[u], p.c[u] / p.c[u - 1] - 1.0)).filter(|x| x.0.is_finite() && x.1.is_finite()).collect();
    if x.len() < 40 {
        return 1.0;
    }
    let n = x.len() as f64;
    let (a, b) = (x.iter().map(|x| x.0).sum::<f64>() / n, x.iter().map(|x| x.1).sum::<f64>() / n);
    let slope = x.iter().map(|x| (x.0 - a) * (x.1 - b)).sum::<f64>() / x.iter().map(|x| (x.0 - a).powi(2)).sum::<f64>();
    0.6 * slope + 0.4
}

/// Addendum AO: the same book, each side multiplied so that both have the same beta and the total size does not change.
pub fn even_betas(world: &World, members: &[Vec<usize>], s: &Sleeve) -> Sleeve {
    let m = market(world, members);
    let w = (0..s.w.len())
        .map(|t| {
            let (mut size, mut b) = ([0.0; 2], [0.0; 2]);
            for &(i, x) in &s.w[t] {
                let k = (x < 0.0) as usize;
                size[k] += x.abs();
                b[k] += x.abs() * beta(&world.perps[i], &m, t);
            }
            if !(b[0] > 0.0 && b[1] > 0.0) {
                return s.w[t].clone();
            }
            let c = (size[0] + size[1]) / (size[0] / b[0] + size[1] / b[1]);
            s.w[t].iter().map(|&(i, x)| (i, x * c / b[(x < 0.0) as usize])).collect()
        })
        .collect();
    Sleeve::new(world, w)
}

/// Addendum AP: the same positions, held after a close only when the last `l` results of the book on paper add up to more than zero
/// (never before there are `l` of them).
pub fn follow(s: &Sleeve, paper: &[crate::crypto_trend::Day], l: usize) -> Sleeve {
    let first = paper.first().map_or(0, |d| idx(d.date));
    let mut w = vec![vec![]; s.w.len()];
    for (t, w) in w.iter_mut().enumerate().skip(first) {
        let k = t + 1 - first;
        if k >= l && k <= paper.len() && paper[k - l..k].iter().map(|d| d.net).sum::<f64>() > 0.0 {
            *w = s.w[t].clone();
        }
    }
    Sleeve { w, r: s.r.clone(), k: s.k.clone() }
}

/// S1: BTC and ETH at equal risk. `dir`: directions of a control book.
pub fn crypto_trend(world: &World, dir: Option<&[Vec<i8>]>) -> Sleeve {
    let n = world.members.len();
    let w = (0..n)
        .map(|t| {
            world.trend.iter().enumerate().filter(|(_, x)| t >= 1 && world.perps[x.0].c[t].is_finite() && world.perps[x.0].c[t - 1].is_finite()).filter_map(|(k, x)| {
                let d = dir.map_or(x.1[t], |d| d[k][t]) as f64;
                (d != 0.0 && x.2[t] > 0.0).then(|| (x.0, d * 0.01 / 2.0 / x.2[t]))
            }).collect()
        })
        .collect();
    Sleeve::new(world, w)
}

/// S4: metals, oil and US indices, a third of the risk each.
pub fn other_trend(world: &World, dir: Option<&[Vec<i8>]>) -> Sleeve {
    let (n, np) = (world.members.len(), world.perps.len());
    let size = |g: usize| ETFS.iter().filter(|e| e.1 == g).count() as f64;
    let w = (0..n)
        .map(|t| {
            world.etfs.iter().enumerate().filter_map(|(k, e)| {
                let d = dir.map_or(e.dir[t], |d| d[k][t]) as f64;
                (d != 0.0 && e.vol[t] > 0.0).then(|| (np + k, d * 0.01 / 3.0 / size(e.group) / e.vol[t]))
            }).collect()
        })
        .collect();
    Sleeve::new(world, w)
}

/// Addendum AS: an ETF always held; its risk is that of a trading day.
pub fn held(world: &World, etf: usize) -> Sleeve {
    let v = &world.etfs[etf].vol;
    Sleeve { w: vec![vec![(world.perps.len() + etf, 1.0)]; v.len()], r: vec![0.0; v.len()], k: v.iter().map(|v| if *v > 0.0 { 1.0 / v } else { 0.0 }).collect() }
}

/// Addendum AT: the same, but nothing while the ETF closes under its average of ten months.
pub fn held_above(world: &World, etf: usize) -> Sleeve {
    let mut s = held(world, etf);
    let c = &world.etfs[etf].c;
    let days: Vec<usize> = (0..c.len()).filter(|&t| c[t].is_finite()).collect();
    let up = crate::shares::above_average(&days.iter().map(|&t| c[t]).collect::<Vec<_>>());
    let mut k = 0;
    for t in 0..c.len() {
        while k < days.len() && days[k] <= t {
            k += 1;
        }
        if k == 0 || up[k - 1] != Some(true) {
            s.w[t].clear();
        }
    }
    s
}

/// Each sleeve at a daily volatility of `plan.sigma / √parts`; positions in units of the initial balance.
pub fn simulate(world: &World, sleeves: &[&Sleeve], parts: f64, plan: &crate::contract_book::Plan, from: NaiveDate, to: NaiveDate) -> (Vec<crate::crypto_trend::Day>, u32) {
    simulate_with(world, sleeves, parts, plan, from, to, &mut |_, _, _, _| {})
}

/// `simulate`, telling `trade` each order given at a day's close: (day, market, position before, position after).
pub fn simulate_with(world: &World, sleeves: &[&Sleeve], parts: f64, plan: &crate::contract_book::Plan, from: NaiveDate, to: NaiveDate, trade: &mut dyn FnMut(usize, usize, f64, f64)) -> (Vec<crate::crypto_trend::Day>, u32) {
    let (np, ne) = (world.perps.len(), world.etfs.len());
    let (from, to) = (idx(from), idx(to));
    let mut q = vec![0.0f64; np + ne];
    let mut live: Vec<usize> = vec![];
    let mut target = vec![0.0f64; np + ne];
    let (mut out, mut setup, mut stops) = (Vec::with_capacity(to + 1 - from), 0.0, 0u32);
    for t in from - 1..=to {
        let (mut gain, mut fund, mut cost, mut worst, mut drop) = (0.0, 0.0, 0.0, 0.0f64, 0.0f64);
        if t >= from {
            // markets that trade by day only: their worst price of the day is held against the account all day long
            let (mut etf, mut etf_worst) = (0.0, 0.0);
            let mut c: Vec<(f64, &[[f32; 3]; 24])> = Vec::with_capacity(live.len());
            for &i in &live {
                if i >= np {
                    let e = &world.etfs[i - np];
                    etf += q[i] * e.day[t][0];
                    etf_worst += (q[i] * e.day[t][1]).min(q[i] * e.day[t][2]).min(0.0);
                    fund += q[i].abs() * world.finance(q[i] > 0.0, t);
                } else if world.perps[i].c[t].is_finite() {
                    let f = world.perps[i].fund[t];
                    // unknown funding: a long pays the default rate, a short receives nothing
                    fund += plan.owed(q[i] * if f.is_finite() { f } else if q[i] > 0.0 { crate::crypto_trend::DEFAULT_FUNDING } else { 0.0 });
                    if let Some(h) = world.perps[i].hours.get(&t) {
                        c.push((q[i], h));
                    } else {
                        gain += q[i] * (world.perps[i].c[t] / world.perps[i].c[t - 1] - 1.0);
                    }
                }
            }
            let (mut high, mut last, mut out_at) = (0.0f64, 0.0, None);
            for h in 0..24 {
                let mut e = [0.0f64; 3];
                for (x, p) in &c {
                    for k in 0..3 {
                        e[k] += x * (p[h][k] as f64 - 1.0);
                    }
                }
                let low = e[0].min(e[1]).min(e[2]) + etf_worst;
                worst = worst.min(low);
                drop = drop.max(high - low);
                last = e[2];
                if high - low >= plan.stop {
                    // the hour at which the ETFs moved is unknown: a stopped account keeps their loss of the day, never a gain
                    last = (e[2] + etf.min(0.0)).min(high - plan.stop);
                    out_at = Some(h);
                    break;
                }
                high = high.max(e[2]);
            }
            gain += if out_at.is_some() { last } else { last + etf };
            if let Some(h) = out_at {
                fund *= (h + 1) as f64 / 24.0;
                cost += plan.stop_cost * live.iter().map(|&i| q[i].abs()).sum::<f64>();
                live.iter().for_each(|&i| q[i] = 0.0);
                worst = worst.min(gain - cost);
                stops += 1;
            } else {
                for &i in &live {
                    if i >= np {
                        q[i] *= 1.0 + world.etfs[i - np].day[t][0];
                    } else if world.perps[i].c[t].is_finite() {
                        q[i] *= world.perps[i].c[t] / world.perps[i].c[t - 1];
                    }
                }
            }
        }
        target.iter_mut().for_each(|x| *x = 0.0);
        for s in sleeves {
            for &(i, w) in &s.w[t] {
                target[i] += w * s.k[t] * plan.sigma / parts.sqrt();
            }
        }
        let scale = (plan.cap / target.iter().map(|x| x.abs()).sum::<f64>().max(1e-12)).min(1.0);
        live.clear();
        for i in 0..np + ne {
            let tg = target[i] * scale;
            let open = if i >= np { world.etfs[i - np].c[t].is_finite() } else { true };
            if open && (q[i] * tg < 0.0 || (q[i] == 0.0) != (tg == 0.0) || (q[i] - tg).abs() > 0.2 * tg.abs()) {
                cost += plan.cost * (tg - q[i]).abs();
                trade(t, i, q[i], tg);
                q[i] = tg;
            }
            if q[i] != 0.0 {
                live.push(i);
            }
        }
        if t < from {
            setup = cost;
            continue;
        }
        cost += std::mem::take(&mut setup);
        let f = fund.max(0.0);
        out.push(crate::crypto_trend::Day { date: date(t), net: gain - fund - cost, worst: worst - f, drop: drop + f, gross: live.iter().map(|&i| q[i].abs()).sum(), coins: live.len() as u32, fund, cost });
    }
    (out, stops)
}

/// Where a raw book's money comes from, per day of `days`: (funding received, price result, turnover).
pub fn parts(world: &World, s: &Sleeve, days: std::ops::RangeInclusive<usize>) -> [f64; 3] {
    let n = days.clone().count() as f64;
    let mut x = [0.0; 3];
    for t in days {
        for &(i, w) in s.w[t - 1].iter().filter(|x| x.0 < world.perps.len()) {
            let p = &world.perps[i];
            if p.c[t].is_finite() {
                x[0] -= w * Some(p.fund[t]).filter(|f| f.is_finite()).unwrap_or(0.0);
                x[1] += w * (p.c[t] / p.c[t - 1] - 1.0);
            }
        }
        let was: HashMap<usize, f64> = s.w[t - 1].iter().copied().collect();
        let is: HashMap<usize, f64> = s.w[t].iter().copied().collect();
        x[2] += is.iter().map(|(i, w)| (w - was.get(i).unwrap_or(&0.0)).abs()).sum::<f64>() + was.iter().filter(|(i, _)| !is.contains_key(i)).map(|(_, w)| w.abs()).sum::<f64>();
    }
    x.map(|v| v / n)
}

/// Addendum AD's observation: every day long the cheapest and short the dearest of several contracts on the same
/// asset, by their average funding of the past 7 days; `size` on each side.
pub fn same_asset(world: &World, contracts: &[usize], size: f64) -> Sleeve {
    let n = world.members.len();
    let w = (0..n)
        .map(|t| {
            let mut v: Vec<(f64, usize)> = contracts.iter().filter(|&&i| t >= 7 && world.perps[i].age[t] >= 7).map(|&i| (score(&world.perps[i], Score::Carry, t), i)).filter(|x| x.0.is_finite()).collect();
            v.sort_by(|a, b| b.0.total_cmp(&a.0));
            if v.len() < 2 { vec![] } else { vec![(v[0].1, size), (v[v.len() - 1].1, -size)] }
        })
        .collect();
    Sleeve { w, r: vec![0.0; n], k: vec![1.0; n] }
}

/// Control of S2 and S3: every coin gets the score of a random partner of the same month, kept as long as both
/// are members, so the ranks move as slowly as the real ones but say nothing about the coin.
pub fn swaps(members: &[Vec<usize>], rng: &mut crate::crypto_trend::Rng) -> Vec<HashMap<usize, usize>> {
    let mut m: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<HashMap<usize, usize>> = Vec::with_capacity(members.len());
    for t in 0..members.len() {
        if t > 0 && members[t] != members[t - 1] {
            let now: HashSet<usize> = members[t].iter().copied().collect();
            m.retain(|a, b| now.contains(a) && now.contains(b));
            let taken: HashSet<usize> = m.values().copied().collect();
            let mut free: Vec<usize> = members[t].iter().copied().filter(|b| !taken.contains(b)).collect();
            for i in (1..free.len()).rev() {
                free.swap(i, rng.below(i + 1));
            }
            for &a in &members[t] {
                if !m.contains_key(&a) {
                    m.insert(a, free.pop().unwrap());
                }
            }
        }
        out.push(m.clone());
    }
    out
}

/// Control of S1 and S4: independent random directions that change as often as the real ones.
pub fn random_dirs<'a>(real: impl Iterator<Item = &'a [i8]>, from: usize, rng: &mut crate::crypto_trend::Rng) -> Vec<Vec<i8>> {
    real.map(|d| {
        let p = (from..d.len()).filter(|&t| d[t] != d[t - 1]).count() as f64 / (d.len() - from) as f64;
        let mut s = if rng.below(2) == 0 { 1i8 } else { -1 };
        d.iter()
            .map(|_| {
                if (rng.below(1_000_000) as f64) < p * 1e6 {
                    s = -s;
                }
                s
            })
            .collect()
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract_book::PLAN;
    use crate::crypto_trend::Rng;

    /// twelve contracts over 40 days; contract i gains i × 0.1% a day and pays i × 0.01% of funding
    fn world() -> World {
        let n = 40;
        let perps: Vec<Perp> = (0..12)
            .map(|i| {
                let g = 1.0 + i as f64 * 0.001;
                let c: Vec<f64> = (0..n).map(|t| g.powi(t)).collect();
                let hours = (1..n as usize).map(|t| (t, Box::new([[g as f32, 1.0, g as f32]; 24]))).collect();
                Perp { sym: format!("C{i}USDT"), c, age: (1..=n as u32).collect(), qv30: vec![1e9; n as usize], spot: vec![true; n as usize], base: format!("C{i}"), cap: vec![1e9; n as usize], allowed: vec![true; n as usize], fund: vec![i as f64 * 1e-4; n as usize], hours, signal: None, venue: None, growth: vec![i as f64 * 0.1; n as usize], flow: vec![f64::NAN; n as usize], dollars: vec![f64::NAN; n as usize], volume: vec![1e9; n as usize], given: vec![] }
            })
            .collect();
        World { perps, members: vec![(0..12).collect(); n as usize], trend: vec![], etfs: vec![], tbill: vec![0.04; n as usize], risk: None, leave: ENTER }
    }

    #[test]
    fn contracts_map_to_coins() {
        let s: HashSet<String> = ["BTC", "SHIB", "MOG", "1INCH"].iter().map(|x| x.to_string()).collect();
        for (a, b) in [("BTCUSDT", Some("BTC")), ("1000SHIBUSDT", Some("SHIB")), ("1000000MOGUSDT", Some("MOG")), ("1INCHUSDT", Some("1INCH")), ("TSLAUSDT", None), ("BTCUSDC", None)] {
            assert_eq!(base_of(a, &s).as_deref(), b);
        }
    }

    #[test]
    fn a_reused_ticker_is_a_new_listing() {
        let dir = std::env::temp_dir().join(format!("q22-premia-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let day = |t: usize| date(t);
        let row = |t: usize, c: f64, q: f64| format!("LITUSDT,{},1,1,1,{c},{q}\n", day(t));
        // 60 days, 2 days without data, 20 days, then flat candles without volume, then another coin
        let body: String = (0..60).map(|t| row(t, 1.0, 9e6)).chain((62..82).map(|t| row(t, 1.1, 9e6))).chain((82..100).map(|t| row(t, 1.1, 0.0))).chain((100..140).map(|t| row(t, 6.0, 9e6))).collect();
        std::fs::write(dir.join("p.csv"), format!("h\n{body}")).unwrap();
        std::fs::write(dir.join("s.csv"), format!("h\nLITUSDT,LIT,{},1,1,1,1,1\n", day(70))).unwrap();
        let p = &load(&dir.join("p.csv"), &dir.join("s.csv")).unwrap()[0];
        assert_eq!((p.age[59], p.age[60], p.age[81], p.age[90], p.age[100], p.age[139]), (60, 0, 82, 0, 1, 40));
        assert!(p.c[90].is_nan() && p.spot[70] && !p.spot[71]);
        assert_eq!((p.qv30[110], p.qv30[129]), (0.0, 9e6));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_stopped_day_counts_the_loss_of_an_etf_once() {
        let n = 40;
        let mut w = world();
        let day: Vec<[f64; 3]> = (0..n).map(|t| if t == 35 { [-0.05, 0.0, -0.06] } else if t == 37 { [-0.01, 0.0, -0.04] } else { [0.0; 3] }).collect();
        w.etfs = vec![Etf { c: vec![1.0; n], day, dir: vec![1; n], vol: vec![0.01; n], group: 0 }];
        w.tbill = vec![-0.01; n];
        let plan = crate::contract_book::Plan { sigma: 0.01, ..PLAN };
        let (v, stops) = simulate(&w, &[&held(&w, 0)], 1.0, &plan, date(32), date(39));
        // 5% lost, not 3% + 5%; then a day that closed 1% lower after touching the stop: 3%. Out at 0.20%, in again at 0.10%
        assert_eq!(stops, 2);
        assert!((v[3].net + 0.05 + 0.003).abs() < 1e-12 && (v[5].net + 0.03 + 0.003).abs() < 1e-12, "{:?} {:?}", v[3], v[5]);
        assert!((v[3].worst + 0.06).abs() < 1e-12 && v[4].net == 0.0);
    }

    #[test]
    fn both_sides_get_the_same_beta() {
        // contract i moves 0.5 + 0.1 × i times as much as a market that goes up and down
        let n = 80;
        let mut w = world();
        w.members = vec![(0..12).collect(); n];
        for (i, p) in w.perps.iter_mut().enumerate() {
            let b = 0.5 + 0.1 * i as f64;
            let mut c = vec![1.0];
            (1..n).for_each(|t| c.push(c[t - 1] * (1.0 + b * if t % 2 == 0 { 0.02 } else { -0.018 })));
            (p.c, p.age, p.allowed, p.fund, p.signal) = (c, (1..=n as u32).collect(), vec![true; n], vec![0.0; n], None);
        }
        let m = market(&w, &w.members);
        assert!(m[0].is_nan() && (m[2] - 1.05 * 0.02).abs() < 1e-12);
        // slope b / 1.05, then 0.6 × slope + 0.4; too short a history: 1
        assert!((beta(&w.perps[3], &m, 70) - (0.6 * 0.8 / 1.05 + 0.4)).abs() < 1e-9 && beta(&w.perps[3], &m, 39) == 1.0);
        // four calm contracts bought, four nervous ones sold
        let s = Sleeve::new(&w, vec![(0..4).map(|i| (i, 0.125)).chain((8..12).map(|i| (i, -0.125))).collect(); n]);
        let e = even_betas(&w, &w.members, &s);
        let side = |x: &[(usize, f64)], k: f64| x.iter().filter(|y| y.1 * k > 0.0).map(|y| y.1.abs() * beta(&w.perps[y.0], &m, 70)).sum::<f64>();
        assert!(side(&s.w[70], -1.0) > 1.3 * side(&s.w[70], 1.0));
        assert!((side(&e.w[70], -1.0) - side(&e.w[70], 1.0)).abs() < 1e-12 && (e.w[70].iter().map(|x| x.1.abs()).sum::<f64>() - 1.0).abs() < 1e-12);
        // contracts of a side keep their proportions, and nothing changes while betas are unknown
        assert!((e.w[70][0].1 - e.w[70][3].1).abs() < 1e-12 && e.w[30] == s.w[30]);
    }

    #[test]
    fn a_book_that_follows_its_own_results() {
        let w = world();
        let s = cross_section(&w, &w.members, Score::Carry, None);
        // on paper from day 10: three losses, then gains larger than them, then losses again
        let paper: Vec<crate::crypto_trend::Day> = [-1.0, -1.0, -1.0, 2.0, 2.0, -5.0, 1.0]
            .iter()
            .enumerate()
            .map(|(k, x)| crate::crypto_trend::Day { date: date(10 + k), net: *x, worst: 0.0, drop: 0.0, gross: 0.0, coins: 0, fund: 0.0, cost: 0.0 })
            .collect();
        let f = follow(&s, &paper, 3);
        // sums of three: day 12 −3, day 13 0, day 14 +3, day 15 −1, day 16 −2; day 17 has no result yet
        let held: Vec<usize> = (0..40).filter(|&t| !f.w[t].is_empty()).collect();
        assert_eq!(held, [14]);
        // the scale that brings the book to its volatility does not see the pause
        assert!(f.w[14] == s.w[14] && f.k == s.k);
    }

    #[test]
    fn best_against_worst_thirty_percent() {
        let w = long_short((0..12).map(|i| (i as f64, i)).collect(), ENTER, &[]);
        assert_eq!(w.iter().filter(|x| x.1 > 0.0).map(|x| x.0).collect::<Vec<_>>(), vec![11, 10, 9, 8]);
        assert_eq!(w.iter().filter(|x| x.1 < 0.0).map(|x| x.0).collect::<Vec<_>>(), vec![3, 2, 1, 0]);
        assert!((w.iter().map(|x| x.1.abs()).sum::<f64>() - 1.0).abs() < 1e-12 && w.iter().map(|x| x.1).sum::<f64>().abs() < 1e-12);
        assert!(long_short((0..9).map(|i| (i as f64, i)).collect(), ENTER, &[]).is_empty(), "too few coins to rank");
        assert_eq!(long_short((0..12).map(|i| (if i < 3 { f64::NAN } else { i as f64 }, i)).collect(), ENTER, &[]).len(), 0);
    }

    #[test]
    fn momentum_buys_risers_and_carry_buys_low_funding() {
        let w = world();
        let (m, c) = (cross_section(&w, &w.members, Score::Momentum, None), cross_section(&w, &w.members, Score::Carry, None));
        // the seven tranches agree here, so the book equals one tranche
        assert!(m.w[20].iter().all(|&(i, x)| (x - if i >= 8 { 0.125 } else { -0.125 }).abs() < 1e-12 && !(4..8).contains(&i)), "{:?}", m.w[20]);
        assert!(c.w[20].iter().all(|&(i, x)| (x - if i >= 8 { -0.125 } else { 0.125 }).abs() < 1e-12));
        // book of the first day: one tranche of seven
        assert!((m.w[HOLD].iter().map(|x| x.1.abs()).sum::<f64>() - 1.0 / 7.0).abs() < 1e-12);
        // long 8..11, short 0..3: price +0.4% a day on each side's average gap of 8, funding −0.04%
        assert!((m.r[20] - 0.5 * (0.0095 - 0.0015 - 0.00095 + 0.00015)).abs() < 1e-9, "{}", m.r[20]);
    }

    #[test]
    fn a_simulated_day_adds_up() {
        let w = world();
        let mut s = cross_section(&w, &w.members, Score::Momentum, None);
        s.k.iter_mut().for_each(|k| *k = 100.0);
        let plan = crate::contract_book::Plan { sigma: 0.01, cap: 2.0, ..PLAN };
        let (v, stops) = simulate(&w, &[&s], 1.0, &plan, date(25), date(26));
        assert_eq!(stops, 0);
        // positions of 1.0× in total: opening costs 10 bp, then the raw return of the sleeve
        assert!((v[0].net - (s.r[25] - 0.001)).abs() < 1e-6, "{} {}", v[0].net, s.r[25]);
        assert!(v[0].worst < 0.0 && v[0].worst > -0.01, "shorts at their highs while longs are at theirs: {}", v[0].worst);
        assert!((v[1].gross - 1.0).abs() < 0.02 && v[1].cost == 0.0);
    }

    #[test]
    fn bybit_prices_pay_and_binance_funding_ranks() {
        let mut w = world();
        let n = w.perps[0].c.len();
        let before = cross_section(&w, &w.members, Score::Carry, None);
        // on Bybit every close is 1% higher from day 30 on, and the funding is reversed
        let tw: Vec<Twin> = (0..w.perps.len())
            .map(|i| Twin { on: vec![true; n], c: (0..n).map(|t| w.perps[i].c[t] * if t >= 30 { 1.01 } else { 1.0 }).collect(), volume: vec![if i == 1 { 1e6 } else { 1e9 }; n], rate: w.perps[i].fund.iter().map(|f| -f).collect() })
            .collect();
        let old: Vec<f64> = w.perps[0].fund.clone();
        let f = std::env::temp_dir().join("q22_bybit_hours_test.csv");
        std::fs::write(&f, "sym,ts,high,low,close\n").unwrap();
        let [all, known] = on_bybit(&mut w.perps, &tw, &f).unwrap();
        assert_eq!(w.perps[0].signal.as_ref().unwrap(), &old);
        assert_eq!(w.perps[0].fund[35], -old[35]);
        assert!(all[0][35] && known[0][35] && !all[1][35], "too little volume on Bybit");
        let after = cross_section(&w, &w.members, Score::Carry, None);
        assert_eq!(before.w[35], after.w[35], "same ranking");
        let jump: f64 = after.w[29].iter().map(|&(i, x)| x * (w.perps[i].c[30] / w.perps[i].c[29] - 1.0 + old_fund(&w, i, 30))).sum();
        assert!((after.r[30] - jump).abs() < 1e-12);
        // a coin about to leave Bybit, or absent from the upload, is not held
        let mut gone = tw.clone();
        gone[0].on[36] = false;
        gone[2].rate[35] = f64::NAN;
        let mut w = world();
        let [all, known] = on_bybit(&mut w.perps, &gone, &f).unwrap();
        assert!(all[0][34] && !all[0][35] && all[2][35] && !known[2][35]);
    }
    fn old_fund(w: &World, i: usize, t: usize) -> f64 {
        w.perps[i].signal.as_ref().unwrap()[t]
    }

    #[test]
    fn weights_by_risk() {
        // ten coins: 3 long, 3 short; the calm one gets the larger share
        let v: Vec<(f64, usize)> = (0..10).map(|i| (-(i as f64), i)).collect();
        let vol = |i: usize| if i == 0 { 0.02 } else if i == 9 { f64::NAN } else { 0.04 };
        let book = long_short(v, ENTER, &[]);
        let x: HashMap<usize, f64> = weigh_by_risk(book.clone(), vol).into_iter().collect();
        assert_eq!(x.len(), 6);
        assert!((x[&0] - 0.25).abs() < 1e-12 && (x[&1] - 0.125).abs() < 1e-12 && (x[&2] - 0.125).abs() < 1e-12);
        // without a volatility: the average weight of its side
        assert!([7, 8, 9].iter().all(|i| (x[i] + 0.5 / 3.0).abs() < 1e-12));
        let eq: HashMap<usize, f64> = weigh_by_risk(book.clone(), |_| 0.03).into_iter().collect();
        assert!(book.iter().all(|(i, w)| (eq[i] - w).abs() < 1e-12));
    }

    #[test]
    fn supply_growth_reads_unlocks_and_ignores_glitches() {
        let n = 800;
        let price: Vec<f64> = (0..n).map(|t| 1.0 + 0.5 * (t as f64 / 9.0).sin()).collect();
        let cap = |supply: &dyn Fn(usize) -> f64, price: &[f64]| -> Vec<f64> { (0..n).map(|t| supply(t) * price[t]).collect() };
        let flat = supply_growth(&cap(&|_| 5e6, &price), &price);
        assert!(flat[..365 + 3].iter().all(|x| x.is_nan()) && flat[368..].iter().all(|x| x.abs() < 1e-12), "the price alone never shows");
        // the supply doubles on day 500: ln 2 for exactly one year, seen four days later
        let two = supply_growth(&cap(&|t| if t < 500 { 5e6 } else { 1e7 }, &price), &price);
        assert!(two[502].abs() < 1e-12 && (two[503] - 2f64.ln()).abs() < 1e-12 && (two[799] - 2f64.ln()).abs() < 1e-12);
        // three wrong days, then four missing ones
        let mut c = cap(&|_| 5e6, &price);
        (600..603).for_each(|t| c[t] *= 2874.0);
        (610..614).for_each(|t| c[t] = f64::NAN);
        let g = supply_growth(&c, &price);
        assert!(g[600..=610].iter().all(|x| x.abs() < 1e-12) && g[613].is_nan() && g[618].abs() < 1e-12);
        // 1 old coin becomes 1000 new ones: price ÷1000, market cap unchanged; a year of history is lost, no false unlock
        let p2: Vec<f64> = (0..n).map(|t| if t < 400 { price[t] } else { price[t] / 1000.0 }).collect();
        let g = supply_growth(&cap(&|t| if t < 400 { 5e6 } else { 5e9 }, &p2), &p2);
        assert!(g[399].abs() < 1e-12 && g[403..400 + 365].iter().all(|x| x.is_nan()) && g[770].abs() < 1e-12);
        // a crash with an exploding supply is no redenomination: the market cap falls too (to 40%)
        let p3: Vec<f64> = (0..n).map(|t| if t < 500 { 1.0 } else { 0.0001 }).collect();
        let g = supply_growth(&cap(&|t| if t < 500 { 5e6 } else { 5e6 * 4000.0 }, &p3), &p3);
        assert!((g[510] - 4000f64.ln()).abs() < 1e-9);
    }

    #[test]
    fn a_coin_leaves_at_the_median_only() {
        // twenty coins, coin i at rank i: 6 long, 6 short, the median between ranks 9 and 10
        let at = |order: &[usize]| -> Vec<(f64, usize)> { order.iter().enumerate().map(|(r, &i)| (-(r as f64), i)).collect() };
        let id: Vec<usize> = (0..20).collect();
        let first = long_short(at(&id), 0.5, &[]);
        assert_eq!(first, long_short(at(&id), ENTER, &[]), "without a memory both rules agree");
        // coin 0 falls to rank 9 (still on its side), coin 1 to rank 10 (crossed), coin 19 rises to rank 11
        let mut o: Vec<usize> = (2..19).collect();
        o.insert(9, 0);
        o.insert(10, 1);
        o.insert(11, 19);
        let side = |x: &[(usize, f64)], s: f64| -> Vec<usize> {
            let mut v: Vec<usize> = x.iter().filter(|y| y.1 * s > 0.0).map(|y| y.0).collect();
            v.sort();
            v
        };
        let next = long_short(at(&o), 0.5, &first);
        assert_eq!(side(&next, 1.0), vec![0, 2, 3, 4, 5, 6, 7], "coin 0 stays, coin 1 leaves, 6 and 7 enter");
        assert!(side(&next, -1.0).contains(&19) && !side(&next, -1.0).contains(&1));
        assert!((next.iter().filter(|x| x.1 > 0.0).map(|x| x.1).sum::<f64>() - 0.5).abs() < 1e-12 && next.iter().map(|x| x.1).sum::<f64>().abs() < 1e-12);
        // the old rule forgets
        assert_eq!(side(&long_short(at(&o), ENTER, &first), 1.0), vec![2, 3, 4, 5, 6, 7]);
        // an odd number of coins: the one in the middle belongs to nobody
        let odd: Vec<usize> = (0..21).collect();
        assert!(!side(&long_short(at(&odd), 0.5, &[(10, 0.1)]), 1.0).contains(&10) && !side(&long_short(at(&odd), 0.5, &[(10, -0.1)]), -1.0).contains(&10));
    }

    #[test]
    fn volatility_skips_holes_and_restarts_with_a_new_listing() {
        let n = 80;
        let mut c: Vec<f64> = (0..n).map(|t| if t % 2 == 0 { 1.0 } else { 1.01 }).collect();
        let mut age: Vec<u32> = (1..=n as u32).collect();
        let v = volatility(&c, &age);
        assert!(v[29].is_nan() && (v[30] - 0.01).abs() < 2e-4 && (v[79] - 0.01).abs() < 2e-4);
        c[50] = f64::NAN;
        let h = volatility(&c, &age);
        assert!((50..80).all(|t| (h[t] - 0.01).abs() < 2e-4), "a missing price does not erase the volatility");
        (40..n).for_each(|t| age[t] = (t - 39) as u32);
        assert!(volatility(&c, &age)[41..70].iter().all(|x| x.is_nan()));
    }

    #[test]
    fn a_late_book_trades_yesterdays_signal() {
        let mut w = world();
        // funding changes order on day 20: the cheapest contracts become the dearest
        for i in 0..12 {
            (20..40).for_each(|t| w.perps[i].fund[t] = (11 - i) as f64 * 1e-3);
        }
        let (now, late) = (cross_section(&w, &w.members, Score::Carry, None), cross_section_late(&w, &w.members, Score::Carry, None, 1));
        assert!((8..39).all(|t| late.w[t + 1] == now.w[t]) && late.w[20] != now.w[20]);
    }

    #[test]
    fn uncredited_funding_costs_exactly_what_was_due() {
        let w = world();
        // carry shorts C8..C11, which pay 0.08–0.11% a day, and is long C0..C3, which pay 0–0.03%
        let mut s = cross_section(&w, &w.members, Score::Carry, None);
        s.k.iter_mut().for_each(|k| *k = 100.0);
        let day = |credit: f64| simulate(&w, &[&s], 1.0, &crate::contract_book::Plan { sigma: 0.01, cap: 2.0, credit, ..PLAN }, date(25), date(25)).0[0];
        let (all, none) = (day(1.0), day(0.0));
        assert!((all.fund + 0.5 * (0.00095 - 0.00015)).abs() < 1e-9, "{}", all.fund);
        assert!((none.fund - 0.5 * 0.00015).abs() < 1e-9 && (all.net - none.net - 0.5 * 0.00095).abs() < 1e-9);
    }

    #[test]
    fn the_stop_is_never_filled_better_than_its_level() {
        let mut w = world();
        // the four longs crash 20% in hour 5 and recover fully by the end of the hour
        for i in 8..12 {
            let g = w.perps[i].c[1] as f32;
            w.perps[i].hours.get_mut(&25).unwrap()[5] = [g, 0.8, g];
        }
        let mut s = cross_section(&w, &w.members, Score::Momentum, None);
        s.k.iter_mut().for_each(|k| *k = 100.0);
        let plan = crate::contract_book::Plan { sigma: 0.01, cap: 2.0, ..PLAN };
        let (v, stops) = simulate(&w, &[&s], 1.0, &plan, date(25), date(25));
        assert_eq!(stops, 1);
        assert!(v[0].worst < -0.09 && v[0].drop > 0.09, "{:?}", v[0]);
        assert!(v[0].net < 0.004 - 0.03 - 0.002 + 1e-4, "{}", v[0].net);
    }

    #[test]
    fn the_contracts_low_cap_rule_closes_a_coin() {
        let mut w = world();
        let dir = std::env::temp_dir().join(format!("q22-caps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // C11 falls below 100 M$ on day 30; C10 has no value after day 20; the others keep theirs
        let body: String = (0..12).flat_map(|i| (0..40).filter(move |t| i != 10 || *t <= 20).map(move |t| format!("C{i},{},{}\n", date(t), if i == 11 && t >= 30 { 9e7 } else { 2e8 }))).collect();
        std::fs::write(dir.join("c.csv"), format!("base,date,cap\n{body}")).unwrap();
        w.perps.iter_mut().for_each(|p| p.cap = vec![f64::NAN; 40]);
        load_caps(&dir.join("c.csv"), &mut w.perps).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        assert!(w.perps[11].allowed[29] && !w.perps[11].allowed[30] && w.perps[10].allowed[27] && !w.perps[10].allowed[28]);
        let s = cross_section(&w, &w.members, Score::Momentum, None);
        assert!(s.w[29].iter().any(|x| x.0 == 11) && !s.w[30].iter().any(|x| x.0 == 11));
    }

    #[test]
    fn the_flow_is_what_the_impatient_side_bought_minus_what_it_sold() {
        // 10 M$ a day; one day of +2 M$ (6 bought, 4 sold) every other day, −1 M$ otherwise, one unknown day
        let n = 45;
        let mut net: Vec<f64> = (0..n).map(|t| if t % 2 == 0 { 2.0 } else { -1.0 }).collect();
        net[36] = f64::NAN;
        let (flow, dollars) = taker_flow(&net, &vec![10.0; n]);
        assert!(dollars[..6].iter().all(|x| x.is_nan()) && dollars[36..43].iter().all(|x| x.is_nan()));
        assert_eq!((dollars[6], dollars[7], dollars[43]), (4.0 * 2.0 - 3.0, 3.0 * 2.0 - 4.0, 3.0 * 2.0 - 4.0));
        let (a, b) = ((12.0f64 / 8.0).ln(), (9.0f64 / 11.0).ln());
        let sd = ((a - b) * (a - b) / 4.0 * 30.0 / 29.0).sqrt();
        assert!(flow[28].is_nan() && (flow[30] - (75.0f64 / 65.0).ln() / sd).abs() < 1e-12);
    }

    #[test]
    fn the_ten_rankings() {
        let mut p = world().perps.remove(3);
        let r: Vec<f64> = (0..40).map(|t| [0.01, -0.02, 0.005, 0.0][t % 4] + if t == 20 { 0.3 } else { 0.0 }).collect();
        (1..40).for_each(|t| p.c[t] = p.c[t - 1] * (1.0 + r[t]));
        p.volume = (0..40).map(|t| 1e6 * (t + 1) as f64).collect();
        let at = |r: Ranking, t: usize| rank(&p, r)[t];
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * b.abs().max(1e-9), "{a} {b}");
        let w = &r[10..=39];
        let m = w.iter().sum::<f64>() / 30.0;
        let k = |n: i32| w.iter().map(|x| (x - m).powi(n)).sum::<f64>() / 30.0;
        near(at(Ranking::Mom3w, 39), p.c[39] / p.c[18] - 1.0);
        near(at(Ranking::Calm, 39), -k(2));
        near(at(Ranking::Wild, 39), k(2));
        near(at(Ranking::Max, 39), r[20]);
        near(at(Ranking::Skew, 39), -k(3) / k(2).powf(1.5));
        near(at(Ranking::Illiq, 39), (10..=39).map(|t| r[t].abs() / p.volume[t]).sum::<f64>() / 30.0);
        near(at(Ranking::Follow, 39), r[39]);
        near(at(Ranking::Revert, 38), -r[38]);
        assert_eq!((at(Ranking::Small, 39), at(Ranking::Quiet, 39)), (-1e9, -1e9));
        // the first return exists on the second day, so thirty of them on the 31st
        assert!(at(Ranking::Calm, 29).is_nan() && at(Ranking::Calm, 30).is_finite() && at(Ranking::Mom3w, 20).is_nan() && at(Ranking::Mom3w, 21).is_finite());
        p.c[25] = f64::NAN;
        for r in [Ranking::Calm, Ranking::Max, Ranking::Skew, Ranking::Illiq] {
            assert!(rank(&p, r)[39].is_nan(), "{r:?}");
        }
    }

    #[test]
    fn a_book_that_never_changes_is_all_standing_positions() {
        let mut w = world();
        let days = 10..=39usize;
        // the second contract may be held from day 25 on only: it is still a standing position
        w.perps[2].allowed[..25].fill(false);
        let hold = |t: usize| if t < 25 { vec![(1, 0.5)] } else { vec![(1, 0.5), (2, -0.5)] };
        let mut s = Sleeve { w: (0..40).map(hold).collect(), r: vec![0.0; 40], k: vec![1.0; 40] };
        let (total, standing) = standing_part(&w, &s, &w.members, 1.0, days.clone());
        assert!(total != 0.0 && (total - standing).abs() < 1e-12);
        // the same contract held one day in two: half of its weight stands, the rest is timing
        s.w.iter_mut().enumerate().for_each(|(t, x)| *x = if t % 2 == 0 { vec![(1, 1.0)] } else { vec![] });
        let r = |t: usize| w.perps[1].c[t] / w.perps[1].c[t - 1] - 1.0 - w.perps[1].fund[t];
        let (total, standing) = standing_part(&w, &s, &w.members, 1.0, days.clone());
        assert!((standing - 0.5 * days.clone().map(r).sum::<f64>()).abs() < 1e-12);
        assert!((total - days.filter(|t| (t - 1) % 2 == 0).map(r).sum::<f64>()).abs() < 1e-12);
    }

    #[test]
    fn a_contract_is_in_the_zone_from_its_entry_to_the_day_before_its_exit() {
        let w = world();
        let dir = std::env::temp_dir().join(format!("q22-zone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sym = |i: usize| w.perps[i].sym.as_str();
        // the first contract stays 5 days, comes back on day 20 for good; the second is known to Bybit as X until day 9, then as Y
        std::fs::write(dir.join("z.csv"), format!("contract,from,to,notice\nA,{},{},u\nA,{},,u\nY,{},{},u\n", date(3), date(8), date(20), date(5), date(12))).unwrap();
        let body: String = (0..40).map(|t| format!("{},{},A,1,1,0\n{},{},{},1,1,0\n", sym(0), date(t), sym(1), date(t), if t < 10 { "X" } else { "Y" })).collect();
        std::fs::write(dir.join("t.csv"), format!("sym,date,bybit,close,quote_volume,rate\n{body}")).unwrap();
        let z = load_zone(&dir.join("z.csv"), &dir.join("t.csv"), &w.perps).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
        let days = |i: usize| (0..40).filter(|&t| z[i][t]).collect::<Vec<_>>();
        assert_eq!(days(0), [3, 4, 5, 6, 7].into_iter().chain(20..40).collect::<Vec<_>>());
        assert_eq!((days(1), days(2).len()), (vec![10, 11], 0));
    }

    #[test]
    fn control_partners_are_a_permutation_that_lasts() {
        let mut w = world();
        let keep: Vec<usize> = (0..11).collect();
        w.members[20..].iter_mut().for_each(|m| *m = keep.clone());
        w.members[0] = vec![];
        let s = swaps(&w.members, &mut Rng(5));
        let mut v: Vec<usize> = s[10].values().copied().collect();
        v.sort_unstable();
        assert_eq!(v, (0..12).collect::<Vec<_>>());
        let mut v: Vec<usize> = s[30].values().copied().collect();
        v.sort_unstable();
        assert_eq!(v, keep);
        assert!(keep.iter().filter(|a| s[10][a] == s[30][a]).count() >= 9, "only the pairs that lost a member change");
    }
}
