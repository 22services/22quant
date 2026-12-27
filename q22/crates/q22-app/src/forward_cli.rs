//! Addendum AN. The funding book of Addendum AJ (first run), frozen, on days that no test has seen.
//! `q22 fetch-forward`: every file it needs, to the end of the last month or to yesterday. `q22 forward`: the verdict.
//! `q22 positions`: what the book holds after the last close.

use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDate;
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::forward::{bar, judge, looks, t_stat, Verdict, DEAD};
use q22_research::premia::{self as pm, CapRule, Score, Sleeve, Twin, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{load_perps, Style, FIRM, RISK};
use crate::perp_fetch::{self, published};
use crate::premia_cli::{d, f};

/// The book's last day in the tests.
const SEEN: (i32, u32, u32) = (2026, 11, 30);
/// Share of the funding received that is credited where Binance's rate stands in for Bybit's.
const CREDIT: f64 = 0.80;

pub async fn fetch(out: &Path, now: bool) -> Result<()> {
    std::fs::create_dir_all(out)?;
    let yesterday = chrono::Utc::now().date_naive().pred_opt().unwrap();
    crate::crypto_fetch::fetch_daily(out, yesterday).await?;
    let book = async {
        perp_fetch::run(out, now).await?;
        perp_fetch::market_caps(out).await?;
        perp_fetch::fill_caps(out).await?;
        perp_fetch::wide(out).await?;
        let file = out.join(perp_fetch::NOW);
        if now {
            perp_fetch::funding_now(out).await?;
        } else if file.exists() {
            std::fs::remove_file(file)?;
        }
        crate::bybit_fetch::run(out).await
    };
    tokio::try_join!(book, crate::zone_cli::fetch(out))?;
    Ok(())
}

/// The frozen book: its world, its weights after every close, and what Bybit's own figures cover.
pub fn book(dir: &Path, caps: &str) -> Result<(World, Sleeve, Vec<Twin>)> {
    let mut perps = load_perps(dir, caps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let zone = pm::load_zone(&dir.join("bybit_zone.csv"), &dir.join("bybit_daily.csv"), &perps)?;
    let n = perps[0].c.len();
    let coins = ct::load(&dir.join("binance_daily.csv"), ct::date(n - 1))?;
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    for (i, x) in perps.iter_mut().enumerate() {
        x.venue = Some((0..n).map(|t| masks[0][i][t] && !zone[i][t]).collect());
    }
    pm::allow(&mut perps, CapRule::Known);
    let w = Style { by_risk: true, until_median: false }.world(World::new(perps, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]));
    let s = pm::cross_section(&w, &pm::daily_members(&pm::allowed_universe(&w.perps).0, n), Score::Carry, None);
    Ok((w, s, twins))
}

/// From `from` on, where Binance's rate stands in for Bybit's, only `CREDIT` of what the book receives is credited. Returns the share of
/// the book's size concerned.
fn credit(w: &mut World, s: &Sleeve, twins: &[Twin], from: usize) -> f64 {
    let (mut part, mut all) = (0.0, 0.0);
    for t in from..s.w.len() {
        for &(i, x) in &s.w[t - 1] {
            all += x.abs();
            if !twins[i].rate[t].is_finite() {
                part += x.abs();
                if x * w.perps[i].fund[t] < 0.0 {
                    w.perps[i].fund[t] *= CREDIT;
                }
            }
        }
    }
    if all > 0.0 { part / all } else { 0.0 }
}

fn corr(a: &[f64], b: &[f64]) -> f64 {
    let m = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let (ma, mb) = (m(a), m(b));
    let s = |x: &[f64], mx: f64, y: &[f64], my: f64| x.iter().zip(y).map(|(p, q)| (p - mx) * (q - my)).sum::<f64>();
    s(a, ma, b, mb) / (s(a, ma, a, ma) * s(b, mb, b, mb)).sqrt()
}

pub fn run(dir: &Path, caps: &str, from: NaiveDate, to: Option<NaiveDate>, frozen: &Path, out: &Path) -> Result<()> {
    let (mut w, s, twins) = book(dir, caps)?;
    let last = published(dir)?.min(ct::date(w.perps[0].c.len() - 1));
    let to = to.unwrap_or(last).min(last);
    let start = ct::date(s.k.iter().position(|k| *k > 0.0).context("the book never starts")? + 1).max(d(2020, 7, 1));
    let part = credit(&mut w, &s, &twins, ct::idx(from));
    let (all, _) = pm::simulate(&w, &[&s], 1.0, &RISK, start, to.max(start));
    let mut o = String::new();
    let example = from <= d(SEEN.0, SEEN.1, SEEN.2);
    writeln!(o, "Addendum AN — the funding book of Addendum AJ, frozen, judged on the days from {from} on; data to {to}")?;
    if example {
        writeln!(o, "EXAMPLE, NOT EVIDENCE: the book was chosen on the days up to {}-{}-{}", SEEN.0, SEEN.1, SEEN.2)?;
    }

    // 1. is it still the same book?
    let old: Value = serde_json::from_str(&std::fs::read_to_string(frozen).with_context(|| frozen.display().to_string())?)?;
    let old: Vec<(NaiveDate, f64)> = old["run1"]["daily"].as_array().context("no daily results")?.iter().filter_map(|x| Some((x[0].as_str()?.parse().ok()?, x[1].as_f64()?))).collect();
    let pairs: Vec<(f64, f64)> = old.iter().filter(|x| x.0 < from).filter_map(|x| Some((x.1, all.iter().find(|y| y.date == x.0)?.net))).collect();
    let same = if pairs.len() > 60 {
        let far = pairs.iter().map(|x| (x.0 - x.1).abs()).fold(0.0, f64::max);
        let (a, b): (Vec<f64>, Vec<f64>) = pairs.iter().copied().unzip();
        let c = corr(&a, &b);
        writeln!(o, "\n1. THE SAME BOOK? {} days before {from}, against the results recorded in {}: correlation {c:.4}, t {:+.2} against {:+.2}, largest difference in a day {:.2}%", pairs.len(), frozen.display(), t_stat(&b), t_stat(&a), 100.0 * far)?;
        if c < 0.98 {
            writeln!(o, "   WARNING: the public data behind these days have changed; find out why before believing what follows")?;
        }
        Some(c)
    } else {
        None
    };

    // 2. the new days
    let new: Vec<Day> = all.iter().filter(|x| x.date >= from).copied().collect();
    let net: Vec<f64> = new.iter().map(|x| x.net).collect();
    let l = judge(from, &net);
    writeln!(o, "\n2. THE NEW DAYS: {}", new.len())?;
    if new.len() >= 2 {
        let x = ct::stats(&new);
        let sum = |g: &dyn Fn(&Day) -> f64| 100.0 * new.iter().map(g).sum::<f64>();
        writeln!(o, "   result {:+.2}% of the balance = price {:+.2} funding {:+.2} costs −{:.2} | on $100,000: {:+.0} $", sum(&|x| x.net), sum(&|x| x.net + x.fund + x.cost), -sum(&|x| x.fund), sum(&|x| x.cost), 1000.0 * sum(&|x| x.net))?;
        writeln!(o, "   Sharpe {:+.2}, t {:+.2}, worst day {:+.2}%, deepest loss from a high {:.2}%, {:.0} positions, {:.2}× the balance on average", f(&x, "sharpe"), f(&x, "t"), 100.0 * f(&x, "worst_day"), 100.0 * f(&x, "mdd"), f(&x, "coins"), f(&x, "gross"))?;
        writeln!(o, "   Bybit's own funding is missing on {:.0}% of the book's size: Binance's stands in, {:.0}% of what is received counts", 100.0 * part, 100.0 * CREDIT)?;
    }

    // 3. the rule
    writeln!(o, "\n3. THE RULE (month ends from day 90; proven: t ≥ 2.75 × (1095 / n)^¼; dead: t ≤ −2.0; the first event decides)")?;
    for x in &l {
        writeln!(o, "   {} day {:>4}: t {:+.2}, needed {:.2} → {:?}", x.date, x.n, x.t, bar(x.n), x.verdict)?;
    }
    let verdict = l.last().map_or(Verdict::Open, |x| x.verdict);
    if verdict == Verdict::Open {
        if let Some((day, n)) = looks(from).into_iter().find(|x| x.1 > net.len()) {
            writeln!(o, "   next look: {day}, day {n}: proven if t ≥ {:.2}, dead if t ≤ {:.2}", bar(n), DEAD)?;
        }
    }
    writeln!(o, "\nVERDICT{}: {}", if example { " (example)" } else { "" }, match verdict {
        Verdict::Proven => "PROVEN",
        Verdict::Dead => "DEAD",
        Verdict::Dropped => "NOT PROVEN after three years: the book is dropped",
        Verdict::Open => "OPEN",
    })?;
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    let rows: Vec<Value> = l.iter().map(|x| json!([x.date.to_string(), x.n, x.t, bar(x.n), format!("{:?}", x.verdict)])).collect();
    std::fs::write(out, serde_json::to_string(&json!({"from": from.to_string(), "to": to.to_string(), "example": example, "same_book": same, "stand_in": part, "looks": rows, "verdict": format!("{verdict:?}"), "daily": new.iter().map(|x| json!([x.date.to_string(), x.net, x.fund, x.cost])).collect::<Vec<_>>()}))?)?;
    println!("written {}", out.display());
    Ok(())
}

/// The book after the close of `day` (the last one by default), for an account of `balance` dollars that holds nothing yet.
pub fn positions(dir: &Path, caps: &str, balance: f64, day: Option<NaiveDate>, out: &Path) -> Result<()> {
    let (w, s, _) = book(dir, caps)?;
    let end = ct::date(w.perps[0].c.len() - 1);
    let day = day.unwrap_or(end).min(end);
    let t = ct::idx(day);
    // what Bybit calls each contract that day, and its unit
    let mut theirs = std::collections::HashMap::new();
    for l in std::fs::read_to_string(dir.join("bybit_daily.csv"))?.lines().skip(1) {
        let r: Vec<&str> = l.split(',').collect();
        if r[1] == day.to_string() {
            theirs.insert(r[0].to_string(), r[2].to_string());
        }
    }
    let mut v: Vec<(usize, f64)> = vec![];
    pm::simulate_with(&w, &[&s], 1.0, &RISK, ct::date(t + 1), day, &mut |_, i, _, x| v.push((i, x)));
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (long, short) = (v.iter().map(|x| x.1.max(0.0)).sum::<f64>(), v.iter().map(|x| x.1.min(0.0)).sum::<f64>());
    let mut csv = String::from("contract,side,dollars,quantity,price,funding_7_days_percent_a_day\n");
    println!("The funding book after the close of {day} (00:00 UTC), for {balance:.0} $");
    println!("   {:<20} {:<5} {:>9} {:>14} {:>12} {:>10}", "on Bybit", "side", "dollars", "quantity", "price", "funding/day");
    for &(i, x) in &v {
        let p = &w.perps[i];
        let name = theirs.get(&p.sym).cloned().unwrap_or_else(|| p.sym.clone());
        let m = crate::bybit_fetch::names(&p.sym).into_iter().find(|y| y.0 == name).map_or(1.0, |y| y.1);
        let (usd, px) = (x * balance, p.c[t] * m);
        let rate = {
            let y = p.signal.as_ref().unwrap_or(&p.fund);
            let y: Vec<f64> = y[t - 6..=t].iter().copied().filter(|x| x.is_finite()).collect();
            100.0 * y.iter().sum::<f64>() / y.len() as f64
        };
        let side = if x > 0.0 { "buy" } else { "sell" };
        println!("   {name:<20} {side:<5} {:>9.0} {:>14.4} {px:>12.6} {rate:>+9.3}%", usd.abs(), usd.abs() / px);
        writeln!(csv, "{name},{side},{:.2},{:.8},{px},{rate:.5}", usd.abs(), usd.abs() / px)?;
    }
    println!("   {} contracts: {:.0} $ bought, {:.0} $ sold, {:.2}× the balance (at most {:.1}×)", v.len(), long * balance, -short * balance, long - short, RISK.cap);
    println!("   Every day after 00:00 UTC: compute again, and trade a contract only when it is more than 20% away from its new target, changes side, enters or leaves.\n   Close everything until the next 00:00 UTC when the account falls {:.0}% of the balance below its high of the day (the firm ends a Two-Step evaluation at {:.0}% below the equity of 00:00 UTC, a One-Step at 4%).", 100.0 * RISK.stop, 100.0 * FIRM.daily);
    println!("   NOT PROVEN: see `q22 forward` and Addendum AN.");
    std::fs::write(out, csv)?;
    println!("written {}", out.display());
    Ok(())
}
