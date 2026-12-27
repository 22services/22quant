//! `q22 shares` (Addendum AS): US shares held at constant risk in the prop account, a hundred years alone, then beside the funding book.

use std::fmt::Write;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::contract_book::Plan;
use q22_research::crypto_trend::{self as ct, Attempt, Day, Firm};
use q22_research::phases::{newey_west_t, variance_ratio};
use q22_research::premia::{self as pm, Sleeve, ETFS};
use q22_research::shares::{hold, load, Size};
use serde_json::{json, Value};

use crate::betas_cli::{each_run, ev, flat, nets, LAG};
use crate::carry_book_cli::{FIRM, RISK};
use crate::premia_cli::{corr, cut, d, f, line, Win, H};

const FRENCH: &str = "https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/ftp/F-F_Research_Data_Factors_daily_CSV.zip";
const YAHOO: &str = "https://query2.finance.yahoo.com/v8/finance/chart/%5EGSPC?period1=-1325635200&period2=4102444800&interval=1d";
/// What a long pays a year above the T-bill (Addendum AC).
const PREMIUM: f64 = 0.01;
const PATHS: usize = 20_000;

/// `q22 fetch-shares`: the daily return of all US shares and the T-bill since 1926 (Kenneth R. French's data library), and the lows of the
/// S&P 500 since 1962 (Yahoo).
pub async fn fetch(out: &Path) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let get = |url: &'static str, agent: &'static str| async move { anyhow::Ok(reqwest::Client::builder().user_agent(agent).build()?.get(url).send().await?.error_for_status()?.bytes().await?) };
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(get(FRENCH, "q22-research/1.0").await?))?;
    let (mut raw, mut csv, mut n) = (vec![], String::from("date,excess,rf\n"), 0);
    zip.by_index(0)?.read_to_end(&mut raw)?;
    for l in String::from_utf8_lossy(&raw).lines() {
        let v: Vec<&str> = l.split(',').map(str::trim).collect();
        if let (5, Ok(day)) = (v.len(), NaiveDate::parse_from_str(v[0], "%Y%m%d")) {
            writeln!(csv, "{day},{},{}", v[1].parse::<f64>()?, v[4].parse::<f64>()?)?;
            n += 1;
        }
    }
    std::fs::write(out.join("us_market.csv"), &csv)?;
    println!("✓ all US shares: {n} days, last {}", csv.lines().last().unwrap_or(""));
    let v: Value = serde_json::from_slice(&get(YAHOO, "Mozilla/5.0").await?)?;
    let r = &v["chart"]["result"][0];
    let q = &r["indicators"]["quote"][0];
    let (mut csv, mut n) = (String::from("date,low,close\n"), 0);
    for (i, ts) in r["timestamp"].as_array().context("no S&P 500 prices")?.iter().enumerate() {
        let g = |k: &str| q[k][i].as_f64();
        if let (Some(ts), Some(h), Some(l), Some(c)) = (ts.as_i64(), g("high"), g("low"), g("close")) {
            if h > l && l > 0.0 {
                let day = chrono::DateTime::from_timestamp(ts, 0).context("bad time")?.with_timezone(&chrono_tz::America::New_York).date_naive();
                writeln!(csv, "{day},{l},{c}")?;
                n += 1;
            }
        }
    }
    std::fs::write(out.join("sp500_range.csv"), &csv)?;
    println!("✓ S&P 500 lows: {n} days from {}", csv.lines().nth(1).unwrap_or(""));
    Ok(())
}

