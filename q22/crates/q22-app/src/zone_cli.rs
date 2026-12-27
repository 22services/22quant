//! Addendum AJ. `q22 fetch-zone`: which perpetual contracts were in Bybit's Innovation Zone, day by day, from Bybit's own
//! public notices. `q22 zone`: the funding book without them, as the firm's low-cap clause (S2.A5) requires.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::NaiveDate;
use futures::StreamExt;
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::premia::{self as pm, CapRule, Perp, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{load_perps, Data, Style, What, FIRM, RISK};
use crate::perp_fetch::Archive;
use crate::premia_cli::{boot, cut, d, f, sharpe, Win};

const SITEMAP: &str = "https://announcements.bybit.com/sitemap.xml";
/// The zone of perpetual contracts opened on 2024-09-10.
const OPENED: (i32, u32, u32) = (2024, 9, 10);

// ───── the notices ─────

pub struct Notice {
    pub url: String,
    pub title: String,
    pub day: NaiveDate,
    pub text: String,
}

/// Every piece of text of a notice's nested structure, in reading order.
fn words(x: &Value, out: &mut String) {
    match x {
        Value::Object(m) => {
            if let Some(Value::String(s)) = m.get("text") {
                *out += s;
                out.push(' ');
            }
            m.iter().filter(|(k, _)| *k != "text").for_each(|(_, v)| words(v, out));
        }
        Value::Array(v) => v.iter().for_each(|v| words(v, out)),
        _ => {}
    }
}

/// HTML → text.
fn plain(html: &str) -> String {
    let mut inside = false;
    let s: String = html
        .chars()
        .map(|c| {
            inside = c == '<' || (inside && c != '>');
            if inside || c == '>' { ' ' } else { c }
        })
        .collect();
    s.replace("&nbsp;", " ").replace("&amp;", "&")
}

/// The data that a page of announcements.bybit.com carries about its own notice.
pub fn notice(url: &str, page: &str) -> Option<Notice> {
    let j = page.split("id=\"__NEXT_DATA__\"").nth(1)?.split_once('>')?.1.split("</script>").next()?;
    let x: Value = serde_json::from_str(j).ok()?;
    let a = x.pointer("/props/pageProps/articleDetail")?;
    let title = a["title"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = String::new();
    match &a["content"] {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(v) => words(&v, &mut text),
            Err(_) => text = plain(s),
        },
        v => words(v, &mut text),
    }
    if contracts(&text).is_empty() {
        text = plain(a["content_html"].as_str().unwrap_or(""));
    }
    Some(Notice { url: url.to_string(), title, day: a["date"].as_str()?.get(..10)?.parse().ok()?, text })
}

/// The perpetual contracts named in a text: `MOODENGUSDT`, not `usdt`, not a spot pair (`TOSHI/USDT`), not a piece of an address.
pub fn contracts(s: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut from = 0;
    for w in s.split(|c: char| !c.is_alphanumeric()) {
        let at = from;
        from += w.len();
        from += s[from..].chars().next().map_or(0, char::len_utf8);
        if w.len() > 4 && w.ends_with("USDT") && !w.contains(char::is_lowercase) && !s[..at].ends_with('/') && !out.iter().any(|x| x == w) {
            out.push(w.to_string());
        }
    }
    out
}

/// The first date written like `Oct 31, 2024`.
fn first_date(s: &str) -> Option<NaiveDate> {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let w: Vec<&str> = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    w.windows(3).find_map(|w| {
        let m = M.iter().position(|m| w[0].starts_with(m) && w[0].chars().all(char::is_alphabetic))?;
        NaiveDate::from_ymd_opt(w[2].parse().ok().filter(|y| (2020..2100).contains(y))?, m as u32 + 1, w[1].parse().ok()?)
    })
}

/// What a notice says about the zone: (true = its contracts enter, false = they leave; the day; the contracts).
pub fn says(n: &Notice) -> Option<(bool, NaiveDate, Vec<String>)> {
    let t = n.title.to_lowercase();
    let mut c = contracts(&n.title);
    contracts(&n.text).into_iter().for_each(|x| if !c.contains(&x) { c.push(x) });
    let zone = |s: &str| s.to_lowercase().contains("innovation zone");
    let listing = t.replace(' ', "").starts_with("newlisting") || t.contains("to list");
    let (enters, day) = if t.contains("main board to innovation zone") {
        (true, first_date(&n.text).unwrap_or(n.day))
    } else if zone(&t) && (t.contains("main board") || t.contains("moving out") || t.contains("removed")) {
        (false, first_date(&n.text).unwrap_or(n.day))
    } else if listing && (zone(&t) || zone(&n.text)) {
        (true, n.day)
    } else {
        return None;
    };
    // a listing is about the contracts of its title; the others are lists
    if listing && !contracts(&n.title).is_empty() {
        c = contracts(&n.title);
    }
    Some((enters, day, c)).filter(|x| !x.2.is_empty())
}

pub struct Stay {
    pub contract: String,
    pub from: NaiveDate,
    pub to: Option<NaiveDate>,
    pub notice: String,
}

/// The notices put end to end: each contract's stays in the zone, and the exits that no notice of entry explains (such a
/// contract is taken as in the zone since it opened).
pub fn stays(notices: &[Notice]) -> (Vec<Stay>, Vec<String>) {
    let mut e: Vec<(NaiveDate, bool, String, &str)> = notices.iter().filter_map(|n| Some((says(n)?, n))).flat_map(|((i, day, c), n)| c.into_iter().map(move |c| (day, i, c, n.url.as_str()))).collect();
    e.sort();
    let (mut out, mut holes): (Vec<Stay>, Vec<String>) = (vec![], vec![]);
    for (day, enters, c, url) in e {
        let open = out.iter_mut().find(|s| s.contract == c && s.to.is_none());
        match (enters, open) {
            (true, None) => out.push(Stay { contract: c, from: day, to: None, notice: url.to_string() }),
            (true, Some(_)) => {}
            (false, Some(s)) => s.to = Some(day),
            (false, None) => {
                holes.push(c.clone());
                out.push(Stay { contract: c, from: d(OPENED.0, OPENED.1, OPENED.2), to: Some(day), notice: url.to_string() });
            }
        }
    }
    out.sort_by(|a, b| (a.from, &a.contract).cmp(&(b.from, &b.contract)));
    (out, holes)
}

pub async fn fetch(out: &Path) -> Result<()> {
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(60)).build()?);
    let t0 = std::time::Instant::now();
    let tag = |s: &str, t: &str| -> Vec<String> { s.split(&format!("<{t}>")).skip(1).filter_map(|x| x.split("</").next()).map(str::to_string).collect() };
    let mut pages: Vec<String> = vec![];
    for m in tag(&String::from_utf8_lossy(&a.get(SITEMAP).await?), "loc").iter().filter(|u| u.contains("/sitemap-en.xml") || u.contains("/sitemap-en-")) {
        // `sitemap-en-2.xml` is English too, `sitemap-en-GB.xml` is a region's copy
        if m.rsplit("sitemap-en").next().is_some_and(|x| x.chars().any(|c| c.is_ascii_uppercase())) {
            continue;
        }
        let s = String::from_utf8_lossy(&a.get(m).await?).to_string();
        pages.extend(s.split("<url>").skip(1).filter_map(|b| {
            let u = tag(b, "loc").into_iter().next()?;
            let of = |w: &[&str]| w.iter().any(|w| u.contains(w));
            let recent = tag(b, "lastmod").first().is_none_or(|x| x.as_str() >= "2024-09-01");
            (recent && of(&["perpetual", "innovation-zone", "main-board"]) && !of(&["delist", "tradfi", "xstock", "pre-ipo"])).then_some(u)
        }));
    }
    println!("  {} notices to read", pages.len());
    let mut st = futures::stream::iter(pages)
        .map(|u| {
            let a = a.clone();
            async move {
                let b = a.get(&u).await?;
                tokio::time::sleep(Duration::from_millis(250)).await;
                Ok::<_, anyhow::Error>(notice(&u, &String::from_utf8_lossy(&b)).with_context(|| format!("{u}: unknown format"))?)
            }
        })
        .buffer_unordered(6);
    let mut n: Vec<Notice> = vec![];
    while let Some(x) = st.next().await {
        n.push(x?);
        if n.len() % 200 == 0 {
            println!("  {} read ({:.0} s)", n.len(), t0.elapsed().as_secs_f64());
        }
    }
    let (s, holes) = stays(&n);
    let body: String = s.iter().map(|x| format!("{},{},{},{}\n", x.contract, x.from, x.to.map_or(String::new(), |t| t.to_string()), x.notice)).collect();
    std::fs::write(out.join("bybit_zone.csv"), format!("contract,from,to,notice\n{body}"))?;
    println!("✓ {} notices: {} stays in the zone, {} ended; exits without an entry: {holes:?} ({:.0} s)", n.len(), s.len(), s.iter().filter(|x| x.to.is_some()).count(), t0.elapsed().as_secs_f64());
    Ok(())
}

