//! `q22 fetch-perps`: data of Addendum AC. Binance's public archive of USDT perpetuals (daily candles of
//! every contract, hourly candles and funding of those that enter the universe) and seven ETFs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::{Datelike, NaiveDate};
use futures::StreamExt;
use q22_research::premia;

pub const TRADFI: [&str; 7] = ["XAUUSDT", "XAGUSDT", "CLUSDT", "BZUSDT", "SPYUSDT", "QQQUSDT", "IWMUSDT"];
const ROOT: &str = "data/futures/um/monthly";

#[derive(Clone)]
pub struct Archive(pub reqwest::Client);

impl Archive {
    pub async fn get(&self, u: &str) -> Result<Vec<u8>> {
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
    /// Bytes `from..=to` of a file, empty when it ends before `from`.
    pub async fn range(&self, u: &str, from: usize, to: usize) -> Result<Vec<u8>> {
        let mut wait = 1;
        loop {
            match self.0.get(u).header("Range", format!("bytes={from}-{to}")).send().await {
                Ok(r) if r.status().as_u16() == 416 => return Ok(vec![]),
                Ok(r) if r.status().as_u16() == 206 => {
                    if let Ok(b) = r.bytes().await {
                        return Ok(b.to_vec());
                    }
                }
                Ok(r) if matches!(r.status().as_u16(), 200 | 401 | 403 | 404 | 451) => return Err(anyhow!("{u}: {}", r.status())),
                _ => {}
            }
            if wait > 32 {
                return Err(anyhow!("{u}: gave up"));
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

/// The last day of the daily candles.
fn end_of(perps: &[premia::Perp]) -> NaiveDate {
    q22_research::crypto_trend::date(perps[0].c.len() - 1)
}

/// `now`: also the days since the last monthly file, up to yesterday.
pub async fn run(out: &Path, now: bool) -> Result<()> {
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
    if now {
        let end = rows.keys().map(|k| k.1).max().context("no candle")?;
        let live: Vec<String> = rows.keys().filter(|k| k.1 == end).map(|k| k.0.clone()).collect();
        let days: Vec<NaiveDate> = end.iter_days().skip(1).take_while(|d| *d < chrono::Utc::now().date_naive()).collect();
        let files = live.iter().flat_map(|s| days.iter().map(|d| (s.clone(), one(s, *d, "1d"))).collect::<Vec<_>>()).collect();
        let mut count: BTreeMap<NaiveDate, usize> = BTreeMap::new();
        a.each_found(files, |s, x| {
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                *count.entry(ms_date(t)).or_default() += 1;
                rows.insert((s.to_string(), ms_date(t)), format!("{},{},{},{},{}", x[1], x[2], x[3], x[4], x[7]));
            }
        })
        .await?;
        // a day is published during the next morning: one that nine contracts out of ten do not have yet is left out
        let whole = days.iter().take_while(|d| count.get(d).is_some_and(|n| 10 * n >= 9 * live.len())).last().copied().unwrap_or(end);
        rows.retain(|k, _| k.1 <= whole);
        println!("  {} contracts still trading; days added after {end}: up to {whole}", live.len());
    }
    let body: String = rows.iter().map(|((s, d), r)| format!("{s},{d},{r}\n")).collect();
    std::fs::write(out.join("perp_daily.csv"), format!("sym,date,open,high,low,close,quote_volume\n{body}"))?;
    println!("✓ {} contracts, {n} files, {} daily candles ({:.0} s)", syms.len(), rows.len(), t0.elapsed().as_secs_f64());

    // 2. who enters the universe, and when (the month chosen for and the following one, for positions still held)
    let perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    let year = end_of(&perps).year();
    let mut need: BTreeSet<(String, String)> = ["BTCUSDT", "ETHUSDT"].iter().flat_map(|s| (2020..=year).flat_map(move |y| (1..=12).map(move |m| (s.to_string(), format!("{y}-{m:02}"))))).collect();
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
    Ok(())
}

/// The ETFs behind the firm's gold, silver, oil and index perpetuals (Addendum AC).
pub async fn etfs(out: &Path) -> Result<()> {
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

/// `q22 fetch-flow` (Addendum AK): net taker flow of every real coin's perpetual on Binance, day by day: dollars bought minus
/// dollars sold by the impatient side, from the daily candles (their eleventh column is what impatient buyers paid).
pub async fn flow(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let t0 = std::time::Instant::now();
    let perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    let syms: Vec<&str> = perps.iter().filter(|p| !p.base.is_empty()).map(|p| p.sym.as_str()).collect();
    let files = a.zips(syms.iter().map(|s| (s.to_string(), format!("{ROOT}/klines/{s}/1d/"))).collect()).await?;
    println!("  {} contracts, {} monthly files", syms.len(), files.len());
    let mut net: BTreeMap<(String, NaiveDate), (f64, f64)> = BTreeMap::new();
    let mut put = |s: &str, x: &[&str]| {
        if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
            let v = |k: usize| x[k].parse::<f64>().unwrap_or(f64::NAN);
            net.insert((s.to_string(), ms_date(t)), (2.0 * v(10) - v(7), v(7)));
        }
    };
    let n = a.each(files, &mut put).await?;
    // days the monthly files miss: the daily ones
    let (mut holes, mut last) = (vec![], None::<(String, NaiveDate)>);
    for l in std::fs::read_to_string(out.join("perp_daily.csv"))?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').take(2).collect();
        let k = (r[0].to_string(), r[1].parse::<NaiveDate>()?);
        if last.as_ref().is_none_or(|x| x.0 != k.0) && !syms.contains(&r[0]) {
            continue;
        }
        holes.push(k.clone());
        last = Some(k);
    }
    holes.retain(|k| !net.contains_key(k));
    let files = holes.iter().map(|(s, d)| (s.clone(), format!("data/futures/um/daily/klines/{s}/1d/{s}-1d-{d}.zip"))).collect();
    let mut put = |s: &str, x: &[&str]| {
        if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
            let v = |k: usize| x[k].parse::<f64>().unwrap_or(f64::NAN);
            net.insert((s.to_string(), ms_date(t)), (2.0 * v(10) - v(7), v(7)));
        }
    };
    let filled = a.each_found(files, &mut put).await?;
    let odd = net.values().filter(|x| !(x.0.abs() <= x.1 * (1.0 + 1e-9))).count();
    let body: String = net.iter().map(|((s, d), x)| format!("{s},{d},{:.2},{:.2}\n", x.0, x.1)).collect();
    std::fs::write(out.join("perp_flow.csv"), format!("sym,date,net,volume\n{body}"))?;
    println!("✓ {n} files, {} contract-days, {} days missing from the monthly files of which {filled} found; {odd} impossible values ({:.0} s)", net.len(), holes.len(), t0.elapsed().as_secs_f64());
    Ok(())
}

/// `q22 fetch-market-caps`: Coin Metrics' community API, estimated market cap of every coin with a perpetual.
/// A value is kept only if the same source's price that day is within 10% of Binance's close.
pub async fn market_caps(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let api = "https://community-api.coinmetrics.io/v4";
    let json = |b: Vec<u8>| -> Result<serde_json::Value> { Ok(serde_json::from_slice(&b)?) };
    let cat = json(a.get(&format!("{api}/catalog-v2/asset-metrics?metrics=CapMrktEstUSD&page_size=10000")).await?)?;
    let ids: Vec<String> = cat["data"].as_array().into_iter().flatten().filter_map(|x| x["asset"].as_str().map(str::to_string)).collect();
    let perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    let end = end_of(&perps);
    let bases: BTreeSet<String> = perps.into_iter().map(|p| p.base).filter(|b| !b.is_empty()).collect();
    // asset id → coins it could be, with the number of units in one Binance unit
    let mut who: BTreeMap<String, Vec<(String, f64)>> = BTreeMap::new();
    for b in &bases {
        let names = [(b.as_str(), 1.0)].into_iter().chain([("1000000", 1e6), ("1000", 1e3), ("1M", 1e6)].into_iter().filter_map(|(p, m)| Some((b.strip_prefix(p)?, m))));
        for (n, m) in names {
            let n = n.to_lowercase();
            for id in ids.iter().filter(|i| **i == n || i.strip_prefix(&n).is_some_and(|r| r.starts_with('_'))) {
                who.entry(id.clone()).or_default().push((b.clone(), m));
            }
        }
    }
    let mut close: std::collections::HashMap<(String, String), f64> = Default::default();
    for l in std::fs::read_to_string(out.join("binance_daily.csv"))?.lines().skip(1) {
        let p: Vec<&str> = l.split(',').collect();
        if bases.contains(p[1]) {
            close.insert((p[1].to_string(), p[2].to_string()), p[6].parse()?);
        }
    }
    let list: Vec<String> = who.keys().cloned().collect();
    let pages: Vec<Result<Vec<(String, String, f64, f64)>>> = futures::stream::iter(list.chunks(12).map(|c| c.join(",")).collect::<Vec<_>>())
        .map(|c| {
            let a = a.clone();
            async move {
                let mut url = format!("{api}/timeseries/asset-metrics?assets={c}&metrics=CapMrktEstUSD,PriceUSD&frequency=1d&start_time=2019-12-01&end_time={end}&page_size=10000");
                let mut v = vec![];
                loop {
                    let j: serde_json::Value = serde_json::from_slice(&a.get(&url).await?)?;
                    for r in j["data"].as_array().into_iter().flatten() {
                        let g = |k: &str| r[k].as_str().and_then(|x| x.parse::<f64>().ok());
                        if let (Some(id), Some(t), Some(cap), Some(px)) = (r["asset"].as_str(), r["time"].as_str(), g("CapMrktEstUSD"), g("PriceUSD")) {
                            v.push((id.to_string(), t[..10].to_string(), cap, px));
                        }
                    }
                    match j["next_page_url"].as_str() {
                        Some(u) => url = u.to_string(),
                        None => return Ok(v),
                    }
                }
            }
        })
        .buffer_unordered(4)
        .collect()
        .await;
    let (mut best, mut wrong): (BTreeMap<(String, String), (f64, f64)>, usize) = (BTreeMap::new(), 0);
    for (id, d, cap, px) in pages.into_iter().collect::<Result<Vec<_>>>()?.concat() {
        for (b, m) in &who[&id] {
            let k = (b.clone(), d.clone());
            if let Some(c) = close.get(&k) {
                let e = (px * m / c - 1.0).abs();
                if e > 0.10 {
                    wrong += 1;
                } else if best.get(&k).is_none_or(|x| e < x.0) {
                    best.insert(k, (e, cap));
                }
            }
        }
    }
    let body: String = best.iter().map(|((b, d), (_, c))| format!("{b},{d},{c:.0}\n")).collect();
    std::fs::write(out.join("marketcap.csv"), format!("base,date,cap\n{body}"))?;
    let ok: BTreeSet<&String> = best.keys().map(|k| &k.0).collect();
    println!("✓ {} of {} coins have a verified market cap, {} coin-days ({wrong} rejected by the price check)", ok.len(), bases.len(), best.len());
    println!("  without: {}", bases.iter().filter(|b| !ok.contains(b)).cloned().collect::<Vec<_>>().join(" "));
    Ok(())
}

/// `q22 fetch-market-caps --fill`: the coin-days `market_caps` left without a value while the contract could have
/// been used. CoinCodex (free for non-commercial use, with attribution), then CoinPaprika for the last year. Every
/// asset with the coin's ticker is tried; the price check picks the right one.
pub async fn fill_caps(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let file = out.join("marketcap.csv");
    let load = |f: &Path| -> Result<Vec<premia::Perp>> {
        let mut p = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
        premia::load_caps(f, &mut p)?;
        Ok(p)
    };
    // coin-days without a market cap although the contract trades enough and the coin is on Binance spot
    let holes = |p: &[premia::Perp]| -> BTreeMap<String, BTreeSet<NaiveDate>> {
        let mut m: BTreeMap<String, BTreeSet<NaiveDate>> = BTreeMap::new();
        for p in p {
            for t in (0..p.c.len()).filter(|&t| p.c[t].is_finite() && p.age[t] >= 60 && p.qv30[t] >= 5e6 && p.spot[t] && !p.cap[t].is_finite()) {
                m.entry(p.base.clone()).or_default().insert(q22_research::crypto_trend::date(t));
            }
        }
        m
    };
    let count = |m: &BTreeMap<String, BTreeSet<NaiveDate>>| m.values().map(|v| v.len()).sum::<usize>();
    let perps = load(&file)?;
    let (want, end) = (holes(&perps), end_of(&perps) + chrono::Duration::days(1));
    println!("  {} coins miss a market cap on {} coin-days", want.len(), count(&want));
    let mut close: std::collections::HashMap<(String, NaiveDate), f64> = Default::default();
    for l in std::fs::read_to_string(out.join("binance_daily.csv"))?.lines().skip(1) {
        let p: Vec<&str> = l.split(',').collect();
        if want.contains_key(p[1]) {
            close.insert((p[1].to_string(), p[2].parse()?), p[6].parse()?);
        }
    }
    let good = |b: &str, d: NaiveDate, px: f64| close.get(&(b.to_string(), d)).map(|c| (px / c - 1.0).abs() <= 0.10);
    let tickers = |b: &str| -> Vec<(String, f64)> { [(b.to_string(), 1.0)].into_iter().chain([("1000000", 1e6), ("1000", 1e3), ("1M", 1e6)].iter().filter_map(|(p, m)| Some((b.strip_prefix(p)?.to_string(), *m)))).collect() };
    let mut add: BTreeMap<(String, NaiveDate), (f64, &str)> = BTreeMap::new();

    // CoinCodex: at most 600 points a request, the last one of each UTC day counts (midnight closes the day before)
    let page = |sym: String, from: NaiveDate, to: NaiveDate| {
        let a = a.clone();
        async move {
            let mut v: BTreeMap<NaiveDate, (f64, f64)> = BTreeMap::new();
            if let Ok(z) = a.get(&format!("https://coincodex.com/api/coincodex/get_coin_history/{sym}/{from}/{to}/600")).await {
                let j: serde_json::Value = serde_json::from_slice(&z).unwrap_or_default();
                for r in j.as_object().into_iter().flat_map(|o| o.values()).flat_map(|x| x.as_array()).flatten() {
                    if let (Some(t), Some(px), Some(cap)) = (r[0].as_f64(), r[1].as_f64(), r[3].as_f64()) {
                        v.insert(ms_date(t as i64 * 1000 - 1000), (px, cap));
                    }
                }
            }
            v
        }
    };
    let j: serde_json::Value = serde_json::from_slice(&a.get("https://coincodex.com/api/v1/assets/get_asset_list?limit=60000&type=crypto&order_by=last_market_cap_usd&order_direction=desc").await?)?;
    let mut assets: std::collections::HashMap<String, Vec<String>> = Default::default();
    for x in j["data"].as_array().into_iter().flatten() {
        if let (Some(s), Some(t)) = (x["symbol"].as_str(), x["display_symbol"].as_str()) {
            assets.entry(t.to_uppercase()).or_default().push(s.to_string());
        }
    }
    let mut probes = vec![];
    for (b, v) in &want {
        let days: Vec<NaiveDate> = v.iter().copied().collect();
        for (t, m) in tickers(b) {
            let mut syms = assets.get(&t).cloned().unwrap_or_default();
            syms.truncate(12);
            if !syms.contains(&t) {
                syms.push(t.clone());
            }
            let at: BTreeSet<usize> = [0, days.len() / 2, days.len() - 1].into();
            probes.extend(syms.iter().flat_map(|s| at.iter().map(|&k| (b.clone(), s.clone(), m, days[k])).collect::<Vec<_>>()));
        }
    }
    let two = chrono::Duration::days(2);
    let hit: Vec<Option<(String, String, u64)>> = futures::stream::iter(probes.iter().cloned())
        .map(|(b, s, m, d)| {
            let r = page(s.clone(), d - two, d + two);
            let good = &good;
            async move { r.await.iter().any(|(d, (px, c))| *c > 0.0 && good(&b, *d, px * m) == Some(true)).then_some((b, s, m as u64)) }
        })
        .buffer_unordered(8)
        .collect()
        .await;
    let hit: BTreeSet<(String, String, u64)> = hit.into_iter().flatten().collect();
    let mut jobs = vec![];
    for (b, s, m) in &hit {
        let v = &want[b];
        let (mut from, last) = (*v.first().unwrap() - chrono::Duration::days(8), *v.last().unwrap());
        while from <= last {
            let to = (from + chrono::Duration::days(280)).min(last + chrono::Duration::days(1));
            if v.range(from..=to).next().is_some() {
                jobs.push((b.clone(), s.clone(), *m as f64, from, to));
            }
            from = to + chrono::Duration::days(1);
        }
    }
    let requests = probes.len() + jobs.len();
    let got: Vec<(String, f64, BTreeMap<NaiveDate, (f64, f64)>)> = futures::stream::iter(jobs).map(|(b, s, m, from, to)| { let r = page(s, from, to); async move { (b, m, r.await) } }).buffer_unordered(8).collect().await;
    let mut wrong = 0;
    for (b, m, v) in got {
        for (d, (px, cap)) in v {
            match good(&b, d, px * m) {
                Some(true) if cap > 0.0 => {
                    add.insert((b.clone(), d), (cap, "CoinCodex"));
                }
                Some(false) => wrong += 1,
                _ => {}
            }
        }
    }
    let known: HashSet<String> = std::fs::read_to_string(&file)?.lines().skip(1).filter_map(|l| l.rsplit_once(',').map(|x| x.0.to_string())).collect();
    let save = |add: &BTreeMap<(String, NaiveDate), (f64, &str)>| -> Result<()> {
        let new: String = add.iter().filter(|((b, d), _)| !known.contains(&format!("{b},{d}"))).map(|((b, d), (c, _))| format!("{b},{d},{c:.0}\n")).collect();
        Ok(std::fs::write(out.join("marketcap_filled.csv"), format!("{}{new}", std::fs::read_to_string(&file)?))?)
    };
    save(&add)?;
    let left = holes(&load(&out.join("marketcap_filled.csv"))?);
    println!("✓ CoinCodex: {requests} requests, {} coins matched, {} coin-days, {wrong} rejected by the price check; {} coin-days still unknown", hit.iter().map(|h| &h.0).collect::<BTreeSet<_>>().len(), add.len(), count(&left));

    // CoinPaprika: free history of the last 365 days
    let year = chrono::Utc::now().date_naive() - chrono::Duration::days(363);
    let j: serde_json::Value = serde_json::from_slice(&a.get("https://api.coinpaprika.com/v1/coins").await?)?;
    let mut ids: std::collections::HashMap<String, Vec<String>> = Default::default();
    for x in j.as_array().into_iter().flatten() {
        if let (Some(i), Some(t)) = (x["id"].as_str(), x["symbol"].as_str()) {
            ids.entry(t.to_uppercase()).or_default().push(i.to_string());
        }
    }
    let jobs: Vec<(String, String, f64)> = left.iter().filter(|(_, v)| v.last().is_some_and(|d| *d >= year)).flat_map(|(b, _)| tickers(b).into_iter().flat_map(|(t, m)| ids.get(&t).into_iter().flatten().take(6).map(|i| (b.clone(), i.clone(), m)).collect::<Vec<_>>())).collect();
    let n = jobs.len();
    let got: Vec<(String, f64, serde_json::Value)> = futures::stream::iter(jobs)
        .map(|(b, i, m)| {
            let a = a.clone();
            async move { (b, m, a.get(&format!("https://api.coinpaprika.com/v1/tickers/{i}/historical?start={year}&end={end}&interval=1d&limit=1000")).await.ok().and_then(|z| serde_json::from_slice(&z).ok()).unwrap_or_default()) }
        })
        .buffer_unordered(4)
        .collect()
        .await;
    for (b, m, v) in got {
        for r in v.as_array().into_iter().flatten() {
            if let (Some(t), Some(px), Some(cap)) = (r["timestamp"].as_str(), r["price"].as_f64(), r["market_cap"].as_f64()) {
                // the day's average price, against the close: the same 10%
                let d: NaiveDate = t[..10].parse()?;
                if cap > 0.0 && good(&b, d, px * m) == Some(true) {
                    add.entry((b.clone(), d)).or_insert((cap, "CoinPaprika"));
                }
            }
        }
    }
    save(&add)?;
    let left = holes(&load(&out.join("marketcap_filled.csv"))?);
    println!("✓ CoinPaprika: {n} requests, {} coin-days; {} coin-days of {} still unknown", add.values().filter(|x| x.1 == "CoinPaprika").count(), count(&left), count(&want));
    println!("  still unknown: {}", left.iter().map(|(b, v)| format!("{b} {}", v.len())).collect::<Vec<_>>().join(", "));
    Ok(())
}

/// `q22 fetch-perps --wide`: hours and funding of the contracts of Addendum AD that AC did not need, and of the
/// gold contracts. Needs the files of `fetch-perps` and `fetch-market-caps`.
pub async fn wide(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let t0 = std::time::Instant::now();
    let mut perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    premia::load_caps(&out.join("marketcap.csv"), &mut perps)?;
    let (all, new) = premia::allowed_universe(&perps);
    let last = end_of(&perps).year();
    for y in 2020..=last {
        let of = |u: &BTreeMap<usize, Vec<usize>>| { let v: Vec<usize> = u.iter().filter(|(t, _)| q22_research::crypto_trend::date(**t).year() == y).map(|x| x.1.len()).collect(); v.iter().sum::<usize>() as f64 / v.len().max(1) as f64 };
        println!("  {y}: {:.0} contracts allowed on average, {:.0} of them new", of(&all), of(&new));
    }
    // download for the survivorship check too: coins without a known market cap are often dead ones
    premia::allow(&mut perps, premia::CapRule::Ignore);
    let (all, _) = premia::allowed_universe(&perps);
    let mut have: HashSet<(String, String)> = HashSet::new();
    let base = std::fs::read_to_string(out.join("perp_1h.csv"))?;
    for l in base.lines().skip(1) {
        let mut p = l.split(',');
        if let (Some(s), Some(Ok(t))) = (p.next(), p.next().map(|t| t.parse::<i64>())) {
            if t % 86_400 == 0 {
                have.insert((s.to_string(), ms_date(t * 1000).to_string()));
            }
        }
    }
    drop(base);
    let mut need: BTreeSet<(String, String)> = BTreeSet::new();
    for (t, m) in &all {
        let d = q22_research::crypto_trend::date(t + 1);
        for k in 0..2 {
            let x = d + chrono::Months::new(k);
            need.extend(m.iter().map(|&i| (perps[i].sym.clone(), format!("{}-{:02}", x.year(), x.month()))));
        }
    }
    for s in premia::GOLD {
        need.extend((2025..=last).flat_map(|y| (1..=12).map(move |m| (s.to_string(), format!("{y}-{m:02}")))));
    }
    // contract-days that trade, in a needed month, without hours yet
    let missing: Vec<(String, NaiveDate)> = perps
        .iter()
        .flat_map(|p| p.c.iter().enumerate().filter(|x| x.1.is_finite()).map(|(t, _)| (p.sym.clone(), q22_research::crypto_trend::date(t))))
        .filter(|(s, d)| need.contains(&(s.clone(), format!("{}-{:02}", d.year(), d.month()))) && !have.contains(&(s.clone(), d.to_string())))
        .collect();
    let months: BTreeSet<(String, String)> = missing.iter().map(|(s, d)| (s.clone(), format!("{}-{:02}", d.year(), d.month()))).collect();
    let files = months.iter().map(|(s, m)| (s.clone(), format!("{ROOT}/klines/{s}/1h/{s}-1h-{m}.zip"))).collect();
    let mut hours: BTreeMap<String, BTreeMap<i64, String>> = BTreeMap::new();
    let n = a
        .each_found(files, |s, x| {
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                hours.entry(s.to_string()).or_default().insert(t / 1000, format!("{},{},{}", x[2], x[3], x[4]));
            }
        })
        .await?;
    let left: Vec<(String, String)> = missing
        .iter()
        .filter(|(s, d)| !hours.get(s).is_some_and(|h| h.contains_key(&d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp())))
        .map(|(s, d)| (s.clone(), format!("data/futures/um/daily/klines/{s}/1h/{s}-1h-{d}.zip")))
        .collect();
    let holes = left.len();
    let found = a
        .each_found(left, |s, x| {
            if let Some(Ok(t)) = x.first().map(|t| t.parse::<i64>()) {
                hours.entry(s.to_string()).or_default().insert(t / 1000, format!("{},{},{}", x[2], x[3], x[4]));
            }
        })
        .await?;
    let mut w = std::io::BufWriter::new(std::fs::File::create(out.join("perp_1h_wide.csv"))?);
    use std::io::Write;
    writeln!(w, "sym,ts,high,low,close")?;
    for (s, h) in &hours {
        for (t, r) in h {
            writeln!(w, "{s},{t},{r}")?;
        }
    }
    w.flush()?;
    println!("✓ {n} files of {}, {} hourly candles; {holes} contract-days missing, {found} found in the daily files ({:.0} s)", months.len(), hours.values().map(|h| h.len()).sum::<usize>(), t0.elapsed().as_secs_f64());
    let known: HashSet<String> = std::fs::read_to_string(out.join("perp_funding.csv"))?.lines().skip(1).filter_map(|l| l.split(',').next().map(str::to_string)).collect();
    let who: BTreeSet<String> = need.iter().map(|x| x.0.clone()).filter(|s| !known.contains(s)).collect();
    let files = a.zips(who.iter().map(|s| (s.clone(), format!("{ROOT}/fundingRate/{s}/"))).collect()).await?;
    let mut fund: BTreeMap<(String, NaiveDate), f64> = BTreeMap::new();
    let n = a
        .each(files, |s, x| {
            if let (Some(Ok(t)), Some(Ok(r))) = (x.first().map(|t| t.parse::<i64>()), x.get(2).map(|r| r.parse::<f64>())) {
                *fund.entry((s.to_string(), ms_date(t - 60_000))).or_default() += r;
            }
        })
        .await?;
    let body: String = fund.iter().map(|((s, d), r)| format!("{s},{d},{r:.8}\n")).collect();
    std::fs::write(out.join("perp_funding_wide.csv"), format!("sym,date,rate\n{body}"))?;
    println!("✓ {n} files, funding of {} more contracts, {} contract-days ({:.0} s)", who.len(), fund.len(), t0.elapsed().as_secs_f64());
    Ok(())
}

/// A funding payment rebuilt from the premium index of its interval, as Binance computes it (https://www.binance.com/en/support/faq/360033525031
/// and the notice of 2025-09-18): the average, each moment weighing as much as the time since the last payment, brought towards 0.01% by
/// 0.05% at most, in proportion to the length of the interval. `x`: (open + close) / 2 of the five-minute candles, in order.
pub fn rebuilt(x: &[f64], interest: f64) -> f64 {
    let w = |k: usize| k as f64 + 0.5;
    let p = x.iter().enumerate().map(|(k, x)| w(k) * x).sum::<f64>() / (0..x.len()).map(w).sum::<f64>();
    (p + (interest - p).clamp(-0.0005, 0.0005)) * x.len() as f64 / 96.0
}

/// The funding of the days that Binance's monthly files do not have yet, rebuilt from its daily premium-index files.
pub async fn funding_now(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let t0 = std::time::Instant::now();
    let perps = premia::load(&out.join("perp_daily.csv"), &out.join("binance_daily.csv"))?;
    let (known, end) = (published(out)?, end_of(&perps));
    let (from, to) = (q22_research::crypto_trend::idx(known), q22_research::crypto_trend::idx(end));
    let who: Vec<&premia::Perp> = perps.iter().filter(|p| (from..=to).any(|t| p.spot[t] && p.age[t] >= 60 && p.qv30[t] >= premia::MIN_VOLUME)).collect();
    let mut every: HashMap<String, (i64, usize)> = HashMap::new();
    let files = who.iter().map(|p| (p.sym.clone(), format!("{ROOT}/fundingRate/{0}/{0}-fundingRate-{1}-{2:02}.zip", p.sym, known.year(), known.month()))).collect();
    a.each_found(files, |s, x| {
        if let (Some(Ok(t)), Some(Ok(h))) = (x.first().map(|t| t.parse::<i64>()), x.get(1).map(|h| h.parse::<usize>())) {
            let e = every.entry(s.to_string()).or_insert((t, h));
            *e = (*e).max((t, h));
        }
    })
    .await?;
    let days: Vec<NaiveDate> = known.iter_days().skip(1).take_while(|d| *d <= end).collect();
    let files = who.iter().filter(|p| every.contains_key(&p.sym)).flat_map(|p| days.iter().map(|d| (p.sym.clone(), format!("data/futures/um/daily/premiumIndexKlines/{0}/5m/{0}-5m-{d}.zip", p.sym))).collect::<Vec<_>>()).collect();
    let mut x: BTreeMap<(String, NaiveDate), BTreeMap<i64, f64>> = BTreeMap::new();
    let n = a
        .each_found(files, |s, r| {
            if let (Some(Ok(t)), Some(Ok(o)), Some(Ok(c))) = (r.first().map(|t| t.parse::<i64>()), r.get(1).map(|v| v.parse::<f64>()), r.get(4).map(|v| v.parse::<f64>())) {
                x.entry((s.to_string(), ms_date(t))).or_default().insert(t, (o + c) / 2.0);
            }
        })
        .await?;
    let mut body = String::from("sym,date,rate\n");
    let mut k = 0;
    for ((s, d), v) in x.iter().filter(|x| x.1.len() >= 280) {
        let v: Vec<f64> = v.values().copied().collect();
        let rate: f64 = v.chunks(12 * every[s].1).map(|c| rebuilt(c, if s == "BNBUSDT" { 0.0 } else { 0.0001 })).sum();
        body += &format!("{s},{d},{rate:.8}\n");
        k += 1;
    }
    std::fs::write(out.join(NOW), body)?;
    println!("✓ {} contracts, {n} files, {k} contract-days of funding rebuilt after {known} ({:.0} s)", who.len(), t0.elapsed().as_secs_f64());
    Ok(())
}

/// The file of `funding_now`.
pub const NOW: &str = "perp_funding_now.csv";

/// The last day whose funding Binance has published.
pub fn published(dir: &Path) -> Result<NaiveDate> {
    let s = std::fs::read_to_string(dir.join("perp_funding.csv")).context("perp_funding.csv (run `q22 fetch-perps`)")?;
    s.lines().filter_map(|l| l.strip_prefix("BTCUSDT,")?.split(',').next()?.parse().ok()).max().context("no funding of BTCUSDT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_payment_rebuilt() {
        // eight hours at a premium of 0: the interest alone
        assert!((rebuilt(&[0.0; 96], 1e-4) - 1e-4).abs() < 1e-15);
        // a premium of 0.2% leaves 0.15% every eight hours, half of it every four
        assert!((rebuilt(&[0.002; 96], 1e-4) - 0.0015).abs() < 1e-15 && (rebuilt(&[0.002; 48], 1e-4) - 0.00075).abs() < 1e-15);
        // the last hours weigh the most: 0 then 0.4% in equal parts average 0.3%
        let v: Vec<f64> = (0..96).map(|k| if k < 48 { 0.0 } else { 0.004 }).collect();
        assert!((rebuilt(&v, 1e-4) - 0.0025).abs() < 1e-9);
    }
}