/// `q22 shares-today`: how much of SPY (or QQQ) the book of Addendum AS holds after New York's last close.
pub async fn today(market: &str, balance: f64, held: Option<f64>) -> Result<()> {
    let to = chrono::Utc::now().timestamp();
    let url = format!("https://query2.finance.yahoo.com/v8/finance/chart/{market}?period1={}&period2={to}&interval=1d&events=div,splits", to - 3 * 366 * 86_400);
    let v: Value = reqwest::Client::builder().user_agent("Mozilla/5.0").build()?.get(url).send().await?.error_for_status()?.json().await?;
    let r = &v["chart"]["result"][0];
    let (times, adj) = (r["timestamp"].as_array().with_context(|| format!("no {market} prices"))?, &r["indicators"]["adjclose"][0]["adjclose"]);
    // a session that is still open has no close yet
    let open = chrono::Utc::now().with_timezone(&chrono_tz::America::New_York);
    let days: Vec<(NaiveDate, f64)> = times.iter().enumerate().filter_map(|(i, t)| Some((chrono::DateTime::from_timestamp(t.as_i64()?, 0)?.with_timezone(&chrono_tz::America::New_York).date_naive(), adj[i].as_f64()?))).filter(|x| x.0 < open.date_naive() || open.time() >= chrono::NaiveTime::from_hms_opt(16, 5, 0).unwrap()).collect();
    let c: Vec<f64> = days.iter().map(|x| x.1).collect();
    let vol = *q22_research::contract_book::riskmetrics(&c, &(1..=c.len() as u32).collect::<Vec<_>>()).last().with_context(|| format!("no {market} prices"))?;
    let of = |sigma: f64| (sigma / vol).min(RISK.cap) * balance;
    let (alone, beside) = (of(RISK.sigma), of(RISK.sigma / 2f64.sqrt()));
    println!("{market} after the close of {}: a usual day moves {:.2}%", days[days.len() - 1].0, 100.0 * vol);
    println!("   shares alone in the account of {balance:.0} $:      hold {alone:>8.0} $ of the {market} contract, long");
    println!("   with the funding book in the same account:  hold {beside:>8.0} $");
    println!("   out for the day once the account is {:.0} $ under the day's high: {market} {:.1}% down when alone", RISK.stop * balance, 100.0 * RISK.stop * balance / alone);
    if let Some(h) = held {
        println!("   you hold {h:.0} $: {}", if (h - alone).abs() > 0.2 * alone { format!("{} {:.0} $", if h < alone { "buy" } else { "sell" }, (h - alone).abs()) } else { "within 20%, no trade".into() });
    }
    Ok(())
}

fn worth(v: &[Day], firm: &Firm) -> Value {
    ct::summary(&ct::bootstrap_blocks(v, firm, H, PATHS, 71, LAG), firm)
}

