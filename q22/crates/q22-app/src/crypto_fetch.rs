//! Public 1-minute candles from the exchanges' documented market-data endpoints (Addendum Y).
//! Paced below each exchange's published limits; a refusal (401/403/451) stops that exchange.

use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub struct Src {
    pub ex: &'static str,
    pub sym: &'static str,
    pub file: &'static str,
    pub from: i64,
    /// minutes per request
    pub page: i64,
    pub per_sec: f64,
    pub par: usize,
}

const Y2017: i64 = 1_483_228_800;
const Y2019: i64 = 1_546_300_800;
const BFX_USDT: i64 = 1_552_262_400; // 2019-03-11

const fn s(ex: &'static str, sym: &'static str, file: &'static str, from: i64, page: i64, per_sec: f64, par: usize) -> Src {
    Src { ex, sym, file, from, page, per_sec, par }
}

pub const SOURCES: [Src; 8] = [
    s("binance", "BTCUSDT", "binance_btcusdt", Y2019, 1000, 8.0, 8),
    s("binance", "ETHUSDT", "binance_ethusdt", Y2019, 1000, 8.0, 8),
    s("okx", "BTC-USDT", "okx_btcusdt", Y2019, 300, 4.7, 10),
    s("okx", "ETH-USDT", "okx_ethusdt", Y2019, 300, 4.7, 10),
    s("bitfinex", "tBTCUST", "bitfinex_btcusdt", BFX_USDT, 10_000, 0.45, 2),
    s("bitfinex", "tBTCUSD", "bitfinex_btcusd", Y2017, 10_000, 0.45, 2),
    s("bitstamp", "btcusd", "bitstamp_btcusd", Y2017, 1000, 8.0, 6),
    s("coinbase", "BTC-USD", "coinbase_btcusd", Y2017, 300, 8.0, 12),
];

fn url(s: &Src, w: i64, to: i64) -> String {
    let end = (w + s.page * 60).min(to); // exclusive; Bitfinex rejects an end in the future
    match s.ex {
        "binance" => format!("https://data-api.binance.vision/api/v3/klines?symbol={}&interval=1m&limit=1000&startTime={}&endTime={}", s.sym, w * 1000, end * 1000 - 1),
        "okx" => format!("https://www.okx.com/api/v5/market/history-candles?instId={}&bar=1m&limit=300&after={}", s.sym, end * 1000),
        "bitfinex" => format!("https://api-pub.bitfinex.com/v2/candles/trade:1m:{}/hist?limit=10000&sort=1&start={}&end={}", s.sym, w * 1000, end * 1000 - 1),
        "bitstamp" => format!("https://www.bitstamp.net/api/v2/ohlc/{}/?step=60&limit=1000&start={}", s.sym, w),
        _ => {
            let iso = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap().format("%Y-%m-%dT%H:%M:%SZ").to_string();
            format!("https://api.exchange.coinbase.com/products/{}/candles?granularity=60&start={}&end={}", s.sym, iso(w), iso(end - 60))
        }
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.parse().ok())
}

/// (unix seconds, open, close, volume), any order.
pub fn parse(ex: &str, v: &Value) -> Result<Vec<(i64, f64, f64, f64)>> {
    let rows: Vec<Value> = match ex {
        "okx" => {
            if v["code"].as_str() != Some("0") {
                return Err(anyhow!("okx: {}", v["msg"]));
            }
            v["data"].as_array().cloned().unwrap_or_default()
        }
        "bitstamp" => v["data"]["ohlc"].as_array().cloned().ok_or_else(|| anyhow!("bitstamp: unexpected body {v}"))?,
        _ => v.as_array().cloned().ok_or_else(|| anyhow!("{ex}: unexpected body {v}"))?,
    };
    // (time, open, close, volume) positions; time in ms except coinbase / bitstamp
    let pick = |r: &Value| -> Option<(i64, f64, f64, f64)> {
        Some(match ex {
            "binance" | "okx" => (num(&r[0])? as i64 / 1000, num(&r[1])?, num(&r[4])?, num(&r[5])?),
            "bitfinex" => (num(&r[0])? as i64 / 1000, num(&r[1])?, num(&r[2])?, num(&r[5])?),
            "bitstamp" => (num(&r["timestamp"])? as i64, num(&r["open"])?, num(&r["close"])?, num(&r["volume"])?),
            _ => (num(&r[0])? as i64, num(&r[3])?, num(&r[4])?, num(&r[5])?),
        })
    };
    Ok(rows.iter().filter_map(pick).collect())
}

