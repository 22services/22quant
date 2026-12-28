//! `q22 fetch-macro` (Addendum AU): fifty years of prices and of the economy's own numbers, from the institutions that publish them.
//!
//! Currencies and trade-weighted indexes: BIS. Growth, inflation, short rates, share prices by month: OECD. Two-year yields: the Federal
//! Reserve, Bundesbank, Bank of England, Japan's Ministry of Finance, Bank of Canada, Reserve Bank of Australia, Riksbank, Swiss National
//! Bank. Share indexes, metals, oil and coins by day: Yahoo.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::io::{BufRead, BufReader, Cursor, Read};
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate};
use q22_research::macro_book::{month, COUNTRIES, CURRENCIES};
use serde_json::Value;

const OECD: &str = "https://sdmx.oecd.org/public/rest/data/";
const AREAS: &str = "USA+GBR+DEU+FRA+JPN+AUS+CAN+NZL+CHE+SWE";
/// The OECD's three letters and the BIS's name for each of `COUNTRIES`.
const NAMES: [(&str, &str); 10] = [("USA", "US: United States"), ("GBR", "GB: United Kingdom"), ("DEU", "DE: Germany"), ("FRA", "FR: France"), ("JPN", "JP: Japan"), ("AUS", "AU: Australia"), ("CAN", "CA: Canada"), ("NZL", "NZ: New Zealand"), ("CHE", "CH: Switzerland"), ("SWE", "SE: Sweden")];
/// Whose fixing gives each of `CURRENCIES`; the German mark is the euro before 1999, at its final rate.
const FIXING: [&str; 8] = ["DE: Germany", "GB: United Kingdom", "JP: Japan", "CH: Switzerland", "CA: Canada", "AU: Australia", "NZ: New Zealand", "SE: Sweden"];
pub const YAHOO: [(&str, &str); 13] = [("SPX", "%5EGSPC"), ("FTSE", "%5EFTSE"), ("DAX", "%5EGDAXI"), ("CAC", "%5EFCHI"), ("N225", "%5EN225"), ("AXJO", "%5EAXJO"), ("AORD", "%5EAORD"), ("GOLD", "GC%3DF"), ("SILVER", "SI%3DF"), ("WTI", "CL%3DF"), ("USO", "USO"), ("BTC", "BTC-USD"), ("ETH", "ETH-USD")];

type Months = BTreeMap<usize, [Option<f64>; 10]>;

async fn get(url: String, agent: &str) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder().user_agent(agent).timeout(std::time::Duration::from_secs(150)).build()?;
    let mut last = None;
    for wait in [0, 3, 8] {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        match client.get(&url).send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => match r.bytes().await {
                Ok(b) => return Ok(b.to_vec()),
                Err(e) => last = Some(e),
            },
            // a refusal is an answer, not a failure of the line
            Err(e) if e.status().is_some_and(|s| s.is_client_error()) => return Err(e).context(url),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap()).context(url)
}

/// Fields of a CSV line, quotes respected.
fn fields(l: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted) = (vec![], String::new(), false);
    for c in l.trim_end_matches(['\r', '\n']).trim_start_matches('\u{feff}').chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// (country, period, value) of every row of an OECD file that `keep` accepts.
fn oecd(raw: &[u8], keep: impl Fn(&dyn Fn(&str) -> String) -> bool) -> Vec<(usize, String, f64)> {
    let text = String::from_utf8_lossy(raw);
    let mut it = text.lines();
    let head = fields(it.next().unwrap_or(""));
    it.filter_map(|l| {
        let v = fields(l);
        let g = |k: &str| head.iter().position(|h| h == k).and_then(|i| v.get(i)).cloned().unwrap_or_default();
        let c = NAMES.iter().position(|n| n.0 == g("REF_AREA"))?;
        keep(&g).then(|| Some((c, g("TIME_PERIOD"), g("OBS_VALUE").parse::<f64>().ok()?)))?
    })
    .collect()
}