/// Net result a year, volatility of a calendar day, Sharpe, t, t allowing for phases, deepest loss.
fn sums(v: &[Day]) -> [f64; 6] {
    let s = ct::stats(v);
    [100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year") / 365f64.sqrt(), f(&s, "sharpe"), f(&s, "t"), newey_west_t(&nets(v), LAG), 100.0 * f(&s, "mdd")]
}

/// A hundred years alone: gates 1 and 2.
fn century(shares: &Path, o: &mut String, js: &mut serde_json::Map<String, Value>) -> Result<[bool; 2]> {
    let rows = load(&shares.join("us_market.csv"), &shares.join("sp500_range.csv"))?;
    let (v, stops) = hold(&rows, Size::Risk, &RISK, PREMIUM, false);
    let (from, to) = (v[0].date, v[v.len() - 1].date);
    let years = v.len() as f64 / 365.25;
    let s = ct::stats(&v);
    let a = sums(&v);
    writeln!(o, "\n═══ US SHARES ALWAYS HELD, {from} → {to} ═══")?;
    writeln!(o, "   {:+.1}% a year of the balance after costs (financing above the T-bill −{:.1}, trades −{:.1}) | Sharpe {:+.2}, t {:+.2}, allowing for phases {:+.2} | variance ratio 90 d {:.2} | deepest loss, fixed size, {:.0}%", a[0], 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"), a[2], a[3], a[4], variance_ratio(&nets(&v), LAG), a[5])?;
    let held: Vec<f64> = v.iter().map(|x| x.gross).collect();
    writeln!(o, "   held on average {:.2}× the balance, at the ceiling on {:.0}% of days; the stop was touched on {stops} days, one every {:.1} years; the firm's 5% limit on {} days", held.iter().sum::<f64>() / held.len() as f64, 100.0 * held.iter().filter(|x| **x > 0.99 * RISK.cap).count() as f64 / held.len() as f64, years / stops.max(1) as f64, v.iter().filter(|x| x.worst.min(x.net) <= -FIRM.daily).count())?;
    let (w, w0) = (worth(&v, &FIRM), worth(&flat(&v), &FIRM));
    writeln!(o, "   an evaluation:                {}", line(&w))?;
    writeln!(o, "   the same without its average: {}", line(&w0))?;
    let real = ct::summary(&ct::rolling(&v, &FIRM, H, 5), &FIRM);
    writeln!(o, "   real history, a start every 5 days: {}", line(&real))?;
    let mut good = 0;
    let mut dec = vec![];
    writeln!(o, "\n   decade       net/yr  Sharpe   EV      without its average   deepest loss")?;
    for k in 0..10 {
        let y = 1927 + 10 * k;
        let x = cut(&v, &("", d(y, 1, 1), d(y + 9, 12, 31)));
        let (b, e, e0) = (sums(&x), f(&worth(&x, &FIRM), "ev"), f(&worth(&flat(&x), &FIRM), "ev"));
        let ok = e > 0.0 && e > e0;
        good += ok as usize;
        writeln!(o, "   {y}–{}  {:>+6.1}%  {:>+5.2}  {e:>+6.0} $  {e0:>+6.0} $  {}  {:>8.0}%", y + 9, b[0], b[2], if ok { "yes" } else { "NO " }, b[5])?;
        dec.push(json!({"from": y, "sums": b, "ev": e, "ev_without_average": e0}));
    }
    writeln!(o, "   worth more than its fee and than the same without its average: {good} decades of 10")?;

    writeln!(o, "\n   variants                                      net/yr  Sharpe      t  phases       EV  without its average")?;
    let mut vars = vec![];
    let prudent = Firm { one_payout: true, ..FIRM };
    let since = |v: Vec<Day>| cut(&v, &("", d(1962, 1, 2), to));
    let cheap = Plan { cost: RISK.cost / 2.0, stop_cost: RISK.stop_cost / 2.0, ..RISK };
    let run = |size, plan: &Plan, premium, credit| hold(&rows, size, plan, premium, credit).0;
    for (name, x, firm) in [
        ("as registered", v.clone(), &FIRM),
        ("financing 3% above the T-bill", run(Size::Risk, &RISK, 0.03, false), &FIRM),
        ("financing 5% above the T-bill", run(Size::Risk, &RISK, 0.05, false), &FIRM),
        ("trades at half the cost", run(Size::Risk, &cheap, PREMIUM, false), &FIRM),
        ("the stop fills at −3%", run(Size::Risk, &RISK, PREMIUM, true), &FIRM),
        ("since 1962, real lows", since(v.clone()), &FIRM),
        ("always 1× the balance, no constant risk", run(Size::Fixed(1.0), &RISK, PREMIUM, false), &FIRM),
        ("always the average of the constant-risk book", run(Size::Fixed(held.iter().sum::<f64>() / held.len() as f64), &RISK, PREMIUM, false), &FIRM),
        ("one payout only", v.clone(), &prudent),
    ] {
        let (b, e, e0) = (sums(&x), f(&worth(&x, firm), "ev"), f(&worth(&flat(&x), firm), "ev"));
        writeln!(o, "   {name:<44} {:>+6.1}%  {:>+5.2}  {:>+5.2}  {:>+5.2}  {e:>+6.0} $  {e0:>+6.0} $", b[0], b[2], b[3], b[4])?;
        vars.push(json!({"variant": name, "sums": b, "ev": e, "ev_without_average": e0}));
    }
    writeln!(o, "\n   its worst days (market, result of the account)")?;
    let mut bad: Vec<&Day> = v.iter().collect();
    bad.sort_by(|a, b| a.net.total_cmp(&b.net));
    let of = |t: NaiveDate| rows.iter().find(|r| r.date == t).unwrap();
    for x in &bad[..8] {
        writeln!(o, "   {}: {:>+6.1}% → {:>+5.1}% (low of the day {:>+5.1}%)", x.date, 100.0 * of(x.date).total, 100.0 * x.net, 100.0 * x.worst)?;
    }
    js.insert("century".into(), json!({"sums": a, "stats": s, "stops": stops, "evaluation": w, "without_average": w0, "real_history": real, "decades": dec, "variants": vars, "worst_days": bad[..8].iter().map(|x| json!([x.date.to_string(), of(x.date).total, x.net, x.worst])).collect::<Vec<_>>()}));
    js.insert("daily".into(), json!(v.iter().map(|x| json!([x.date.to_string(), x.net, x.worst, x.gross])).collect::<Vec<_>>()));
    Ok([a[4] >= 3.0, f(&w, "ev") > 0.0 && f(&w, "ev") > f(&w0, "ev") && good >= 8])
}

pub fn run(dir: &Path, shares: &Path, caps: &str, out: &Path) -> Result<()> {
    let (mut o, mut js) = (String::new(), serde_json::Map::new());
    writeln!(o, "Addendum AS — US shares always held, {:.2}% of risk a trading day, at most {}× the balance; HyroTrader Two-Step $100K, {} $", 100.0 * RISK.sigma, RISK.cap, FIRM.fee)?;
    let alone = century(shares, &mut o, &mut js)?;
    // more evidence than the funding book alone; the owner's bar; no loss in 2021–22
    let mut g = [true; 3];
    each_run(dir, caps, |r| {
        writeln!(o, "\n═══ BESIDE THE FUNDING BOOK, {} ═══", r.label)?;
        let of = |t: &str| pm::held(&r.w, ETFS.iter().position(|e| e.0 == t).unwrap());
        let (spy, qqq, gld) = (of("SPY"), of("QQQ"), of("GLD"));
        let play = |s: &[&Sleeve]| pm::simulate(&r.w, s, s.len() as f64, &RISK, r.start, r.z).0;
        let books = [("shares (SPY)", play(&[&spy])), ("funding", play(&[&r.plain])), ("BOTH", play(&[&r.plain, &spy])), ("with QQQ", play(&[&r.plain, &qqq])), ("with SPY and gold", play(&[&r.plain, &spy, &gld]))];
        let wins: [Win; 5] = [("2021-07–2022", r.start, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), r.z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), r.z), ("all", r.start, r.z)];
        let mut rows = vec![];
        let mut key = vec![];
        for (name, b) in &books {
            let mut t = [0.0; 5];
            for (i, x) in wins.iter().enumerate() {
                let c = cut(b, x);
                let s = sums(&c);
                let (e, e0) = if i == 0 || i == 1 || i == 4 { (ev(&c, LAG), ev(&flat(&c), LAG)) } else { (f64::NAN, f64::NAN) };
                writeln!(o, "   {:<18} {:<13} net {:>+6.1}% a year  Sharpe {:>+5.2}  t {:>+5.2}, allowing for phases {:>+5.2}  deepest loss {:>4.1}%{}", if i == 0 { name } else { "" }, x.0, s[0], s[2], s[3], s[4], s[5], if e.is_nan() { String::new() } else { format!("  EV {e:>+6.0} $, without its average {e0:>+6.0} $") })?;
                t[i] = if i == 0 { s[0] } else { s[4] };
                rows.push(json!({"book": name, "window": x.0, "sums": s, "ev": e, "ev_without_average": e0}));
            }
            key.push(t);
        }
        g[0] &= key[2][4] > key[1][4];
        g[1] &= key[2][1] >= 3.0;
        g[2] &= key[2][0] > 0.0;
        writeln!(o, "   net by year, %:    {}", (2021..=2026).map(|y| format!("{y:>8}")).collect::<String>())?;
        for (name, b) in &books {
            writeln!(o, "   {name:<18} {}", (2021..=2026).map(|y| format!("{:>+8.1}", 100.0 * b.iter().filter(|x| x.date.year() == y).map(|x| x.net).sum::<f64>())).collect::<String>())?;
        }
        let a: Vec<Attempt> = ct::rolling(&cut(&books[2].1, &wins[1]), &FIRM, H, 5);
        writeln!(o, "   shares and funding: correlation of their days {:+.2} (2021-07–2022 {:+.2}, 2023–26 {:+.2}); real history of BOTH in 2023–26, a start every 5 days: EV {:+.0} $", corr(&books[0].1, &books[1].1), corr(&cut(&books[0].1, &wins[0]), &cut(&books[1].1, &wins[0])), corr(&cut(&books[0].1, &wins[1]), &cut(&books[1].1, &wins[1])), f(&ct::summary(&a, &FIRM), "ev"))?;
        js.insert(format!("run{}", r.k + 1), json!({"rows": rows, "daily": (0..books[0].1.len()).map(|t| json!([books[0].1[t].date.to_string(), books[0].1[t].net, books[1].1[t].net, books[2].1[t].net, books[2].1[t].worst])).collect::<Vec<Value>>()}));
        Ok(())
    })?;
    let say = |x: bool| if x { "PASS" } else { "FAIL" };
    writeln!(o, "\nGATES OF ADDENDUM AS: 1 the premium after the contract's costs, t ≥ 3 over a hundred years {} | 2 an evaluation worth its fee, and in 8 decades of 10 {} | 3 with the funding book (four runs): more evidence than without {}, t ≥ 3 in 2023–26 {}, no loss in 2021-07–2022 {}", say(alone[0]), say(alone[1]), say(g[0]), say(g[1]), say(g[2]))?;
    js.insert("gates".into(), json!([alone[0], alone[1], g[0], g[1], g[2]]));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

/// `q22 shares-above` (Addendum AT): the same shares, held only above their ten-month average.
pub fn above(dir: &Path, shares: &Path, caps: &str, out: &Path) -> Result<()> {
    let (mut o, mut js) = (String::new(), serde_json::Map::new());
    let rows = load(&shares.join("us_market.csv"), &shares.join("sp500_range.csv"))?;
    let (above, stops) = hold(&rows, Size::Above, &RISK, PREMIUM, false);
    let (from, to) = (above[0].date, above[above.len() - 1].date);
    let always = cut(&hold(&rows, Size::Risk, &RISK, PREMIUM, false).0, &("", from, to));
    let days_in = |v: &[Day]| 100.0 * v.iter().filter(|x| x.gross > 0.0).count() as f64 / v.len() as f64;
    writeln!(o, "Addendum AT — US shares held only above their average of 210 trading days, against always; {from} → {to}; {stops} stops")?;
    writeln!(o, "\n                            ABOVE THE AVERAGE                                                  ALWAYS HELD")?;
    writeln!(o, "                    in   net/yr Sharpe phases      EV  no average  deepest |  net/yr Sharpe phases      EV  no average  deepest")?;
    let mut table = |name: &str, a: NaiveDate, b: NaiveDate| -> Result<[f64; 3]> {
        let w: Win = ("", a, b);
        let mut r = vec![];
        for v in [cut(&above, &w), cut(&always, &w)] {
            r.push((sums(&v), f(&worth(&v, &FIRM), "ev"), f(&worth(&flat(&v), &FIRM), "ev"), days_in(&v)));
        }
        let one = |x: &([f64; 6], f64, f64, f64)| format!("{:>+6.1}%  {:>+5.2}  {:>+5.2}  {:>+6.0} $  {:>+6.0} $  {:>5.0}%", x.0[0], x.0[2], x.0[4], x.1, x.2, x.0[5]);
        writeln!(o, "   {name:<14} {:>3.0}%  {} | {}", r[0].3, one(&r[0]), one(&r[1]))?;
        js.insert(name.into(), json!(r.iter().map(|x| json!({"sums": x.0, "ev": x.1, "ev_without_average": x.2, "days_in": x.3})).collect::<Vec<_>>()));
        Ok([r[0].0[4], r[0].1, r[1].1])
    };
    let whole = table("hundred years", from, to)?;
    let halves = [table("to 1976", from, d(1976, 12, 31))?, table("from 1977", d(1977, 1, 1), to)?];
    for k in 0..10 {
        let y = 1927 + 10 * k;
        table(&format!("{y}–{}", y + 9), d(y, 1, 1).max(from), d(y + 9, 12, 31))?;
    }
    writeln!(o, "\n   bad years for shares, result of the account, %: {}", [1929, 1930, 1931, 1937, 1973, 1974, 2000, 2001, 2002, 2008, 2020, 2022].map(|y| {
        let s = |v: &[Day]| 100.0 * v.iter().filter(|x| x.date.year() == y).map(|x| x.net).sum::<f64>();
        format!("{y} {:+.1} ({:+.1})", s(&above), s(&always))
    }).join(", "))?;
    js.insert("daily".into(), json!(above.iter().map(|x| json!([x.date.to_string(), x.net, x.worst, x.gross])).collect::<Vec<_>>()));
    let mut g = [whole[0] >= 3.0, [whole, halves[0], halves[1]].iter().all(|x| x[1] > x[2]), true];
    each_run(dir, caps, |r| {
        writeln!(o, "\n═══ BESIDE THE FUNDING BOOK, {} ═══", r.label)?;
        let spy = ETFS.iter().position(|e| e.0 == "SPY").unwrap();
        let (a, b) = (pm::held_above(&r.w, spy), pm::held(&r.w, spy));
        let play = |s: &[&Sleeve]| pm::simulate(&r.w, s, s.len() as f64, &RISK, r.start, r.z).0;
        let books = [("funding", play(&[&r.plain])), ("with shares", play(&[&r.plain, &b])), ("with the filter", play(&[&r.plain, &a]))];
        let wins: [Win; 3] = [("2021-07–2022", r.start, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), r.z), ("all", r.start, r.z)];
        let mut t = vec![];
        for (name, b) in &books {
            let mut row = [0.0; 3];
            for (i, x) in wins.iter().enumerate() {
                let c = cut(b, x);
                let s = sums(&c);
                writeln!(o, "   {:<16} {:<13} net {:>+6.1}% a year  Sharpe {:>+5.2}  t, phases {:>+5.2}  deepest loss {:>4.1}%  EV {:>+6.0} $, without its average {:>+6.0} $", if i == 0 { name } else { "" }, x.0, s[0], s[2], s[4], s[5], ev(&c, LAG), ev(&flat(&c), LAG))?;
                row[i] = if i == 0 { s[0] } else { s[4] };
            }
            t.push(row);
            writeln!(o, "   {:<16} by year, %: {}", "", (2021..=2026).map(|y| format!("{y} {:+.1}", 100.0 * b.iter().filter(|x| x.date.year() == y).map(|x| x.net).sum::<f64>())).collect::<Vec<_>>().join("  "))?;
        }
        g[2] &= t[2][0] > 0.0 && t[2][1] >= 3.0 && t[2][2] > t[0][2];
        js.insert(format!("run{}", r.k + 1), json!({"funding": t[0], "with_shares": t[1], "with_filter": t[2], "daily": books[2].1.iter().map(|x| json!([x.date.to_string(), x.net])).collect::<Vec<_>>()}));
        Ok(())
    })?;
    let say = |x: bool| if x { "PASS" } else { "FAIL" };
    writeln!(o, "\nGATES OF ADDENDUM AT: 1 t ≥ 3 over a hundred years {} | 2 an evaluation worth more than always held, whole and in each half {} | 3 beside the funding book, four runs {}", say(g[0]), say(g[1]), say(g[2]))?;
    js.insert("gates".into(), json!(g));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
