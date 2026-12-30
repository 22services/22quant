//! `q22 fetch-fixings` (Addendum AZ): seven currencies against the dollar in five-minute steps, made of FXCM's public one-minute candles
//! (bid and ask) and, for the months after them, of Exness's public ticks.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate, NaiveDateTime};
use futures::StreamExt;

use crate::perp_fetch::Archive;

pub const PAIRS: [&str; 7] = ["EURUSD", "GBPUSD", "USDJPY", "USDCHF", "USDCAD", "AUDUSD", "NZDUSD"];
const YEARS: std::ops::RangeInclusive<i32> = 2012..=2026;

/// Five minutes of a pair, from the first to the last price inside them.
#[derive(Clone, Copy)]
struct Step {
    bid: f64,
    ask: f64,
    /// of the middle of bid and ask
    low: f64,
    high: f64,
    bid_end: f64,
    ask_end: f64,
}

#[derive(Default)]
struct Steps(BTreeMap<i64, (i64, i64, Option<Step>)>);

impl Steps {
    /// One quote or candle at second `ts`; candles may come in any order, and twice.
    fn add(&mut self, ts: i64, s: Step) {
        let e = self.0.entry(ts.div_euclid(300) * 300).or_insert((i64::MAX, i64::MIN, None));
        match &mut e.2 {
            None => e.2 = Some(s),
            Some(x) => {
                (x.low, x.high) = (x.low.min(s.low), x.high.max(s.high));
                if ts < e.0 {
                    (x.bid, x.ask) = (s.bid, s.ask);
                }
                if ts > e.1 {
                    (x.bid_end, x.ask_end) = (s.bid_end, s.ask_end);
                }
            }
        }
        (e.0, e.1) = (e.0.min(ts), e.1.max(ts));
    }
    fn write(&self, to: &Path) -> Result<()> {
        let tmp = to.with_extension("part");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        writeln!(f, "time,bid,ask,low,high,bid_end,ask_end")?;
        for (t, (_, _, s)) in &self.0 {
            let s = s.unwrap();
            writeln!(f, "{t},{},{},{:.6},{:.6},{},{}", s.bid, s.ask, s.low, s.high, s.bid_end, s.ask_end)?;
        }
        f.flush()?;
        Ok(std::fs::rename(tmp, to)?)
    }
}

/// "05/13/2012 21:01:00.000,bid open,high,low,close,ask open,high,low,close"
fn candle(l: &str) -> Option<(i64, Step)> {
    let mut p = l.trim().split(',');
    let t = NaiveDateTime::parse_from_str(p.next()?, "%m/%d/%Y %H:%M:%S%.f").ok()?.and_utc().timestamp();
    let v: Vec<f64> = p.map(|x| x.parse().unwrap_or(f64::NAN)).collect();
    (v.len() == 8 && v.iter().all(|x| x.is_finite() && *x > 0.0)).then(|| (t, Step { bid: v[0], ask: v[4], low: (v[2] + v[6]) / 2.0, high: (v[1] + v[5]) / 2.0, bid_end: v[3], ask_end: v[7] }))
}

pub async fn fetch(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    for pair in PAIRS {
        let to = out.join(format!("{pair}.csv"));
        if to.exists() {
            println!("{pair}: already there");
            continue;
        }
        let weeks: Vec<(i32, u32)> = YEARS.flat_map(|y| (1..=53).map(move |w| (y, w))).collect();
        let a = &a;
        let mut got = futures::stream::iter(weeks).map(|(y, w)| async move { (y, w, a.get(&format!("https://candledata.fxcorporate.com/m1/{pair}/{y}/{w}.csv.gz")).await) }).buffer_unordered(12);
        let (mut steps, mut files, mut missing) = (Steps::default(), 0, vec![]);
        while let Some((y, w, r)) = got.next().await {
            let z = match r {
                Err(e) if e.to_string().contains("404") => {
                    missing.push(format!("{y}/{w}"));
                    continue;
                }
                r => r?,
            };
            let mut raw = vec![];
            flate2::read::MultiGzDecoder::new(&z[..]).read_to_end(&mut raw).with_context(|| format!("{pair} {y}/{w}"))?;
            raw.retain(|b| *b != 0);
            String::from_utf8_lossy(&raw).lines().filter_map(candle).for_each(|(t, s)| steps.add(t, s));
            files += 1;
        }
        missing.sort();
        steps.write(&to)?;
        println!("{pair}: {files} weeks, {} five-minute steps; not in the archive: {}", steps.0.len(), missing.join(" "));
    }
    Ok(())
}

