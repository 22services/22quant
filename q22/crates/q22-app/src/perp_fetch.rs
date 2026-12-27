//! `q22 fetch-perps`: data of Addendum AC. Binance's public archive of USDT perpetuals (daily candles of
//! every contract, hourly candles and funding of those that enter the universe) and seven ETFs.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, NaiveDate};
use futures::StreamExt;
use q22_research::premia;

pub const TRADFI: [&str; 7] = ["XAUUSDT", "XAGUSDT", "CLUSDT", "BZUSDT", "SPYUSDT", "QQQUSDT", "IWMUSDT"];
const ROOT: &str = "data/futures/um/monthly";

#[derive(Clone)]
struct Archive(reqwest::Client);

impl Archive {
    async fn get(&self, u: &str) -> Result<Vec<u8>> {
        let mut wait = 1;
        loop {
            match self.0.get(u).send().await {
                Ok(r) if r.status().is_success() => match r.bytes().await {
                    Ok(b) => return Ok(b.to_vec()),
                    Err(e) if wait > 32 => return Err(e.into()),
                    Err(_) => {}
                },
                Ok(r) if matches!(r.status().as_u16(), 401 | 403 | 404 | 451) => return Err(anyhow!("{u}: {}", r.status())),
                _ if wait > 32 => return Err(anyhow!("{u}: gave up")),
                _ => {}
            }
            tokio::time::sleep(Duration::from_secs(wait)).await;
            wait *= 2;
        }
    }
    async fn list(&self, prefix: String, tag: &str) -> Result<Vec<String>> {
        let (mut names, mut marker) = (vec![], String::new());
        loop {
            let b = self.get(&format!("https://s3-ap-northeast-1.amazonaws.com/data.binance.vision?delimiter=/&prefix={prefix}&marker={marker}")).await?;
            let x = String::from_utf8_lossy(&b).to_string();
            names.extend(x.split(&format!("<{tag}>")).skip(1).filter_map(|s| s.split('<').next()).map(str::to_string));
            if !x.contains("<IsTruncated>true") {
                return Ok(names);
            }
            marker = x.split("<NextMarker>").nth(1).and_then(|s| s.split('<').next()).unwrap_or_default().to_string();
        }
    }
    /// the zip files directly under each prefix
    async fn zips(&self, prefixes: Vec<(String, String)>) -> Result<Vec<(String, String)>> {
        let v: Vec<Result<Vec<_>>> = futures::stream::iter(prefixes).map(|(s, p)| async move { Ok(self.list(p, "Key").await?.into_iter().filter(|k| k.ends_with(".zip")).map(|k| (s.clone(), k)).collect()) }).buffer_unordered(32).collect().await;
        Ok(v.into_iter().collect::<Result<Vec<_>>>()?.concat())
    }
    /// download, unzip, hand every line (split at commas) to `f`
    async fn each(&self, files: Vec<(String, String)>, f: impl FnMut(&str, &[&str])) -> Result<usize> {
        self.read(files, false, f).await
    }
    /// the same, for files that may not exist
    async fn each_found(&self, files: Vec<(String, String)>, f: impl FnMut(&str, &[&str])) -> Result<usize> {
        self.read(files, true, f).await
    }
    async fn read(&self, files: Vec<(String, String)>, optional: bool, mut f: impl FnMut(&str, &[&str])) -> Result<usize> {
        let mut n = 0;
        let mut st = futures::stream::iter(files).map(|(s, k)| async move { (self.get(&format!("https://data.binance.vision/{k}")).await, s, k) }).buffer_unordered(48);
        while let Some((r, s, k)) = st.next().await {
            let z = match r {
                Err(e) if optional && e.to_string().contains("404") => continue,
                r => r?,
            };
            n += 1;
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z)).with_context(|| k.clone())?;
            let mut txt = String::new();
            std::io::Read::read_to_string(&mut zip.by_index(0)?, &mut txt)?;
            txt.lines().for_each(|l| f(&s, &l.split(',').collect::<Vec<_>>()));
        }
        Ok(n)
    }
}

