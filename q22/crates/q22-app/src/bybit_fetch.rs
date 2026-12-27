//! `q22 fetch-bybit`: data of Addendum AE. Which contracts traded on Bybit on which day (Bybit's own public archive),
//! and their prices, volume and funding (`rogerdehe/klines-bybit` on Hugging Face, MIT licence).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, NaiveDate};
use futures::StreamExt;
use parquet::column::reader::ColumnReader;
use parquet::file::reader::{FileReader, SerializedFileReader};
use q22_research::crypto_trend::{date, idx};
use q22_research::premia::{self, CapRule};

use crate::perp_fetch::Archive;

pub const CALENDAR: &str = "https://public.bybit.com/trading/";
const HISTORY: &str = "https://huggingface.co/datasets/rogerdehe/klines-bybit/resolve/main/";
const TREE: &str = "https://huggingface.co/api/datasets/rogerdehe/klines-bybit/tree/main/";
/// tickers that differ by more than a multiple of 10; the price decides whether they are right
const RENAMED: [(&str, &str); 9] = [("BEAMX", "BEAM"), ("BROCCOLI714", "BROCCOLI"), ("LAYER", "SOLAYER"), ("NEIRO", "NEIROCTO"), ("TST", "TSTBSC"), ("牛来", "NIULAI"), ("PUMP", "PUMPFUN"), ("PUMP", "PUMPBTC"), ("DODOX", "DODO")];

/// Every name Bybit may give to Binance's contract, with (price on Bybit) / (price on Binance).
pub fn names(sym: &str) -> Vec<(String, f64)> {
    let s = sym.trim_end_matches("USDT");
    let (coin, unit) = [("1000000", 1e6), ("1000", 1e3), ("1M", 1e6)].iter().find_map(|(p, m)| Some((s.strip_prefix(p).filter(|c| !c.is_empty())?, *m))).unwrap_or((s, 1.0));
    let mut coins = vec![coin.to_string()];
    coins.extend(RENAMED.iter().filter(|r| r.0 == coin).map(|r| r.1.to_string()));
    let mut out = vec![(sym.to_string(), 1.0)];
    for c in coins {
        out.push((format!("{c}USDT"), 1.0 / unit));
        for k in 1..=7 {
            let m = 10u64.pow(k);
            out.push((format!("{m}{c}USDT"), m as f64 / unit));
            out.push((format!("{c}{m}USDT"), m as f64 / unit));
        }
    }
    let mut seen = HashSet::new();
    out.retain(|x| seen.insert(x.0.clone()));
    out
}

/// A candle file: (open time in seconds, [open, high, low, close, volume]).
fn candles(z: Vec<u8>) -> Result<Vec<(i64, [f64; 5])>> {
    let r = SerializedFileReader::new(bytes::Bytes::from(z))?;
    let mut out = vec![];
    for g in 0..r.num_row_groups() {
        let g = r.get_row_group(g)?;
        let n = g.metadata().num_rows() as usize;
        let mut t: Vec<i64> = vec![];
        let mut v: [Vec<f64>; 5] = Default::default();
        for k in 0..6 {
            let (mut def, mut got) = (vec![], 0);
            match g.get_column_reader(k)? {
                ColumnReader::Int64ColumnReader(mut c) if k == 0 => {
                    while got < n {
                        match c.read_records(n, Some(&mut def), None, &mut t)?.0 { 0 => break, m => got += m }
                    }
                }
                ColumnReader::DoubleColumnReader(mut c) if k > 0 => {
                    while got < n {
                        match c.read_records(n, Some(&mut def), None, &mut v[k - 1])?.0 { 0 => break, m => got += m }
                    }
                }
                _ => return Err(anyhow!("unexpected column {k}")),
            }
            let len = if k == 0 { t.len() } else { v[k - 1].len() };
            if len != n {
                return Err(anyhow!("column {k}: {len} values for {n} rows"));
            }
        }
        out.extend((0..n).map(|i| (t[i] / 1_000_000_000, [v[0][i], v[1][i], v[2][i], v[3][i], v[4][i]])));
    }
    Ok(out)
}

fn day_of(ts: i64) -> usize {
    (ts.div_euclid(86_400) - date(0).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() / 86_400).max(0) as usize
}