/// Weights of ICE's dollar index (https://www.ice.com/publicdocs/ICE_USDX_Brochure.pdf ). The krona (4.2%) is not in FXCM's archive: its
/// weight goes to the euro.
const DOLLAR: [(&str, f64); 5] = [("EURUSD", -0.576 - 0.042), ("USDJPY", 0.136), ("GBPUSD", -0.119), ("USDCAD", 0.091), ("USDCHF", 0.036)];

/// The dollar index of each minute, from the first and the last middle price of its five pairs. A pair without a candle in a minute keeps its
/// last price for ten minutes at most.
fn dollar_index(v: &[BTreeMap<i64, Step>]) -> Vec<(i64, Step)> {
    let mut last: Vec<Option<(i64, f64)>> = vec![None; v.len()];
    let times: std::collections::BTreeSet<i64> = v.iter().flat_map(|x| x.keys().copied()).collect();
    times.into_iter().filter_map(|t| {
        let (mut open, mut close, mut whole) = (50.14348112f64, 50.14348112f64, true);
        for ((m, l), (_, w)) in v.iter().zip(&mut last).zip(&DOLLAR) {
            let (a, b) = match m.get(&t) {
                Some(s) => ((s.bid + s.ask) / 2.0, (s.bid_end + s.ask_end) / 2.0),
                None => match l.filter(|x| t - x.0 <= 600) {
                    Some((_, p)) => (p, p),
                    None => { whole = false; continue }
                },
            };
            if m.contains_key(&t) {
                *l = Some((t, b));
            }
            (open, close) = (open * a.powf(*w), close * b.powf(*w));
        }
        whole.then(|| (t, Step { bid: open, ask: open, low: open.min(close), high: open.max(close), bid_end: close, ask_end: close }))
    }).collect()
}

/// `q22 fetch-dollar` (Addendum BF): the dollar index every five minutes since 2012, built minute by minute from FXCM's public candles of five
/// pairs, in `DXY.csv`.
pub async fn dollar(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let to = out.join("DXY.csv");
    if to.exists() {
        println!("DXY: already there");
        return Ok(());
    }
    let a = &Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let weeks: Vec<(i32, u32)> = YEARS.flat_map(|y| (1..=53).map(move |w| (y, w))).collect();
    let mut got = futures::stream::iter(weeks)
        .map(|(y, w)| async move {
            let one = |pair: &'static str| async move {
                let z = match a.get(&format!("https://candledata.fxcorporate.com/m1/{pair}/{y}/{w}.csv.gz")).await {
                    Err(e) if e.to_string().contains("404") => return Ok(None),
                    r => r?,
                };
                let mut raw = vec![];
                flate2::read::MultiGzDecoder::new(&z[..]).read_to_end(&mut raw).with_context(|| format!("{pair} {y}/{w}"))?;
                raw.retain(|b| *b != 0);
                anyhow::Ok(Some(String::from_utf8_lossy(&raw).lines().filter_map(candle).collect::<BTreeMap<_, _>>()))
            };
            let v = futures::future::try_join_all(DOLLAR.iter().map(|x| one(x.0))).await?;
            anyhow::Ok(match v.into_iter().collect::<Option<Vec<_>>>() {
                Some(v) => (y, w, Some(tokio::task::spawn_blocking(move || dollar_index(&v)).await?)),
                None => (y, w, None),
            })
        })
        .buffer_unordered(6);
    let (mut steps, mut weeks, mut missing) = (Steps::default(), 0, vec![]);
    while let Some(r) = got.next().await {
        match r? {
            (_, _, Some(v)) => {
                v.into_iter().for_each(|(t, s)| steps.add(t, s));
                weeks += 1;
            }
            (y, w, None) => missing.push(format!("{y}/{w}")),
        }
    }
    missing.sort();
    steps.write(&to)?;
    println!("DXY: {weeks} weeks, {} five-minute steps; not in the archive: {}", steps.0.len(), missing.join(" "));
    Ok(())
}