/// "2026-11" and "2026-Q3" (its last month) as a month number.
fn period(s: &str) -> Option<usize> {
    let y: i32 = s.get(..4)?.parse().ok()?;
    let m = match s.get(5..)? {
        q if q.starts_with('Q') => 3 * q[1..].parse::<u32>().ok()?,
        m => m.get(..2)?.parse().ok()?,
    };
    Some(month(NaiveDate::from_ymd_opt(y, m, 1)?))
}

fn table(path: &Path, t: &Months) -> Result<()> {
    let mut o = format!("month,{}\n", COUNTRIES.join(","));
    for (m, v) in t {
        write!(o, "{:04}-{:02}", m / 12, m % 12 + 1)?;
        for x in v {
            match x {
                Some(x) => write!(o, ",{x}")?,
                None => write!(o, ",")?,
            }
        }
        writeln!(o)?;
    }
    std::fs::write(path, &o)?;
    let last = |c: usize| t.iter().rev().find(|x| x.1[c].is_some()).map_or("—".into(), |x| format!("{:04}-{:02}", x.0 / 12, x.0 % 12 + 1));
    println!("✓ {:<18} {} months; last value {}", path.file_name().unwrap().to_string_lossy(), t.len(), COUNTRIES.iter().enumerate().map(|(c, n)| format!("{n} {}", last(c))).collect::<Vec<_>>().join(", "));
    Ok(())
}

/// Lines of a zipped BIS file, by area, period and value.
fn bis(zip: Vec<u8>, keep: impl Fn(&[&str]) -> bool, mut each: impl FnMut(&[&str])) -> Result<()> {
    let mut z = zip::ZipArchive::new(Cursor::new(zip))?;
    let mut r = BufReader::with_capacity(1 << 20, z.by_index(0)?);
    let mut l = String::new();
    while r.read_line(&mut l)? > 0 {
        let v: Vec<&str> = l.splitn(10, ',').collect();
        if v.len() == 10 && keep(&v) {
            each(&v);
        }
        l.clear();
    }
    Ok(())
}

fn currencies(zip: Vec<u8>, out: &Path) -> Result<()> {
    let mut t: BTreeMap<NaiveDate, [Option<f64>; 8]> = BTreeMap::new();
    let from = NaiveDate::from_ymd_opt(1971, 1, 1).unwrap();
    bis(zip, |v| v[3].starts_with("D:") && FIXING.contains(&v[4]) && v[6].starts_with("A:"), |v| {
        if let (Some(c), Ok(d), Ok(x)) = (FIXING.iter().position(|f| *f == v[4]), v[7].parse::<NaiveDate>(), v[8].parse::<f64>()) {
            if d >= from && x > 0.0 {
                t.entry(d).or_default()[c] = Some(1.0 / x);
            }
        }
    })?;
    let mut o = format!("date,{}\n", CURRENCIES.join(","));
    for (d, v) in &t {
        writeln!(o, "{d},{}", v.iter().map(|x| x.map_or(String::new(), |x| format!("{x:.8}"))).collect::<Vec<_>>().join(","))?;
    }
    std::fs::write(out.join("fx.csv"), o)?;
    println!("✓ fx.csv             {} days, {} → {}", t.len(), t.keys().next().unwrap(), t.keys().last().unwrap());
    Ok(())
}