pub async fn run(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(120)).build()?);
    let t0 = std::time::Instant::now();
    let mut perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    premia::load_caps(&out.join("marketcap_filled.csv"), &mut perps)?;
    let n = perps[0].c.len();

    // 1. the contracts of the book, and the months in which they are needed
    let mut need: BTreeSet<(usize, i32, u32)> = BTreeSet::new();
    for rule in [CapRule::Known, CapRule::KnownOrUnknown] {
        premia::allow(&mut perps, rule);
        for (t, m) in premia::allowed_universe(&perps).0 {
            for k in 0..2 {
                let x = date(t + 1) + chrono::Months::new(k);
                need.extend(m.iter().map(|&i| (i, x.year(), x.month())));
            }
        }
    }
    let who: BTreeSet<usize> = need.iter().map(|x| x.0).collect();

    // 2. Bybit's calendar
    let links = |z: &[u8]| -> Vec<String> { String::from_utf8_lossy(z).split("href=\"").skip(1).filter_map(|s| s.split('"').next()).map(str::to_string).collect() };
    let exist: HashSet<String> = links(&a.get(CALENDAR).await?).iter().filter_map(|s| s.strip_suffix('/').map(str::to_string)).collect();
    let pairs: Vec<(usize, String, f64)> = who.iter().flat_map(|&i| names(&perps[i].sym).into_iter().filter(|x| exist.contains(&x.0)).map(move |(b, m)| (i, b, m))).collect();
    let twins: BTreeSet<String> = pairs.iter().map(|x| x.1.clone()).collect();
    let got: Vec<Result<(String, Vec<usize>)>> = futures::stream::iter(twins.iter().cloned())
        .map(|b| {
            let a = a.clone();
            async move {
                let z = a.get(&format!("{CALENDAR}{b}/")).await?;
                Ok((b.clone(), links(&z).iter().filter_map(|s| s.strip_prefix(b.as_str())?.strip_suffix(".csv.gz")?.parse::<NaiveDate>().ok()).map(idx).filter(|t| *t < n).collect()))
            }
        })
        .buffer_unordered(16)
        .collect()
        .await;
    let calendar: HashMap<String, HashSet<usize>> = got.into_iter().map(|r| r.map(|(b, v)| (b, v.into_iter().collect()))).collect::<Result<_>>()?;
    println!("  {} contracts of the book, {} names on Bybit, {} contract-days in its archive ({:.0} s)", who.len(), twins.len(), calendar.values().map(|v| v.len()).sum::<usize>(), t0.elapsed().as_secs_f64());

    // 3. the uploaded history
    let mut have: HashSet<String> = HashSet::new();
    for d in ["futures/1d", "futures/1h"] {
        let mut cursor = String::new();
        loop {
            let r = a.0.get(format!("{TREE}{d}?limit=1000{cursor}")).send().await?.error_for_status()?;
            let next = r.headers().get("link").and_then(|l| l.to_str().ok()).and_then(|l| l.split("cursor=").nth(1)).and_then(|l| l.split(['>', '&']).next()).map(|c| format!("&cursor={c}"));
            let j: Vec<serde_json::Value> = serde_json::from_slice(&r.bytes().await?)?;
            have.extend(j.iter().filter_map(|x| x["path"].as_str().map(str::to_string)));
            match next { Some(c) => cursor = c, None => break }
        }
    }
    let path = |b: &str, k: usize| format!("futures/{}/{}_USDT_USDT{}.parquet", ["1d", "1h", "1h"][k], b.trim_end_matches("USDT"), ["", "-funding_rate", ""][k]);
    let absent: Vec<&String> = twins.iter().filter(|b| !have.contains(&path(b, 0))).collect();
    let no_rate: Vec<&String> = twins.iter().filter(|b| have.contains(&path(b, 0)) && !have.contains(&path(b, 1))).collect();
    let files: Vec<(String, usize)> = twins.iter().flat_map(|b| (0..3).map(move |k| (b.clone(), k))).filter(|(b, k)| have.contains(&path(b, *k))).collect();
    let nf = files.len();
    let mut st = futures::stream::iter(files)
        .map(|(b, k)| {
            let (a, u) = (a.clone(), format!("{HISTORY}{}", path(&b, k)));
            async move {
                let z = a.get(&u).await?;
                Ok::<_, anyhow::Error>((b, k, tokio::task::spawn_blocking(move || candles(z)).await?.with_context(|| u)?))
            }
        })
        .buffer_unordered(12);
    // close and dollar volume of each day; funding paid in (00:00, 24:00]; hours
    let mut daily: HashMap<String, BTreeMap<usize, (f64, f64)>> = HashMap::new();
    let mut rate: HashMap<String, BTreeMap<usize, f64>> = HashMap::new();
    let mut hours: HashMap<String, Vec<(i64, [f64; 5])>> = HashMap::new();
    let mut end = 0;
    while let Some(r) = st.next().await {
        let (b, k, v) = r?;
        match k {
            0 => {
                daily.insert(b, v.iter().filter(|x| x.1[4] > 0.0).map(|x| (day_of(x.0), (x.1[3], x.1[4] * x.1[3]))).collect());
            }
            1 => {
                end = end.max(v.last().map_or(0, |x| day_of(x.0 - 1)));
                let m = rate.entry(b).or_default();
                v.iter().for_each(|x| *m.entry(day_of(x.0 - 1)).or_default() += x.1[0]);
            }
            _ => {
                hours.insert(b, v);
            }
        }
    }
    println!("  {nf} files read, funding up to {}; not in the upload: {} ({:.0} s)", date(end), absent.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "), t0.elapsed().as_secs_f64());
    println!("  candles but no funding: {no_rate:?}");

    // 4. day by day, the name whose price has agreed with Binance's (median gap of seven days within 3%)
    let mut body = String::from("sym,date,bybit,close,quote_volume,rate\n");
    let mut chosen: HashMap<(usize, usize), (String, f64)> = HashMap::new();
    let (mut rows, mut blind, mut refused, mut no_file, mut holes) = (0, 0, 0, 0, 0);
    for &i in &who {
        let mine: Vec<(&String, f64)> = pairs.iter().filter(|x| x.0 == i).map(|x| (&x.1, x.2)).collect();
        for t in 0..n {
            let mut best: Option<(f64, &String, f64)> = None;
            let mut seen = false;
            for (b, m) in &mine {
                let d = daily.get(*b);
                let filed = calendar[*b].contains(&t);
                let traded = filed || d.is_some_and(|d| d.contains_key(&t));
                if !traded {
                    continue;
                }
                seen = true;
                no_file += (!filed) as usize;
                let mut g: Vec<f64> = (t.saturating_sub(6)..=t).filter_map(|u| Some((d?.get(&u)?.0 / m / perps[i].c[u] - 1.0).abs())).filter(|g| g.is_finite()).collect();
                g.sort_by(|a, b| a.total_cmp(b));
                // nothing to compare: only the very same name is believed
                let gap = if g.is_empty() { if **b == perps[i].sym { 0.03 } else { 1.0 } } else { g[g.len() / 2] };
                if gap <= 0.03 && best.is_none_or(|x| gap < x.0) {
                    best = Some((gap, b, *m));
                    blind += g.is_empty() as usize;
                }
            }
            let Some((_, b, m)) = best else {
                refused += seen as usize;
                continue;
            };
            let f = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x}"));
            let d = daily.get(b).and_then(|d| d.get(&t));
            // the last day of the upload is unfinished
            let r = rate.get(b).filter(|r| t < end && r.keys().next().is_some_and(|a| *a <= t)).map(|r| r.get(&t).copied());
            holes += (d.is_none() || r.is_none_or(|r| r.is_none())) as usize;
            body += &format!("{},{},{b},{},{},{}\n", perps[i].sym, date(t), f(d.map(|d| d.0 / m)), f(d.map(|d| d.1)), f(r.flatten()));
            chosen.insert((i, t), (b.clone(), m));
            rows += 1;
        }
    }
    std::fs::write(out.join("bybit_daily.csv"), body)?;
    println!("  {rows} contract-days on Bybit; {holes} without a price or a funding rate in the upload; {blind} accepted by name alone; {refused} refused by the price check; {no_file} known to the upload but not to Bybit's archive");

    let mut w = std::io::BufWriter::new(std::fs::File::create(out.join("bybit_1h.csv"))?);
    writeln!(w, "sym,ts,high,low,close")?;
    let mut k = 0;
    for &i in &who {
        let mut v: BTreeMap<i64, [f64; 3]> = BTreeMap::new();
        for b in pairs.iter().filter(|x| x.0 == i).map(|x| &x.1).collect::<BTreeSet<_>>() {
            for (ts, x) in hours.get(b).into_iter().flatten() {
                let t = day_of(*ts);
                let Some((_, m)) = chosen.get(&(i, t)).filter(|c| c.0 == *b) else { continue };
                let d = date(t);
                if need.contains(&(i, d.year(), d.month())) {
                    v.insert(*ts, [x[1] / m, x[2] / m, x[3] / m]);
                }
            }
        }
        for (t, x) in v {
            writeln!(w, "{},{t},{},{},{}", perps[i].sym, x[0], x[1], x[2])?;
            k += 1;
        }
    }
    w.flush()?;
    println!("✓ {k} hourly candles ({:.0} s)", t0.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bybit_names_and_units() {
        let has = |s: &str, b: &str, m: f64| names(s).iter().any(|x| x.0 == b && (x.1 / m - 1.0).abs() < 1e-12);
        assert!(has("1000SHIBUSDT", "SHIB1000USDT", 1.0) && has("1000SATSUSDT", "10000SATSUSDT", 10.0) && has("1MBABYDOGEUSDT", "1000000BABYDOGEUSDT", 1.0));
        assert!(has("TURBOUSDT", "1000TURBOUSDT", 1000.0) && has("NEIROUSDT", "1000NEIROCTOUSDT", 1000.0) && has("LAYERUSDT", "SOLAYERUSDT", 1.0) && has("1INCHUSDT", "1INCHUSDT", 1.0));
    }

    #[test]
    fn a_payment_at_midnight_closes_the_day_before() {
        let midnight = date(100).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        assert_eq!((day_of(midnight), day_of(midnight - 1), day_of(midnight + 8 * 3600 - 1)), (100, 99, 100));
    }
}