/// Months of Exness's ticks, `EURUSD_exness.csv`: "Exness","EURUSD","2026-05-01 00:00:00.123Z",bid,ask
pub async fn ticks(out: &Path, months: &[String]) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(300)).build()?);
    for pair in PAIRS {
        let to = out.join(format!("{pair}_exness.csv"));
        if to.exists() {
            println!("{pair} (Exness): already there");
            continue;
        }
        let mut steps = Steps::default();
        for m in months {
            let (y, k) = m.split_once('-').context("a month is written 2026-05")?;
            let z = a.get(&format!("https://ticks.ex2archive.com/ticks/{pair}/{y}/{k}/Exness_{pair}_{y}_{k}.zip")).await?;
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z)).with_context(|| format!("{pair} {m}"))?;
            let mut n = 0u64;
            for l in BufReader::new(zip.by_index(0)?).lines() {
                let l = l?;
                let p: Vec<&str> = l.split(',').map(|x| x.trim_matches('"')).collect();
                let Some(t) = p.get(2).and_then(|t| NaiveDateTime::parse_from_str(t.trim_end_matches('Z'), "%Y-%m-%d %H:%M:%S%.f").ok()) else { continue };
                let (Some(b), Some(s)) = (p.get(3).and_then(|x| x.parse::<f64>().ok()), p.get(4).and_then(|x| x.parse::<f64>().ok())) else { continue };
                let mid = (b + s) / 2.0;
                steps.add(t.and_utc().timestamp(), Step { bid: b, ask: s, low: mid, high: mid, bid_end: b, ask_end: s });
                n += 1;
            }
            println!("{pair} {m} (Exness): {n} ticks");
        }
        steps.write(&to)?;
    }
    Ok(())
}

/// Second of "2026-05-01 00:00:00.123Z", without a date library: there are hundreds of millions of them.
fn second(s: &[u8]) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.iter().try_fold(0i64, |v, c| c.is_ascii_digit().then(|| v * 10 + (c - b'0') as i64));
    let d = chrono::NaiveDate::from_ymd_opt(n(0, 4)? as i32, n(5, 7)? as u32, n(8, 10)? as u32)?;
    Some(d.signed_duration_since(chrono::NaiveDate::default()).num_days() * 86_400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}

/// Ticks of a file of the archive, a day or a month, as five-minute steps.
fn unzip(z: Vec<u8>) -> Result<(u64, Steps)> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z))?;
    let (mut r, mut l, mut n, mut steps) = (BufReader::with_capacity(1 << 20, zip.by_index(0)?), vec![], 0u64, Steps::default());
    while { l.clear(); r.read_until(b'\n', &mut l)? } > 0 {
        let mut p = l.split(|b| *b == b',').map(|x| x.trim_ascii()).map(|x| x.strip_prefix(b"\"").unwrap_or(x)).map(|x| x.strip_suffix(b"\"").unwrap_or(x)).skip(2);
        let (Some(t), Some(b), Some(s)) = (p.next().and_then(second), p.next(), p.next()) else { continue };
        let f = |x: &[u8]| std::str::from_utf8(x).ok()?.parse::<f64>().ok().filter(|x| *x > 0.0);
        let (Some(b), Some(s)) = (f(b), f(s)) else { continue };
        let mid = (b + s) / 2.0;
        steps.add(t, Step { bid: b, ask: s, low: mid, high: mid, bid_end: b, ask_end: s });
        n += 1;
    }
    Ok((n, steps))
}

