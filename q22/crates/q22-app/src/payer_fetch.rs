//! `q22 fetch-payers` (Addendum BA): the calendars of those who must trade on a known day, and the share indices behind the hedges of a
//! month's end.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDate;

use crate::macro_fetch::yahoo;
use crate::perp_fetch::Archive;

/// Share index of the dollar, then of `clock_fetch::PAIRS`' currencies.
pub const SHARES: [(&str, &str); 8] = [("USD", "%5EGSPC"), ("EUR", "%5ESTOXX50E"), ("GBP", "%5EFTSE"), ("JPY", "%5EN225"), ("CHF", "%5ESSMI"), ("CAD", "%5EGSPTSE"), ("AUD", "%5EAXJO"), ("NZD", "%5ENZ50")];
/// Called or moved without notice: nobody could be ready the evening before.
const UNSCHEDULED: [&str; 2] = ["2020-03-16", "2020-05-22"];

/// Last day of each meeting on a page of the Bank of Japan: "Table : 2025 … Jan. 23 (Thurs.), 24 (Fri.) [PDF 459KB]", first cell of a row.
fn meetings(page: &str) -> Vec<NaiveDate> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (mut out, mut year) = (vec![], 0);
    for row in page.split("<tr").flat_map(|x| x.split("<caption")) {
        let cell = |s: &str| {
            let (mut t, mut on) = (String::new(), false);
            for c in s.chars() {
                match c {
                    '<' => on = false,
                    '>' => (on = true, t.push(' ')).0,
                    c if on => t.push(c),
                    _ => {}
                }
            }
            t
        };
        if let Some(y) = cell(row).split("Table : ").nth(1).and_then(|x| x.trim().get(..4)?.parse::<i32>().ok()) {
            year = y;
        }
        let Some(first) = row.split("<td").nth(1) else { continue };
        let first = cell(first);
        let (mut month, mut last) = (0u32, None);
        // words up to the size of the file: months, days, names of days in brackets
        for w in first.split("PDF").next().unwrap_or("").split([' ', ',', '\n', '\r', '\t', '.', '\u{a0}']).filter(|w| !w.is_empty()) {
            if let Some(m) = MONTHS.iter().position(|m| w.starts_with(m)) {
                month = m as u32 + 1;
            } else if let Ok(d) = w.parse::<u32>() {
                last = NaiveDate::from_ymd_opt(year, month, d).or(last);
            }
        }
        out.extend(last);
    }
    out.sort();
    out.dedup();
    out
}

pub async fn fetch(calendars: &Path, prices: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("Mozilla/5.0").timeout(std::time::Duration::from_secs(60)).build()?);
    // holidays of Japan: "2026/1/1,…" in Shift JIS, of which only the dates are read
    let raw = a.get("https://www8.cao.go.jp/chosei/shukujitsu/syukujitsu.csv").await?;
    let days: Vec<NaiveDate> = raw.split(|b| *b == b'\n').filter_map(|l| NaiveDate::parse_from_str(std::str::from_utf8(l.split(|b| *b == b',').next()?).ok()?, "%Y/%m/%d").ok()).filter(|d| *d >= NaiveDate::from_ymd_opt(2010, 1, 1).unwrap()).collect();
    anyhow::ensure!(days.len() > 250, "only {} Japanese holidays", days.len());
    std::fs::write(calendars.join("jp_holidays.csv"), format!("date\n{}\n", days.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("\n")))?;
    println!("{} holidays of Japan, {} to {}", days.len(), days[0], days[days.len() - 1]);

    let mut boj = vec![];
    for page in ["past", "index"] {
        boj.extend(meetings(&String::from_utf8_lossy(&a.get(&format!("https://www.boj.or.jp/en/mopo/mpmsche_minu/{page}.htm")).await?)));
    }
    boj.sort();
    boj.retain(|d| *d >= NaiveDate::from_ymd_opt(2010, 1, 1).unwrap() && !UNSCHEDULED.contains(&d.to_string().as_str()));
    for y in 2012..=2026 {
        let n = boj.iter().filter(|d| d.to_string().starts_with(&y.to_string())).count();
        anyhow::ensure!(if y >= 2016 { (7..=8).contains(&n) } else { (12..=15).contains(&n) }, "{n} meetings of the Bank of Japan in {y}");
    }
    std::fs::write(calendars.join("boj.csv"), format!("date,event\n{}\n", boj.iter().map(|d| format!("{d},BOJ")).collect::<Vec<_>>().join("\n")))?;
    println!("{} meetings of the Bank of Japan, {} to {}", boj.len(), boj[0], boj[boj.len() - 1]);

    let all = futures::future::join_all(SHARES.iter().map(|(_, s)| yahoo(s))).await;
    let mut csv = String::from("currency,date,close\n");
    for ((c, s), v) in SHARES.iter().zip(all) {
        let v: Vec<_> = v.with_context(|| s.to_string())?.into_iter().filter(|x| x.0 >= NaiveDate::from_ymd_opt(2011, 6, 1).unwrap()).collect();
        println!("shares of {c}: {} days, {} to {}", v.len(), v[0].0, v[v.len() - 1].0);
        v.iter().for_each(|(d, x)| csv.push_str(&format!("{c},{d},{x}\n")));
    }
    std::fs::create_dir_all(prices)?;
    std::fs::write(prices.join("shares.csv"), csv)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_day_of_each_meeting() {
        let page = r#"<table><caption>Table : 2025</caption><tr><th>Date of MPM</th></tr>
<tr><td><a href="/x/k250124a.pdf">Jan. 23 (Thurs.), 24 (Fri.) [PDF 459KB]</a></td><td>Jan. 24 (Fri.) [PDF 1,945KB]</td><td>Feb. 3 (Mon.)</td></tr>
<tr><td>Apr. 30 (Wed.),
 May 1 (Thurs.) [PDF 352KB]</td><td>May 1 (Thurs.)</td></tr></table>
<table><caption>Table : 2020</caption><tr><td><a>Sept. 16 (Wed.), 17 (Thurs.) [PDF 218KB]</a> [<a>HTML</a>]</td><td>-</td></tr><tr><td>June&nbsp;15 (Mon.)</td></tr></table>"#;
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
        assert_eq!(meetings(page), vec![d(2020, 9, 17), d(2025, 1, 24), d(2025, 5, 1)]);
    }
}
