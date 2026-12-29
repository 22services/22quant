//! `q22 fetch-fixings` (Addendum AZ): seven currencies against the dollar in five-minute steps, made of FXCM's public one-minute candles
//! (bid and ask) and, for the months after them, of Exness's public ticks.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::NaiveDateTime;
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

/// Months of Exness's ticks, `EURUSD_exness.csv`: "Exness","EURUSD","2026-05-01 00:00:00.123Z",bid,ask
pub async fn ticks(out: &Path, months: &[String]) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(300)).build()?);
    for pair in &PAIRS[..3] {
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

#[cfg(test)]
mod tests {
    use super::*;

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