async fn page(http: &reqwest::Client, s: &Src, w: i64, to: i64) -> Result<Vec<(i64, f64, f64, f64)>> {
    let u = url(s, w, to);
    let mut wait = 2u64;
    for attempt in 0..9 {
        match http.get(&u).send().await {
            Ok(r) => {
                let code = r.status().as_u16();
                if matches!(code, 401 | 403 | 451) {
                    return Err(anyhow!("{} refused the request ({code}); not retried", s.ex));
                }
                if r.status().is_success() {
                    if let Ok(v) = r.json::<Value>().await {
                        // Bitfinex reports its rate limit as a 200 with an error array
                        if v[0].as_str() != Some("error") {
                            return parse(s.ex, &v);
                        }
                    }
                }
            }
            Err(e) if attempt == 8 => return Err(e.into()),
            Err(_) => {}
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
        wait = (wait * 2).min(60);
    }
    Err(anyhow!("{} {}: gave up on window {w}", s.ex, s.sym))
}

fn last_ts(path: &Path) -> Option<i64> {
    let f = std::fs::File::open(path).ok()?;
    std::io::BufReader::new(f).lines().map_while(|l| l.ok()).filter_map(|l| l.split(',').next()?.parse().ok()).last()
}

async fn one(http: reqwest::Client, s: Src, out: std::path::PathBuf, to: i64) -> Result<()> {
    let done = out.join(format!("{}.csv", s.file));
    if done.exists() {
        println!("= {} already there", s.file);
        return Ok(());
    }
    let part = out.join(format!("{}.part", s.file));
    let from = last_ts(&part).map_or(s.from, |t| t + 60);
    let fresh = from == s.from;
    let mut f = std::io::BufWriter::new(std::fs::OpenOptions::new().create(true).append(true).open(&part)?);
    if fresh {
        writeln!(f, "ts,open,close,volume")?;
    }
    let windows: Vec<i64> = (from..to).step_by((s.page * 60) as usize).collect();
    let mut tick = tokio::time::interval(Duration::from_secs_f64(1.0 / s.per_sec));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let paced = futures::stream::unfold((windows.into_iter(), tick), |(mut it, mut tick)| async move {
        let w = it.next()?;
        tick.tick().await;
        Some((w, (it, tick)))
    });
    let mut st = Box::pin(paced.map(|w| {
        let http = http.clone();
        async move { (w, page(&http, &s, w, to).await) }
    }).buffered(s.par));
    let (mut n, mut last) = (0usize, from - 60);
    while let Some((w, r)) = st.next().await {
        let mut rows = r.with_context(|| format!("{} {}", s.ex, s.sym))?;
        rows.sort_by_key(|x| x.0);
        for (t, o, c, v) in rows {
            if t > last && t >= w && t < (w + s.page * 60).min(to) && v > 0.0 && o > 0.0 && c > 0.0 {
                writeln!(f, "{t},{o},{c},{v}")?;
                last = t;
                n += 1;
            }
        }
    }
    f.flush()?;
    std::fs::rename(&part, &done)?;
    println!("✓ {:<18} {n} minutes with trades", s.file);
    Ok(())
}

pub async fn fetch(out: &Path, only: Option<String>, to: i64) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?;
    let mut set = tokio::task::JoinSet::new();
    // Binance and OKX: both coins at once, together below the exchange's limit; others in sequence
    for group in [&["binance_btc"][..], &["binance_eth"], &["okx_btc"], &["okx_eth"], &["bitfinex"], &["bitstamp"], &["coinbase"]] {
        let list: Vec<Src> = SOURCES.iter().filter(|s| group.iter().any(|g| s.file.starts_with(g)) && only.as_ref().map_or(true, |o| s.file.contains(o.as_str()))).copied().collect();
        let (http, out) = (http.clone(), out.to_path_buf());
        set.spawn(async move {
            for s in list {
                one(http.clone(), s, out.clone(), to).await?;
            }
            Ok::<(), anyhow::Error>(())
        });
    }
    let mut failed = 0;
    while let Some(r) = set.join_next().await {
        if let Err(e) = r? {
            println!("✗ {e:#}");
            failed += 1;
        }
    }
    if failed > 0 { Err(anyhow!("{failed} exchange(s) failed")) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_exchange_layout_gives_time_open_close_volume() {
        let j = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let want = vec![(1514764800i64, 10.0, 12.0, 5.0)];
        assert_eq!(parse("binance", &j(r#"[[1514764800000,"10","13","9","12","5",0]]"#)).unwrap(), want);
        assert_eq!(parse("okx", &j(r#"{"code":"0","data":[["1514764800000","10","13","9","12","5","1","1","1"]]}"#)).unwrap(), want);
        assert_eq!(parse("bitfinex", &j(r#"[[1514764800000,10,12,13,9,5]]"#)).unwrap(), want);
        assert_eq!(parse("bitstamp", &j(r#"{"data":{"ohlc":[{"timestamp":"1514764800","open":"10","high":"13","low":"9","close":"12","volume":"5"}]}}"#)).unwrap(), want);
        assert_eq!(parse("coinbase", &j(r#"[[1514764800,9,13,10,12,5]]"#)).unwrap(), want);
    }
}

/// Addendum Z inputs: Deribit BTC-PERPETUAL hourly funding and prices, 13-week T-bill yield.
pub async fn fetch_carry(out: &Path, to: i64) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?;
    let get = |u: String| {
        let http = http.clone();
        async move { Ok::<Value, anyhow::Error>(http.get(u).send().await?.error_for_status()?.json::<Value>().await?) }
    };
    let api = "https://www.deribit.com/api/v2/public";
    let start = 1_557_324_000i64; // 2019-05-08, first funding record
    let (mut fund, mut perp) = (std::collections::BTreeMap::new(), std::collections::BTreeMap::new());
    for w in (start..to).step_by(700 * 3600) {
        let e = (w + 700 * 3600).min(to);
        let v = get(format!("{api}/get_funding_rate_history?instrument_name=BTC-PERPETUAL&start_timestamp={}&end_timestamp={}", w * 1000, e * 1000)).await?;
        for r in v["result"].as_array().into_iter().flatten() {
            if let (Some(t), Some(f)) = (r["timestamp"].as_i64(), r["interest_1h"].as_f64()) {
                fund.insert(t / 1000, f);
            }
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    for w in (start..to).step_by(4000 * 3600) {
        let e = (w + 4000 * 3600).min(to);
        let v = get(format!("{api}/get_tradingview_chart_data?instrument_name=BTC-PERPETUAL&resolution=60&start_timestamp={}&end_timestamp={}", w * 1000, e * 1000)).await?;
        let (t, c) = (&v["result"]["ticks"], &v["result"]["close"]);
        for (t, c) in t.as_array().into_iter().flatten().zip(c.as_array().into_iter().flatten()) {
            if let (Some(t), Some(c)) = (t.as_i64(), c.as_f64()) {
                perp.insert(t / 1000 + 3600, c); // candle start → hour end
            }
        }
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    let dump = |name: &str, head: &str, m: &std::collections::BTreeMap<i64, f64>| std::fs::write(out.join(name), format!("{head}\n{}", m.iter().map(|(t, v)| format!("{t},{v}\n")).collect::<String>()));
    dump("deribit_btc_funding_1h.csv", "hour_end,interest_1h", &fund)?;
    dump("deribit_btc_perp_1h.csv", "hour_end,price", &perp)?;
    let v = get(format!("https://query2.finance.yahoo.com/v8/finance/chart/%5EIRX?period1=1546300800&period2={to}&interval=1d")).await?;
    let r = &v["chart"]["result"][0];
    let mut csv = String::from("date,percent\n");
    for (t, c) in r["timestamp"].as_array().into_iter().flatten().zip(r["indicators"]["quote"][0]["close"].as_array().into_iter().flatten()) {
        if let (Some(t), Some(c)) = (t.as_i64(), c.as_f64()) {
            csv.push_str(&format!("{},{c}\n", chrono::DateTime::from_timestamp(t, 0).unwrap().date_naive()));
        }
    }
    std::fs::write(out.join("tbill_13w.csv"), &csv)?;
    println!("✓ funding {} hours, perp {} hours, T-bill {} days", fund.len(), perp.len(), csv.lines().count() - 1);
    Ok(())
}

/// Addendum AA: daily candles of every USDT pair Binance ever listed, delisted ones included.
pub async fn fetch_daily(out: &Path, last: chrono::NaiveDate) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let http = reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?;
    let api = "https://data-api.binance.vision/api/v3";
    let info: Value = http.get(format!("{api}/exchangeInfo")).send().await?.error_for_status()?.json().await?;
    let syms: Vec<(String, String)> = info["symbols"].as_array().into_iter().flatten().filter(|s| s["quoteAsset"] == "USDT").filter_map(|s| Some((s["symbol"].as_str()?.to_string(), s["baseAsset"].as_str()?.to_string()))).collect();
    // 20 requests a second at weight 2 is 40% of the published limit
    let tick = std::sync::Arc::new(tokio::sync::Mutex::new(tokio::time::interval(Duration::from_millis(50))));
    let end = last.and_hms_opt(23, 59, 59).unwrap().and_utc().timestamp_millis();
    let mut st = futures::stream::iter(syms.iter().cloned())
        .map(|(sym, base)| {
            let (http, tick) = (http.clone(), tick.clone());
            async move {
                let (mut rows, mut from) = (String::new(), 0i64);
                loop {
                    let u = format!("{api}/klines?symbol={sym}&interval=1d&limit=1000&startTime={from}&endTime={end}");
                    let mut wait = 2;
                    let v: Value = loop {
                        tick.lock().await.tick().await;
                        let r = http.get(&u).send().await;
                        match r {
                            Ok(r) if r.status().is_success() => break r.json().await?,
                            Ok(r) if matches!(r.status().as_u16(), 401 | 403 | 451) => return Err(anyhow!("{sym}: refused ({})", r.status())),
                            _ if wait > 60 => return Err(anyhow!("{sym}: gave up")),
                            _ => tokio::time::sleep(Duration::from_secs(wait)).await,
                        }
                        wait *= 2;
                    };
                    let a = v.as_array().cloned().unwrap_or_default();
                    for k in &a {
                        let (Some(t), Some(q)) = (k[0].as_i64(), num(&k[7])) else { continue };
                        let d = chrono::DateTime::from_timestamp_millis(t).unwrap().date_naive();
                        rows.push_str(&format!("{sym},{base},{d},{},{},{},{},{q}\n", num(&k[1]).unwrap_or(0.0), num(&k[2]).unwrap_or(0.0), num(&k[3]).unwrap_or(0.0), num(&k[4]).unwrap_or(0.0)));
                    }
                    match a.last().and_then(|k| k[0].as_i64()) {
                        Some(t) if a.len() == 1000 => from = t + 86_400_000,
                        _ => return Ok((sym, rows)),
                    }
                }
            }
        })
        .buffer_unordered(16);
    let mut all = std::collections::BTreeMap::new();
    while let Some(r) = st.next().await {
        let (sym, rows) = r?;
        all.insert(sym, rows);
    }
    let body: String = all.values().map(String::as_str).collect();
    std::fs::write(out.join("binance_daily.csv"), format!("sym,base,date,open,high,low,close,quote_volume\n{body}"))?;
    println!("✓ {} pairs ({} without a single candle), {} daily candles", all.len(), all.values().filter(|r| r.is_empty()).count(), body.lines().count());
    Ok(())
}

/// Perpetual names that differ from the spot ticker only by a multiplier.
fn perp_of(base: &str, listed: &std::collections::HashSet<String>) -> Vec<String> {
    let mut v: Vec<String> = ["", "1000", "1000000", "1M"].iter().map(|m| format!("{m}{base}USDT")).filter(|s| listed.contains(s)).collect();
    if base == "LUNA" {
        v.push("LUNA2USDT".into()); // the coin relisted under the old ticker in May 2022
    }
    v
}

/// Addendum AA: Binance's public archive of perpetual funding for the coins given → `base,date,rate`.
pub async fn fetch_funding(out: &Path, bases: &[String]) -> Result<()> {
    let http = reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?;
    let root = "data/futures/um/monthly/fundingRate/";
    let get = |u: String| {
        let http = http.clone();
        async move {
            let mut wait = 1;
            loop {
                match http.get(&u).send().await {
                    Ok(r) if r.status().is_success() => return Ok(r.bytes().await?),
                    Ok(r) if matches!(r.status().as_u16(), 401 | 403 | 404 | 451) => return Err(anyhow!("{u}: {}", r.status())),
                    _ if wait > 32 => return Err(anyhow!("{u}: gave up")),
                    _ => tokio::time::sleep(Duration::from_secs(wait)).await,
                }
                wait *= 2;
            }
        }
    };
    let list = |prefix: String, tag: &'static str| async move {
        let (mut names, mut marker) = (vec![], String::new());
        loop {
            let b = get(format!("https://s3-ap-northeast-1.amazonaws.com/data.binance.vision?delimiter=/&prefix={prefix}&marker={marker}")).await?;
            let x = String::from_utf8_lossy(&b).to_string();
            names.extend(x.split(&format!("<{tag}>")).skip(1).filter_map(|s| s.split('<').next()).map(str::to_string));
            if !x.contains("<IsTruncated>true") {
                return Ok::<_, anyhow::Error>(names);
            }
            marker = x.split("<NextMarker>").nth(1).and_then(|s| s.split('<').next()).unwrap_or_default().to_string();
        }
    };
    let list = &list;
    let listed: std::collections::HashSet<String> = list(root.into(), "Prefix").await?.iter().filter_map(|p| p.strip_prefix(root)?.strip_suffix('/').map(str::to_string)).filter(|s| !s.is_empty()).collect();
    let pairs: Vec<(String, String)> = bases.iter().flat_map(|b| perp_of(b, &listed).into_iter().map(|p| (b.clone(), p))).collect();
    let files: Vec<(String, String)> = futures::stream::iter(pairs.clone())
        .map(|(b, p)| async move { list(format!("{root}{p}/"), "Key").await.map(|v| v.into_iter().filter(|k| k.ends_with(".zip")).map(|k| (b.clone(), k)).collect::<Vec<_>>()) })
        .buffer_unordered(16)
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?
        .concat();
    let get = &get;
    let mut st = futures::stream::iter(files.iter().cloned()).map(|(b, k)| async move { get(format!("https://data.binance.vision/{k}")).await.map(|z| (b, k, z)) }).buffer_unordered(32);
    let mut day: std::collections::BTreeMap<(String, chrono::NaiveDate), f64> = Default::default();
    while let Some(r) = st.next().await {
        let (b, k, z) = r?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z)).with_context(|| k.clone())?;
        let mut txt = String::new();
        std::io::Read::read_to_string(&mut zip.by_index(0)?, &mut txt)?;
        for l in txt.lines() {
            let p: Vec<&str> = l.split(',').collect();
            // calc_time (ms), interval in hours, rate; the payment at 00:00 belongs to the day that ends
            if let (Some(Ok(t)), Some(Ok(r))) = (p.first().map(|x| x.parse::<i64>()), p.get(2).map(|x| x.parse::<f64>())) {
                *day.entry((b.clone(), chrono::DateTime::from_timestamp_millis(t - 60_000).unwrap().date_naive())).or_default() += r;
            }
        }
    }
    let body: String = day.iter().map(|((b, d), r)| format!("{b},{d},{r:.8}\n")).collect();
    std::fs::write(out.join("binance_funding.csv"), format!("base,date,rate\n{body}"))?;
    let have: std::collections::HashSet<&String> = pairs.iter().map(|x| &x.0).collect();
    println!("✓ funding: {} files, {} of {} coins have a perpetual, {} coin-days", files.len(), have.len(), bases.len(), day.len());
    println!("  without one: {}", bases.iter().filter(|b| !have.contains(b)).cloned().collect::<Vec<_>>().join(" "));
    Ok(())
}