/// Files of the archive that bring a file which ends on `last` up to the day before `today`: finished months whole (the archive drops their
/// days), the days of the running month one by one.
fn missing(last: NaiveDate, today: NaiveDate) -> Vec<String> {
    let mut out = vec![];
    for d in last.iter_days().skip(1).take_while(|d| *d < today) {
        let (y, m) = (d.year(), d.month());
        let f = if (y, m) == (today.year(), today.month()) { format!("{y}/{m:02}/{:02}/_{y}_{m:02}_{:02}", d.day(), d.day()) } else { format!("{y}/{m:02}/_{y}_{m:02}") };
        if out.last() != Some(&f) {
            out.push(f);
        }
    }
    out
}

/// Addendum BE: brings the five-minute steps in `file` up to yesterday, from the first of `from`'s month on when there is no file yet.
pub async fn recent(file: &Path, symbol: &str, from: NaiveDate, today: NaiveDate) -> Result<()> {
    let mut all = Steps::default();
    if file.exists() {
        for l in std::fs::read_to_string(file)?.lines().skip(1) {
            let v: Vec<f64> = l.split(',').map(str::parse).collect::<Result<_, _>>().with_context(|| l.to_string())?;
            anyhow::ensure!(v.len() == 7, "{l}");
            all.0.insert(v[0] as i64, (v[0] as i64, v[0] as i64, Some(Step { bid: v[1], ask: v[2], low: v[3], high: v[4], bid_end: v[5], ask_end: v[6] })));
        }
    }
    let last = all.0.keys().next_back().and_then(|t| chrono::DateTime::from_timestamp(*t, 0)).map_or(from.with_day(1).unwrap().pred_opt().unwrap(), |t| t.date_naive());
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(600)).build()?);
    let mut new = 0;
    for f in missing(last, today) {
        let (dir, end) = f.split_once("_").unwrap();
        match a.get(&format!("https://ticks.ex2archive.com/ticks/{symbol}/{dir}Exness_{symbol}_{end}.zip")).await {
            // no file: a weekend, a holiday, or not there yet
            Err(e) if e.to_string().contains("404") => {}
            r => {
                let z = r?;
                all.0.extend(tokio::task::spawn_blocking(move || unzip(z)).await?.with_context(|| f.clone())?.1.0);
                new += 1;
            }
        }
    }
    if new > 0 {
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d)?;
        }
        all.write(file)?;
    }
    Ok(())
}