/// Trade-weighted value of each currency: monthly average since 1964, last day of the month since October 1983. For Germany and
/// France the euro area's own index stands in `neer_euro*.csv`.
fn trade_weighted(zip: Vec<u8>, out: &Path) -> Result<()> {
    let (mut avg, mut end, mut euro, mut euro_end): (Months, BTreeMap<usize, [Option<(String, f64)>; 10]>, Months, BTreeMap<usize, (String, f64)>) = Default::default();
    bis(zip, |v| v[4].starts_with("N:") && v[5].starts_with("N:"), |v| {
        let (Some(m), Ok(x)) = (period(v[7]), v[8].parse::<f64>()) else { return };
        if !x.is_finite() {
            return;
        }
        let c = NAMES.iter().position(|n| n.1 == v[6]);
        match (v[3].as_bytes()[0], c, v[6]) {
            (b'M', Some(c), _) => avg.entry(m).or_default()[c] = Some(x),
            (b'M', None, "XM: Euro area") => euro.entry(m).or_default()[2] = Some(x),
            (b'D', Some(c), _) => {
                let e = &mut end.entry(m).or_default()[c];
                if e.as_ref().is_none_or(|e| e.0.as_str() < v[7]) {
                    *e = Some((v[7].into(), x));
                }
            }
            (b'D', None, "XM: Euro area") => {
                if euro_end.get(&m).is_none_or(|e| e.0.as_str() < v[7]) {
                    euro_end.insert(m, (v[7].into(), x));
                }
            }
            _ => {}
        }
    })?;
    table(&out.join("neer_month.csv"), &avg)?;
    table(&out.join("neer_end.csv"), &end.into_iter().map(|(m, v)| (m, v.map(|x| x.map(|x| x.1)))).collect())?;
    let mut o = String::from("month,average,end\n");
    for (m, v) in &euro {
        writeln!(o, "{:04}-{:02},{},{}", m / 12, m % 12 + 1, v[2].unwrap(), euro_end.get(m).map_or(String::new(), |x| x.1.to_string()))?;
    }
    for (m, v) in euro_end.iter().filter(|x| !euro.contains_key(x.0)) {
        writeln!(o, "{:04}-{:02},,{}", m / 12, m % 12 + 1, v.1)?;
    }
    Ok(std::fs::write(out.join("neer_euro.csv"), o)?)
}

/// Two-year point of the "spot curve" sheet of a Bank of England workbook, by day.
fn boe_book(raw: &[u8], out: &mut Vec<(NaiveDate, f64)>) -> Result<()> {
    let mut z = zip::ZipArchive::new(Cursor::new(raw))?;
    let mut text = |name: &str| -> Result<String> {
        let mut s = String::new();
        z.by_name(name).with_context(|| name.to_string())?.read_to_string(&mut s)?;
        Ok(s)
    };
    let attr = |tag: &str, k: &str| tag.split(&format!(" {k}=\"")).nth(1).and_then(|x| x.split('"').next()).map(String::from);
    let (book, rels) = (text("xl/workbook.xml")?, text("xl/_rels/workbook.xml.rels")?);
    let id = book.split("<sheet ").skip(1).find(|s| attr(&format!(" {s}"), "name").is_some_and(|n| n.trim().ends_with("spot curve"))).and_then(|s| attr(s, "r:id")).context("no spot curve sheet")?;
    let target = rels.split("<Relationship ").skip(1).find(|s| attr(&format!(" {s}"), "Id").as_deref() == Some(&id)).and_then(|s| attr(&format!(" {s}"), "Target")).context("no sheet file")?;
    let sheet = text(&format!("xl/{}", target.trim_start_matches("/xl/")))?;
    let mut col: Option<String> = None;
    for row in sheet.split("<row ").skip(1) {
        let cells: Vec<(String, f64)> = row
            .split("<c ")
            .skip(1)
            .filter_map(|c| {
                let r = attr(&format!(" {c}"), "r")?;
                let v = c.split("<v>").nth(1)?.split("</v>").next()?.parse().ok()?;
                (!c.split('>').next()?.contains("t=\"s\"")).then(|| (r.trim_end_matches(|x: char| x.is_ascii_digit()).to_string(), v))
            })
            .collect();
        match &col {
            None => col = cells.windows(2).find(|w| (w[0].1 - 1.5).abs() < 1e-9 && (w[1].1 - 2.0).abs() < 1e-9).map(|w| w[1].0.clone()),
            Some(k) => {
                if let (Some(d), Some(y)) = (cells.iter().find(|c| c.0 == "A" && c.1 > 20_000.0), cells.iter().find(|c| &c.0 == k)) {
                    out.push((NaiveDate::from_ymd_opt(1899, 12, 30).unwrap() + Duration::days(d.1 as i64), y.1));
                }
            }
        }
    }
    anyhow::ensure!(col.is_some(), "no two-year column");
    Ok(())
}