// ───── the book ─────

/// What the positions taken on days chosen by `on` added to a book, before trading costs, and their share of its size.
fn earned(w: &World, s: &Sleeve, on: &[Vec<bool>], x: &Win) -> (f64, f64) {
    let (a, b) = (ct::idx(x.1), ct::idx(x.2));
    let (mut gain, mut part, mut all) = (0.0, 0.0, 0.0);
    for t in a..=b {
        for &(i, v) in &s.w[t - 1] {
            let (p, v) = (&w.perps[i], v * s.k[t - 1] * RISK.sigma);
            all += v.abs();
            if on[i][t - 1] {
                part += v.abs();
                if p.c[t].is_finite() {
                    gain += v * (p.c[t] / p.c[t - 1] - 1.0 - Some(p.fund[t]).filter(|f| f.is_finite()).unwrap_or(0.0));
                }
            }
        }
    }
    (36500.0 * gain / (b - a + 1) as f64, 100.0 * part / all)
}

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let (z, z_known) = (d(2026, 11, 30), d(2026, 7, 14));
    let opened = d(OPENED.0, OPENED.1, OPENED.2);
    let mut perps = load_perps(dir, caps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let zone = pm::load_zone(&dir.join("bybit_zone.csv"), &dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let style = Style { by_risk: true, until_median: false };
    let world = |p: Vec<Perp>| style.world(World::new(p, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]));
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    // the strictest reading of "newly listed coins"
    let young: Vec<Vec<bool>> = twins.iter().map(|y| y.on.iter().position(|x| *x).unwrap_or(n)).map(|first| (0..n).map(|t| t < first + 365).collect()).collect();

    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AJ — the funding book (weights by risk, Addendum AF) without the contracts of Bybit's Innovation Zone\nσ* {:.2}% a day, costs {:.0} bp, market caps from {caps}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;
    let (mut table, mut parts) = (String::new(), String::new());
    let (mut account, mut bar, mut tj) = (true, true, vec![]);
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        let dt = Data::new(if hole == 0 { z } else { z_known });
        let label = format!("unknown market cap {}, hole in the upload {}", if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        let with = |mut p: Vec<Perp>, no: &[&Vec<Vec<bool>>]| -> World {
            for (i, x) in p.iter_mut().enumerate() {
                x.venue = Some((0..n).map(|t| masks[hole][i][t] && !no.iter().any(|m| m[i][t])).collect());
            }
            pm::allow(&mut p, rule);
            world(p)
        };
        let all = |w: &World| pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let alone = |w: &World| -> (Sleeve, Vec<Day>) {
            let s = pm::cross_section(w, &all(w), Score::Carry, None);
            let b = pm::simulate(w, &[&s], 1.0, &RISK, dt.a0, dt.z).0;
            (s, b)
        };
        let since: Win = ("since 2024-09-10", opened, dt.z);
        let early: Win = ("2021-07–2022", d(2021, 7, 1), d(2022, 12, 31));
        let test = dt.wins[1];

        // the book as it was, and what the zone's contracts did in it
        let w = with(std::mem::take(&mut perps), &[]);
        let (s, af) = alone(&w);
        let m = all(&w);
        let (mut days, mut inside, mut who) = (0, 0, BTreeMap::<String, usize>::new());
        for t in ct::idx(since.1)..=ct::idx(since.2) {
            for &i in m[t].iter().filter(|&&i| w.perps[i].allowed[t]) {
                days += 1;
                if zone[i][t] {
                    inside += 1;
                    *who.entry(w.perps[i].sym.clone()).or_default() += 1;
                }
            }
        }
        let mut who: Vec<(String, usize)> = who.into_iter().collect();
        who.sort_by_key(|x| std::cmp::Reverse(x.1));
        let (gain, part) = earned(&w, &s, &zone, &since);
        writeln!(parts, "   {label}\n      {inside} of {days} contract-days since {opened} were in the zone ({:.1}%); {part:.1}% of the book's size; they added {gain:+.1}% a year of the balance before costs\n      {} contracts: {}", 100.0 * inside as f64 / days as f64, who.len(), who.iter().take(40).map(|x| format!("{} {}", x.0.trim_end_matches("USDT"), x.1)).collect::<Vec<_>>().join(", "))?;

        // the strictest reading, then the book of the contract
        let w = with(w.perps, &[&zone, &young]);
        let strict = alone(&w).1;
        let strict_ev = f(&boot(&cut(&strict, &test), &FIRM, 51), "ev");
        let w = with(w.perps, &[&zone]);
        let (v, g, t_all, _) = dt.evaluate(&mut o, &w, &What::carry(), &label, 1000, 0x0AE1_0000 + 0x4_0000 * k as u64)?;
        perps = w.perps;

        let st = |b: &[Day], x: &Win| ct::stats(&cut(b, x));
        let (now, first) = (st(&t_all.book, &test), st(&t_all.book, &early));
        let ok = f(&now, "t") >= 3.0 && f(&first, "mean_year") > 0.0;
        account &= g.iter().all(|x| *x);
        bar &= ok;
        let show = |b: &[Day]| format!("2023–26 {:+.2} (t {:+.2}), 2023–24 {:+.2}, 2025–26 {:+.2}, since 2024-09-10 {:+.2} | net a year 2021-07–2022 {:+.1}%, 2023–26 {:+.1}%", f(&st(b, &test), "sharpe"), f(&st(b, &test), "t"), sharpe(&cut(b, &dt.wins[2])), sharpe(&cut(b, &dt.wins[3])), sharpe(&cut(b, &since)), 100.0 * f(&st(b, &early), "mean_year"), 100.0 * f(&st(b, &test), "mean_year"));
        writeln!(table, "   {label}\n      with the zone (AF)      {} | EV {:+.0} $\n      without it              {} | EV bias-corrected {:+.0} against {:+.0} $ | account {} | bar {}\n      nor any contract under 365 days on Bybit: {} | EV {strict_ev:+.0} $", show(&af), f(&boot(&cut(&af, &test), &FIRM, 51), "ev"), show(&t_all.book), f(&v, "bias_corrected"), f(&v, "no_edge"), g.map(|x| if x { "PASS" } else { "FAIL" }).join(" "), if ok { "PASS" } else { "FAIL" }, show(&strict))?;
        tj.push(json!({"run": label, "contract_days": days, "in_zone": inside, "share_of_size": part, "earned_year": gain, "who": who, "af": st(&af, &test), "af_early": st(&af, &early), "now": now, "now_early": first, "strict": st(&strict, &test), "strict_early": st(&strict, &early), "strict_ev": strict_ev, "bar": ok}));
        js.insert(format!("run{}", k + 1), v);
    }
    writeln!(o, "\nTHE ZONE INSIDE THE BOOK OF ADDENDUM AF\n{parts}\nSUMMARY (net Sharpe; account gates: skill, goal, prudence, not just the contract)\n{table}")?;
    writeln!(o, "GATES OF ADDENDUM AJ: 1 the account in the four runs {} | 2 the owner's bar in the four runs {}", if account { "PASS" } else { "FAIL" }, if bar { "PASS" } else { "FAIL" })?;
    js.insert("table".into(), json!(tj));
    js.insert("gates".into(), json!([account, bar]));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(title: &str, day: &str, text: &str) -> Notice {
        Notice { url: title.into(), title: title.into(), day: day.parse().unwrap(), text: text.into() }
    }

    #[test]
    fn only_perpetual_contracts_are_names() {
        assert_eq!(contracts("The BUSDT, 牛来USDT and 1000XUSDT contracts (usdt, USDT, TOSHI/USDT) https://x.com/trade/usdt/MOODENGUSDT BUSDT"), ["BUSDT", "牛来USDT", "1000XUSDT"]);
        assert_eq!(contracts("New listing : 1000MUMUUSDT Perpetual Contract"), ["1000MUMUUSDT"]);
    }

    #[test]
    fn dates_as_bybit_writes_them() {
        assert_eq!(first_date("will be moved out on Oct 31, 2024, 8:00AM UTC, not Nov 2, 2024"), Some(d(2024, 10, 31)));
        assert_eq!(first_date("at 2025-09-08 08:10 (UTC)"), None);
    }

    #[test]
    fn a_page_carries_its_notice() {
        let page = |c: &str| format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{{\"props\":{{\"pageProps\":{{\"articleDetail\":{{\"title\":\"A  B\",\"date\":\"2025-05-28T10:00:00.000Z\",{c}}}}}}}}}</script></html>");
        let a = notice("u", &page("\"content\":[{\"children\":[{\"text\":\"The AUSDT\"},{\"text\":\"contract\"}]}]")).unwrap();
        assert_eq!((a.title.as_str(), a.day, a.text.as_str()), ("A B", d(2025, 5, 28), "The AUSDT contract "));
        // the newer pages keep their text in HTML
        let b = notice("u", &page("\"content\":\"\",\"content_html\":\"<p>MUSDT,&nbsp;<b>VVVUSDT</b> on Oct 20, 2026</p>\"")).unwrap();
        assert_eq!((contracts(&b.text), first_date(&b.text)), (vec!["MUSDT".to_string(), "VVVUSDT".to_string()], Some(d(2026, 10, 20))));
        assert!(notice("u", "<html></html>").is_none());
    }

    #[test]
    fn notices_put_end_to_end() {
        let v = [
            n("New Listing: AUSDT Perpetual Contract in Innovation Zone, with up to 12.5x leverage", "2024-10-01", "Bybit has listed the AUSDT Perpetual Contract in Innovation Zone"),
            // the zone is only in the text
            n("New Listing: BUSDT Perpetual Contract, with up to 12.5x leverage", "2024-10-02", "- The BUSDT contract is listed in the Innovation Zone, which means a higher fee"),
            n("New listing: CUSDT Perpetual Contract, with up to 50x leverage", "2024-10-03", "Bybit has listed the CUSDT Perpetual Contract."),
            n("AUSDT: Moving Out from Innovation Zone to Main Board Trading Zone", "2024-10-30", "The AUSDT contract will be moved out on Oct 31, 2024, 8:00AM UTC."),
            n("Selected Perpetual Contracts Moved from Main Board to Innovation Zone", "2025-10-30", "Starting from Oct 30, 2025, 9:00AM UTC, CUSDT AUSDT will be migrated"),
            n("DUSDT Migration From Innovation Zone to Main Board Trading Zone", "2025-01-22", "on Jan 23, 2025, 10:00AM UTC"),
            n("Migration of TOSHI/USDT to Main Board Trading Zone", "2025-03-28", "spot only, on Mar 31, 2025"),
        ];
        let (s, holes) = stays(&v);
        let got: Vec<(&str, NaiveDate, Option<NaiveDate>)> = s.iter().map(|x| (x.contract.as_str(), x.from, x.to)).collect();
        assert_eq!(got, [
            ("DUSDT", d(2024, 9, 10), Some(d(2025, 1, 23))),
            ("AUSDT", d(2024, 10, 1), Some(d(2024, 10, 31))),
            ("BUSDT", d(2024, 10, 2), None),
            ("AUSDT", d(2025, 10, 30), None),
            ("CUSDT", d(2025, 10, 30), None),
        ]);
        assert_eq!(holes, ["DUSDT"]);
    }
}