/// `q22 fetch-cfd` (Addendum BB): Exness's public ticks of an index or of gold, month after month, as five-minute steps in `<symbol>_cfd.csv`.
/// Months already there are kept: the file is written once, when all of them have been read.
pub async fn cfd(out: &Path, symbol: &str, from: (i32, u32), to: (i32, u32)) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let file = out.join(format!("{symbol}_cfd.csv"));
    if file.exists() {
        println!("{symbol}: already there");
        return Ok(());
    }
    let a = &Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(600)).build()?);
    let months: Vec<(i32, u32)> = (from.0..=to.0).flat_map(|y| (1..=12).map(move |m| (y, m))).filter(|x| *x >= from && *x <= to).collect();
    let mut got = futures::stream::iter(months)
        .map(|(y, m)| async move {
            let z = match a.get(&format!("https://ticks.ex2archive.com/ticks/{symbol}/{y}/{m:02}/Exness_{symbol}_{y}_{m:02}.zip")).await {
                Err(e) if e.to_string().contains("404") => return Ok((y, m, 0u64, Steps::default())),
                r => r?,
            };
            let (n, steps) = tokio::task::spawn_blocking(move || unzip(z)).await?.with_context(|| format!("{y}-{m:02}"))?;
            anyhow::Ok((y, m, n, steps))
        })
        .buffered(2);
    let (mut all, mut ticks, mut missing) = (Steps::default(), 0u64, vec![]);
    while let Some(r) = got.next().await {
        let (y, m, n, s) = r?;
        if n == 0 {
            missing.push(format!("{y}-{m:02}"));
        }
        ticks += n;
        all.0.extend(s.0);
    }
    all.write(&file)?;
    println!("{symbol}: {ticks} ticks, {} five-minute steps; not in the archive: {}", all.0.len(), missing.join(" "));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_of_a_tick() {
        let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f").unwrap().and_utc().timestamp();
        for s in ["2026-05-01 00:00:00.123", "2020-02-29 23:59:59.999", "2017-01-01 22:05:07"] {
            assert_eq!(second(format!("{s}Z").as_bytes()), Some(t(s)));
        }
        assert!(second(b"Timestamp").is_none() && second(b"").is_none());
    }

    #[test]
    fn dollar_from_its_pairs() {
        let step = |a: f64, b: f64| Step { bid: a - 0.001, ask: a + 0.001, low: a.min(b), high: a.max(b), bid_end: b, ask_end: b };
        // 1 January 2012 is no matter: 1.30 $ for a euro, 80 yen, 1.55 $ for a pound, 1.02 Canadian dollars, 0.94 francs
        let p = [1.30, 80.0, 1.55, 1.02, 0.94];
        let mut v: Vec<BTreeMap<i64, Step>> = p.iter().map(|x| BTreeMap::from([(0, step(*x, *x)), (60, step(*x, *x))])).collect();
        v[0].insert(60, step(1.30, 1.31));
        v[4].remove(&60);
        let x = dollar_index(&v);
        let level = 50.14348112 * 1.30f64.powf(-0.618) * 80f64.powf(0.136) * 1.55f64.powf(-0.119) * 1.02f64.powf(0.091) * 0.94f64.powf(0.036);
        assert_eq!(x.len(), 2);
        assert!((x[0].1.bid - level).abs() < 1e-9 && (x[1].1.bid - level).abs() < 1e-9);
        // a dearer euro lowers the dollar, and a pair without a candle keeps its last price
        assert!((x[1].1.bid_end / level - (1.31f64 / 1.30).powf(-0.618)).abs() < 1e-9 && x[1].1.low == x[1].1.bid_end && x[1].1.high == x[1].1.bid);
        // but not for more than ten minutes
        (0..5).for_each(|i| { v[i].insert(1200, step(p[i], p[i])); });
        v[4].remove(&1200);
        assert_eq!(dollar_index(&v).len(), 2);
    }

    #[test]
    fn files_that_are_missing() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(missing(d(2026, 10, 31), d(2027, 1, 3)), ["2026/11/_2026_11", "2026/12/_2026_12", "2027/01/01/_2027_01_01", "2027/01/02/_2027_01_02"]);
        assert_eq!(missing(d(2027, 1, 2), d(2027, 1, 4)), ["2027/01/03/_2027_01_03"]);
        assert!(missing(d(2027, 1, 3), d(2027, 1, 4)).is_empty() && missing(d(2027, 1, 4), d(2027, 1, 4)).is_empty());
    }

    #[test]
    fn five_minutes_from_candles_in_any_order() {
        let c = |l: &str| candle(l).unwrap();
        let mut s = Steps::default();
        for l in ["05/13/2012 21:06:00.000,1.2920,1.2930,1.2910,1.2925,1.2922,1.2932,1.2912,1.2927\r", "05/13/2012 21:05:00.000,1.2910,1.2915,1.2900,1.2920,1.2912,1.2917,1.2902,1.2922", "05/13/2012 21:09:00.000,1.2925,1.2926,1.2921,1.2922,1.2927,1.2928,1.2923,1.2924"] {
            let (t, x) = c(l);
            s.add(t, x);
        }
        let (t, (_, _, x)) = s.0.iter().next().unwrap();
        let x = x.unwrap();
        assert_eq!((s.0.len(), *t), (1, 1_336_943_100));
        assert_eq!((x.bid, x.ask, x.bid_end, x.ask_end), (1.2910, 1.2912, 1.2922, 1.2924));
        assert!((x.low - 1.2901).abs() < 1e-9 && (x.high - 1.2931).abs() < 1e-9);
        assert!(candle("DateTime,BidOpen,BidHigh").is_none());
    }
}