fn boe(zips: &[Vec<u8>]) -> Result<Vec<(NaiveDate, f64)>> {
    let mut out = vec![];
    for z in zips {
        let mut z = zip::ZipArchive::new(Cursor::new(z))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            if f.name().contains("Nominal") {
                let mut raw = vec![];
                f.read_to_end(&mut raw)?;
                boe_book(&raw, &mut out)?;
            }
        }
    }
    Ok(out)
}

/// date and one column of a simple file.
fn column(raw: &[u8], sep: char, col: usize, date: &str) -> Vec<(NaiveDate, f64)> {
    String::from_utf8_lossy(raw).lines().filter_map(|l| {
        let v: Vec<String> = l.trim_start_matches('\u{feff}').split(sep).map(|x| x.trim().trim_matches('"').to_string()).collect();
        Some((NaiveDate::parse_from_str(v.first()?, date).ok()?, v.get(col)?.parse().ok()?))
    }).collect()
}

async fn yields(out: &Path) -> Result<()> {
    let ua = "q22-research/1.0";
    let boe_dir = "https://www.bankofengland.co.uk/-/media/boe/files/statistics/yield-curves/";
    let mof = "https://www.mof.go.jp/english/policy/jgbs/reference/interest_rate/";
    let (us, de, gb0, gb1, jp0, jp1, ca, au, se, ch) = tokio::join!(
        get("https://www.federalreserve.gov/datadownload/Output.aspx?rel=H15&series=bf17364827e38702b42a58cf8eaa3f78&lastobs=&from=&to=&filetype=csv&label=include&layout=seriescolumn&type=package".into(), ua),
        get("https://api.statistiken.bundesbank.de/rest/download/BBSIS/D.I.ZST.ZI.EUR.S1311.B.A604.R02XX.R.A.A._Z._Z.A?format=csv&lang=en".into(), ua),
        get(format!("{boe_dir}glcnominalddata.zip"), ua),
        get(format!("{boe_dir}latest-yield-curve-data.zip"), ua),
        get(format!("{mof}historical/jgbcme_all.csv"), ua),
        get(format!("{mof}jgbcme.csv"), ua),
        get("https://www.bankofcanada.ca/valet/observations/BD.CDN.2YR.DQ.YLD/csv?start_date=1990-01-01".into(), ua),
        get("https://www.rba.gov.au/statistics/tables/csv/f2-data.csv".into(), ua),
        get("https://api.riksbank.se/swea/v1/Observations/SEGVB2YC/1987-01-01".into(), ua),
        get("https://data.snb.ch/api/cube/rendoblid/data/csv/en".into(), ua),
    );
    let mut all: Vec<(usize, Vec<(NaiveDate, f64)>)> = vec![];
    let mut add = |c: usize, name: &str, r: Result<Vec<(NaiveDate, f64)>>| match r {
        Ok(v) if !v.is_empty() => all.push((c, v)),
        Ok(_) => println!("! {name}: the file came, but no value was found in it"),
        Err(e) => println!("! {name}: {e:#}; the short rate of the OECD stands in for it"),
    };
    let head = |raw: &[u8], name: &str| String::from_utf8_lossy(raw).lines().find_map(|l| fields(l).iter().position(|x| x == name));
    // ten years, by day: the bond of a 60/40 fund (Addendum AV)
    if let Ok(r) = &us {
        let v = column(r, ',', head(r, "RIFLGFCY10_N.B").unwrap_or(9), "%Y-%m-%d");
        let mut o = String::from("date,yield\n");
        v.iter().for_each(|(d, y)| o.push_str(&format!("{d},{y}\n")));
        std::fs::write(out.join("y10.csv"), o)?;
        println!("✓ y10.csv            {} days, {} → {}", v.len(), v.first().map_or(NaiveDate::MIN, |x| x.0), v.last().map_or(NaiveDate::MIN, |x| x.0));
    }
    add(0, "Federal Reserve", us.map(|r| column(&r, ',', head(&r, "RIFLGFCY02_N.B").unwrap_or(5), "%Y-%m-%d")));
    add(2, "Bundesbank", de.map(|r| column(&r, ',', 1, "%Y-%m-%d")));
    add(1, "Bank of England", gb0.and_then(|a| boe(&[a, gb1?])));
    add(4, "Japan's Ministry of Finance", jp0.map(|r| column(&r, ',', 2, "%Y/%m/%d")));
    add(4, "Japan's Ministry of Finance, this month", jp1.map(|r| column(&r, ',', 2, "%Y/%m/%d")));
    add(6, "Bank of Canada", ca.map(|r| column(&r, ',', 1, "%Y-%m-%d")));
    add(5, "Reserve Bank of Australia", au.map(|r| column(&r, ',', 1, "%d-%b-%Y")));
    add(9, "Riksbank", se.and_then(|r| Ok(serde_json::from_slice::<Value>(&r)?.as_array().context("not a list")?.iter().filter_map(|x| Some((x["date"].as_str()?.parse().ok()?, x["value"].as_f64()?))).collect())));
    add(8, "Swiss National Bank", ch.map(|r| String::from_utf8_lossy(&r).lines().filter(|l| l.contains("\"2J\"")).filter_map(|l| {
        let v: Vec<&str> = l.split(';').map(|x| x.trim_matches('"')).collect();
        Some((v[0].parse().ok()?, v[2].parse().ok()?))
    }).collect()));
    let mut end: BTreeMap<usize, [Option<(NaiveDate, f64)>; 10]> = BTreeMap::new();
    for (c, v) in all {
        for (d, x) in v {
            let e = &mut end.entry(month(d)).or_default()[c];
            if e.is_none_or(|e| e.0 <= d) {
                *e = Some((d, x));
            }
        }
    }
    table(&out.join("y2.csv"), &end.into_iter().map(|(m, v)| (m, v.map(|x| x.map(|x| x.1)))).collect())
}