fn ms_date(ms: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms).unwrap().date_naive()
}

pub async fn run(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let t0 = std::time::Instant::now();
    // 1. every contract, daily
    let p = format!("{ROOT}/klines/");
    let syms: Vec<String> = a.list(p.clone(), "Prefix").await?.iter().filter_map(|s| s.strip_prefix(&p)?.strip_suffix('/').map(str::to_string)).filter(|s| s.ends_with("USDT")).collect();
    let files = a.zips(syms.iter().map(|s| (s.clone(), format!("{p}{s}/1d/"))).collect()).await?;
    let mut rows: BTreeMap<(String, NaiveDate), String> = BTreeMap::new();
    let n = a
        .each(files, |s, x| {
            // open_time, open, high, low, close, volume, close_time, quote_volume, ... (newer files have a header)
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                rows.insert((s.to_string(), ms_date(t)), format!("{},{},{},{},{}", x[1], x[2], x[3], x[4], x[7]));
            }
        })
        .await?;
    // the monthly files miss a few days that the daily files have (26–28 February and 1–2 April 2022, mostly)
    let holes: Vec<(String, NaiveDate)> = rows
        .keys()
        .zip(rows.keys().skip(1))
        .filter(|(a, b)| a.0 == b.0 && (2..=5).contains(&(b.1 - a.1).num_days()))
        .flat_map(|(a, b)| (1..(b.1 - a.1).num_days()).map(|k| (a.0.clone(), a.1 + chrono::Duration::days(k))))
        .collect();
    let one = |s: &str, d: NaiveDate, step: &str| format!("data/futures/um/daily/klines/{s}/{step}/{s}-{step}-{d}.zip");
    let filled = a
        .each_found(holes.iter().map(|(s, d)| (s.clone(), one(s, *d, "1d"))).collect(), |s, x| {
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                rows.insert((s.to_string(), ms_date(t)), format!("{},{},{},{},{}", x[1], x[2], x[3], x[4], x[7]));
            }
        })
        .await?;
    println!("  {} days missing from the monthly files, {filled} found in the daily ones", holes.len());
    let body: String = rows.iter().map(|((s, d), r)| format!("{s},{d},{r}\n")).collect();
    std::fs::write(out.join("perp_daily.csv"), format!("sym,date,open,high,low,close,quote_volume\n{body}"))?;
    println!("✓ {} contracts, {n} files, {} daily candles ({:.0} s)", syms.len(), rows.len(), t0.elapsed().as_secs_f64());

    // 2. who enters the universe, and when (the month chosen for and the following one, for positions still held)
    let perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    let mut need: BTreeSet<(String, String)> = ["BTCUSDT", "ETHUSDT"].iter().flat_map(|s| (2020..=2026).flat_map(move |y| (1..=12).map(move |m| (s.to_string(), format!("{y}-{m:02}"))))).collect();
    for (t, m) in premia::universe(&perps) {
        let d = q22_research::crypto_trend::date(t + 1);
        for k in 0..2 {
            let x = d + chrono::Months::new(k);
            need.extend(m.iter().map(|&i| (perps[i].sym.clone(), format!("{}-{:02}", x.year(), x.month()))));
        }
    }
    let used: Vec<String> = need.iter().map(|x| x.0.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    println!("  {} contracts enter the universe", used.len());

    // 3. their hours and funding
    let files: Vec<_> = a.zips(used.iter().map(|s| (s.clone(), format!("{p}{s}/1h/"))).collect()).await?;
    let files: Vec<_> = files.into_iter().filter(|(s, k)| k.strip_suffix(".zip").is_some_and(|k| need.contains(&(s.clone(), k[k.len() - 7..].to_string())))).collect();
    let mut hours: BTreeMap<String, BTreeMap<i64, String>> = BTreeMap::new();
    let n = a
        .each(files, |s, x| {
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                hours.entry(s.to_string()).or_default().insert(t / 1000, format!("{},{},{}", x[2], x[3], x[4]));
            }
        })
        .await?;
    let missing: Vec<(String, String)> = holes.iter().filter(|(s, d)| need.contains(&(s.clone(), format!("{}-{:02}", d.year(), d.month())))).map(|(s, d)| (s.clone(), one(s, *d, "1h"))).collect();
    a.each_found(missing, |s, x| {
        if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
            hours.entry(s.to_string()).or_default().insert(t / 1000, format!("{},{},{}", x[2], x[3], x[4]));
        }
    })
    .await?;
    let mut w = std::io::BufWriter::new(std::fs::File::create(out.join("perp_1h.csv"))?);
    use std::io::Write;
    writeln!(w, "sym,ts,high,low,close")?;
    for (s, h) in &hours {
        for (t, r) in h {
            writeln!(w, "{s},{t},{r}")?;
        }
    }
    w.flush()?;
    println!("✓ {n} files, {} hourly candles ({:.0} s)", hours.values().map(|h| h.len()).sum::<usize>(), t0.elapsed().as_secs_f64());

    let who: HashSet<String> = used.iter().cloned().chain(TRADFI.iter().map(|s| s.to_string())).collect();
    let files = a.zips(who.iter().map(|s| (s.clone(), format!("{ROOT}/fundingRate/{s}/"))).collect()).await?;
    let mut fund: BTreeMap<(String, NaiveDate), f64> = BTreeMap::new();
    let n = a
        .each(files, |s, x| {
            // the payment at 00:00 belongs to the day that ends
            if let (Some(Ok(t)), Some(Ok(r))) = (x.first().map(|t| t.parse::<i64>()), x.get(2).map(|r| r.parse::<f64>())) {
                *fund.entry((s.to_string(), ms_date(t - 60_000))).or_default() += r;
            }
        })
        .await?;
    let body: String = fund.iter().map(|((s, d), r)| format!("{s},{d},{r:.8}\n")).collect();
    std::fs::write(out.join("perp_funding.csv"), format!("sym,date,rate\n{body}"))?;
    println!("✓ {n} files, {} contract-days of funding ({:.0} s)", fund.len(), t0.elapsed().as_secs_f64());

    // 4. the ETFs behind the firm's gold, silver, oil and index perpetuals
    let http = reqwest::Client::builder().user_agent("Mozilla/5.0").build()?;
    let mut csv = String::from("sym,date,open,high,low,close,adjclose\n");
    for t in premia::ETFS.iter().map(|x| x.0) {
        let v: serde_json::Value = http.get(format!("https://query2.finance.yahoo.com/v8/finance/chart/{t}?period1=1420070400&period2=1798156800&interval=1d&events=div,splits")).send().await?.error_for_status()?.json().await?;
        let r = &v["chart"]["result"][0];
        let (q, adj) = (&r["indicators"]["quote"][0], &r["indicators"]["adjclose"][0]["adjclose"]);
        let mut n = 0;
        for (i, ts) in r["timestamp"].as_array().into_iter().flatten().enumerate() {
            let g = |k: &str| q[k][i].as_f64();
            if let (Some(ts), Some(o), Some(h), Some(l), Some(c), Some(a)) = (ts.as_i64(), g("open"), g("high"), g("low"), g("close"), adj[i].as_f64()) {
                let d = chrono::DateTime::from_timestamp(ts, 0).unwrap().with_timezone(&chrono_tz::America::New_York).date_naive();
                csv.push_str(&format!("{t},{d},{o},{h},{l},{c},{a}\n"));
                n += 1;
            }
        }
        println!("✓ {t:<4} {n} days");
    }
    std::fs::write(out.join("etf_daily.csv"), csv)?;
    Ok(())
}
