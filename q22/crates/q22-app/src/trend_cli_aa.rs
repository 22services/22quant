//! `q22 crypto-trend`: Addendum AA report.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use q22_research::crypto_trend::{self as ct, Book, Cfg, Day, Firm, HYRO_2STEP_100K};
use serde_json::{json, Value};

const KS: [f64; 7] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0];
const HORIZON: usize = 730;
const PATHS: usize = 4000;

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}
fn cut(v: &[Day], a: NaiveDate, b: NaiveDate) -> Vec<Day> {
    v.iter().filter(|x| x.date >= a && x.date <= b).copied().collect()
}
fn prop_line(s: &Value) -> String {
    let day = |k: &str| s[k].as_u64().map_or("-".into(), |x| x.to_string());
    format!(
        "phase 1 {:>4.0}%  funded {:>4.0}%  paid at least once {:>4.0}%  failed {:>4.0}% | received {:>7.0} $  EV {:>+7.0} $ | median days: funded {:>4}, first payout {:>4}",
        100.0 * f(s, "pass1"), 100.0 * f(s, "funded"), 100.0 * f(s, "any_payout"), 100.0 * f(s, "failed"), f(s, "paid"), f(s, "ev"), day("days_to_funded"), day("days_to_first_payout")
    )
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let last = d(2026, 12, 26);
    let mut coins = ct::load(&dir.join("binance_daily.csv"), last)?;
    let n = ct::load_funding(&dir.join("binance_funding.csv"), &mut coins)?;
    let btc = coins.iter().position(|c| c.base == "BTC").unwrap();
    let firm = HYRO_2STEP_100K;
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AA — {} coins, {n} coin-days of funding; Donchian ensemble, long only; {:?}", coins.len(), firm)?;

    // replication of the paper's Table 3: coins whose Binance history starts at their listing
    writeln!(o, "\nReplication, one coin, 10 bp, no funding, to 2025-03-19 (paper: CAGR / vol / Sharpe / MDD)")?;
    let mut rep = vec![];
    for (c, from, p) in [("BTC", d(2017, 8, 17), "30% 17% 1.56 19% (from 2015)"), ("ETH", d(2017, 8, 17), "27% 16% 1.51 15% (from 2015)"), ("SOL", d(2020, 8, 11), "27% 14% 1.68 12% (from 2020-04)"), ("AVAX", d(2020, 9, 22), "22% 14% 1.49 12%"), ("DOT", d(2020, 8, 18), "7% 12% 0.60 17%"), ("NEAR", d(2020, 10, 14), "14% 13% 1.02 12%"), ("UNI", d(2020, 9, 17), "3% 10% 0.33 17%"), ("AAVE", d(2020, 10, 15), "5% 12% 0.43 11%"), ("PEPE", d(2023, 5, 5), "23% 14% 1.48 8%")] {
        let Some(i) = coins.iter().position(|x| x.base == c) else { continue };
        let v = ct::run(&coins, &Cfg { book: Book::One(i), k: 1.0, cap: 9.0, cost: 0.001, delay: 0, funding: false }, from + chrono::Duration::days(1), d(2025, 3, 19));
        let s = ct::stats(&v);
        writeln!(o, "   {c:<5} ours {:>4.0}% {:>3.0}% {:>5.2} {:>3.0}%   paper {p}", 100.0 * f(&s, "cagr"), 100.0 * f(&s, "vol_year"), f(&s, "sharpe"), 100.0 * f(&s, "mdd_comp"))?;
        rep.push(json!({"coin": c, "ours": s, "paper": p}));
    }
    js.insert("replication".into(), json!(rep));

    let base = |book: Book, k: f64| Cfg { book, k, cap: 1.0, cost: 0.001, delay: 0, funding: true };
    let (a0, z) = (d(2019, 1, 1), last);
    let books = [("P1 BTC", Book::One(btc)), ("P2 top 20", Book::Top(20))];
    let wins = [("2019–2022 (IS)", d(2019, 1, 1), d(2022, 12, 31)), ("2023–2026 (OOS)", d(2023, 1, 1), z), ("  2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("  2025–2026", d(2025, 1, 1), z), ("after the paper", d(2025, 3, 20), z)];

    writeln!(o, "\nThe strategy itself, k = 1, funding and 10 bp paid, % of the initial balance a year")?;
    let mut st = vec![];
    for (name, book) in books {
        let v = ct::run(&coins, &base(book, 1.0), a0, z);
        let mut all: Vec<(String, NaiveDate, NaiveDate)> = wins.iter().map(|w| (w.0.to_string(), w.1, w.2)).collect();
        all.extend((2019..=2026).map(|y| (format!("  {y}"), d(y, 1, 1), d(y, 12, 31).min(z))));
        for (w, a, b) in all {
            let s = ct::stats(&cut(&v, a, b));
            writeln!(o, "   {name:<10} {w:<16} net {:>+6.1}%  vol {:>4.1}%  Sharpe {:>+5.2}  t {:>+5.2}  max drawdown {:>4.1}%  worst day {:>+5.1}% (open {:>+6.1}%) | position {:>3.0}% in {:>4.1} coins, funding {:>4.1}%, costs {:>3.1}%", 100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year"), f(&s, "sharpe"), f(&s, "t"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_day"), 100.0 * f(&s, "worst_open"), 100.0 * f(&s, "gross"), f(&s, "coins"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"))?;
            st.push(json!({"book": name, "window": w.trim(), "stats": s}));
        }
    }
    js.insert("strategy".into(), json!(st));

    // size chosen on 2019–2022 only
    writeln!(o, "\nHyroTrader Two-Step $100K, {HORIZON}-day attempts, bootstrap of the window's days; the choice uses the IS column only")?;
    let mut best: Option<(f64, usize, f64)> = None;
    let mut grid = vec![];
    for (bi, (name, book)) in books.iter().enumerate() {
        for k in KS {
            let v = ct::run(&coins, &base(*book, k), a0, z);
            let ev: Vec<Value> = wins.iter().map(|w| ct::summary(&ct::bootstrap(&cut(&v, w.1, w.2), &firm, HORIZON, PATHS, 22), &firm)).collect();
            writeln!(o, "   {name:<10} k {k:<4} | IS: funded {:>3.0}% EV {:>+7.0} $ | OOS: funded {:>3.0}% EV {:>+7.0} $ | 2023–24 EV {:>+7.0} | 2025–26 EV {:>+7.0} | after the paper EV {:>+7.0}", 100.0 * f(&ev[0], "funded"), f(&ev[0], "ev"), 100.0 * f(&ev[1], "funded"), f(&ev[1], "ev"), f(&ev[2], "ev"), f(&ev[3], "ev"), f(&ev[4], "ev"))?;
            if best.is_none_or(|b| f(&ev[0], "ev") > b.0) {
                best = Some((f(&ev[0], "ev"), bi, k));
            }
            grid.push(json!({"book": name, "k": k, "windows": wins.iter().zip(&ev).map(|(w, e)| json!({"window": w.0.trim(), "bootstrap": e})).collect::<Vec<_>>()}));
        }
    }
    js.insert("grid".into(), json!(grid));

    let (_, bi, k) = best.unwrap();
    let (name, book) = books[bi];
    writeln!(o, "\nChosen on 2019–2022: {name}, k = {k}")?;
    let show = |o: &mut String, label: &str, v: &[Day], firm: &Firm, rolling: bool| -> Result<Value> {
        let s = if rolling { ct::summary(&ct::rolling(v, firm, HORIZON, 5), firm) } else { ct::summary(&ct::bootstrap(v, firm, HORIZON, PATHS, 23), firm) };
        writeln!(o, "   {label:<44} {}", prop_line(&s))?;
        Ok(json!({"case": label, "summary": s}))
    };
    let main = ct::run(&coins, &base(book, k), a0, z);
    let mut res = vec![];
    for w in &wins {
        let v = cut(&main, w.1, w.2);
        if v.len() >= HORIZON + 5 {
            res.push(show(&mut o, &format!("(a) real history, {}", w.0.trim()), &v, &firm, true)?);
        }
        res.push(show(&mut o, &format!("(b) bootstrap, {}", w.0.trim()), &v, &firm, false)?);
        let u = ct::ev_uncertainty(&v, &firm, HORIZON, 300, 400, 24);
        let (q, pos) = (|p: f64| u[((u.len() - 1) as f64 * p) as usize], u.iter().filter(|x| **x > 0.0).count() as f64 / u.len() as f64);
        writeln!(o, "   {:<44} EV 90% range {:+.0} … {:+.0} $, median {:+.0} $; EV > 0 in {:.0}% of resampled histories", format!("(c) uncertainty, {}", w.0.trim()), q(0.05), q(0.95), q(0.5), 100.0 * pos)?;
        res.push(json!({"case": format!("(c) {}", w.0.trim()), "p05": q(0.05), "p50": q(0.5), "p95": q(0.95), "positive": pos}));
    }
    js.insert("chosen".into(), json!({"book": name, "k": k, "results": res}));

    writeln!(o, "\nRobustness of the chosen version, bootstrap")?;
    let mut rob = vec![];
    for (label, cfg, firm) in [
        ("as registered", base(book, k), firm),
        ("maximum loss trails instead of static", base(book, k), Firm { trailing: true, ..firm }),
        ("costs doubled (20 bp a trade)", Cfg { cost: 0.002, ..base(book, k) }, Firm { cost: 0.002, ..firm }),
        ("one more day of delay", Cfg { delay: 1, ..base(book, k) }, firm),
        ("without funding", Cfg { funding: false, ..base(book, k) }, firm),
    ] {
        let v = ct::run(&coins, &cfg, a0, z);
        for w in [wins[0], wins[1], wins[4]] {
            rob.push(show(&mut o, &format!("{label}, {}", w.0.trim()), &cut(&v, w.1, w.2), &firm, false)?);
        }
    }
    js.insert("robustness".into(), json!(rob));
    print!("{o}");
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