async fn oecd_files(out: &Path) -> Result<()> {
    let ua = "q22-research/1.0";
    let end = "dimensionAtObservation=AllDimensions&format=csvfile";
    let (gdp, old, new, fin) = tokio::join!(
        get(format!("{OECD}OECD.SDD.NAD,DSD_NAMAIN1@DF_QNA_EXPENDITURE_GROWTH_OECD,/Q..{AREAS}.S1..B1GQ......GY..?startPeriod=1960-Q1&{end}"), ua),
        get(format!("{OECD}OECD.SDD.TPS,DSD_PRICES@DF_PRICES_ALL,/{AREAS}.M+Q.N.CPI.PA._T.N.GY?startPeriod=1960-01&{end}"), ua),
        get(format!("{OECD}OECD.SDD.TPS,DSD_PRICES_COICOP2018@DF_PRICES_C2018_ALL,/{AREAS}.M+Q.N.CPI.PA._T.N.GY?startPeriod=1960-01&{end}"), ua),
        get(format!("{OECD}OECD.SDD.STES,DSD_STES@DF_FINMARK,/{AREAS}.M.IR3TIB+IRSTCI+SHARE.......?startPeriod=1960-01&{end}"), ua),
    );
    let mut t = Months::new();
    for (c, p, x) in oecd(&gdp?, |_| true) {
        t.entry(period(&p).context(p)?).or_default()[c] = Some(x);
    }
    table(&out.join("gdp.csv"), &t)?;
    // the newer classification where a country has moved to it; monthly figures where there are ten years of them, else quarterly
    let mut best: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); 10];
    for raw in [new?, old?] {
        for freq in ["M", "Q"] {
            let mut by: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); 10];
            for (c, p, x) in oecd(&raw, |g| g("FREQ") == freq) {
                by[c].insert(period(&p).context(p)?, x);
            }
            for (b, n) in best.iter_mut().zip(by) {
                let (newer, long) = (n.keys().last() > b.keys().last(), n.len() >= if freq == "M" { 120 } else { 40 });
                if long && (b.is_empty() || newer && n.len() * 3 > b.len()) {
                    *b = n;
                }
            }
        }
    }
    let mut t = Months::new();
    for (c, b) in best.into_iter().enumerate() {
        for (m, x) in b {
            t.entry(m).or_default()[c] = Some(x);
        }
    }
    table(&out.join("cpi.csv"), &t)?;
    let fin = fin?;
    for (key, file) in [("IR3TIB", "rate3m.csv"), ("IRSTCI", "call.csv"), ("SHARE", "shares.csv")] {
        let mut t = Months::new();
        for (c, p, x) in oecd(&fin, |g| g("MEASURE") == key) {
            t.entry(period(&p).context(p)?).or_default()[c] = Some(x);
        }
        table(&out.join(file), &t)?;
    }
    Ok(())
}

/// Closes of one Yahoo symbol; a session that has not ended has no close yet.
pub async fn yahoo(symbol: &str) -> Result<Vec<(NaiveDate, f64)>> {
    let raw = get(format!("https://query2.finance.yahoo.com/v8/finance/chart/{symbol}?period1=-2208988800&period2=4102444800&interval=1d"), "Mozilla/5.0").await?;
    let v: Value = serde_json::from_slice(&raw)?;
    let r = &v["chart"]["result"][0];
    let tz: chrono_tz::Tz = r["meta"]["exchangeTimezoneName"].as_str().unwrap_or("UTC").parse().unwrap_or(chrono_tz::UTC);
    let today = chrono::Utc::now().with_timezone(&tz).date_naive();
    let c = &r["indicators"]["quote"][0]["close"];
    let mut out: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    for (i, t) in r["timestamp"].as_array().with_context(|| format!("no prices for {symbol}"))?.iter().enumerate() {
        if let (Some(t), Some(c)) = (t.as_i64(), c[i].as_f64()) {
            let d = chrono::DateTime::from_timestamp(t, 0).context("bad time")?.with_timezone(&tz).date_naive();
            if d < today {
                out.insert(d, c);
            }
        }
    }
    Ok(out.into_iter().collect())
}

async fn prices(out: &Path) -> Result<()> {
    let all = futures::future::join_all(YAHOO.iter().map(|(_, s)| yahoo(s))).await;
    let mut o = String::from("market,date,close\n");
    for ((n, _), v) in YAHOO.iter().zip(all) {
        let v = v?;
        println!("✓ px.csv             {n:<7} {} days, {} → {}", v.len(), v[0].0, v[v.len() - 1].0);
        for (d, c) in v {
            writeln!(o, "{n},{d},{c}")?;
        }
    }
    Ok(std::fs::write(out.join("px.csv"), o)?)
}

pub async fn fetch(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let ua = "q22-research/1.0";
    let (fx, eer, a, b, c) = tokio::join!(get("https://data.bis.org/static/bulk/WS_XRU_csv_flat.zip".into(), ua), get("https://data.bis.org/static/bulk/WS_EER_csv_flat.zip".into(), ua), yields(out), oecd_files(out), prices(out));
    let (fx, eer) = (fx?, eer?);
    std::thread::scope(|s| {
        let h = s.spawn(|| currencies(fx, out));
        trade_weighted(eer, out)?;
        h.join().unwrap()
    })?;
    a?;
    b?;
    c?;
    std::fs::write(out.join("fetched.txt"), format!("{}\n", chrono::Utc::now().format("%Y-%m-%d %H:%M UTC")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn periods_and_fields() {
        let m = |y: usize, m: usize| 12 * y + m - 1;
        assert_eq!((period("2026-11"), period("2026-Q3"), period("2026-12-21")), (Some(m(2026, 11)), Some(m(2026, 9)), Some(m(2026, 12))));
        assert_eq!(fields("a,\"b,c\",,d\r\n"), ["a", "b,c", "", "d"]);
        assert_eq!(month(NaiveDate::from_ymd_opt(1971, 1, 31).unwrap()), m(1971, 1));
        assert_eq!(column(b"\xEF\xBB\xBFDate,1Y,2Y\n1974/9/24,10.3,9.3\n1974/9/25,-,-\n", ',', 2, "%Y/%m/%d"), [(NaiveDate::from_ymd_opt(1974, 9, 24).unwrap(), 9.3)]);
        assert_eq!(NaiveDate::from_ymd_opt(1974, 9, 24).unwrap().year(), 1974);
    }
}
