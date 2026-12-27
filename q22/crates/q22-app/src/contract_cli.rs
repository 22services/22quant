//! `q22 crypto-contract`: Addendum AB report.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use q22_research::contract_book::{self as cb, Dir, Market, Minutes, Plan, PLAN};
use q22_research::crypto_trend::{self as ct, Attempt, Day, Firm, Rng, HYRO_2STEP_100K};
use q22_research::crypto_arb;
use serde_json::{json, Value};

const H: usize = 730;
const PATHS: usize = 4000;
const SIGMAS: [f64; 5] = [0.005, 0.0075, 0.010, 0.0125, 0.015];

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}
fn cut(v: &[Day], w: &(&str, NaiveDate, NaiveDate)) -> Vec<Day> {
    v.iter().filter(|x| x.date >= w.1 && x.date <= w.2).copied().collect()
}
fn boot(v: &[Day], firm: &Firm, seed: u64) -> Value {
    ct::summary(&ct::bootstrap(v, firm, H, PATHS, seed), firm)
}
fn line(s: &Value) -> String {
    let day = |k: &str| s[k].as_u64().map_or("-".into(), |x| x.to_string());
    format!(
        "phase 1 {:>3.0}%  funded {:>3.0}%  paid {:>3.0}%  ({:.1} payouts)  received {:>6.0} $  EV {:>+6.0} $ | median days: funded {:>3}, first payout {:>3}",
        100.0 * f(s, "pass1"), 100.0 * f(s, "funded"), 100.0 * f(s, "any_payout"), f(s, "payouts"), f(s, "paid"), f(s, "ev"), day("days_to_funded"), day("days_to_first_payout")
    )
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let (a0, z) = (d(2019, 1, 1), d(2026, 12, 26));
    let mut coins = ct::load(&dir.join("binance_daily.csv"), z)?;
    ct::load_funding(&dir.join("binance_funding.csv"), &mut coins)?;
    let get = |b: &str| coins.iter().find(|c| c.base == b).unwrap();
    let use_coins = vec![get("BTC"), get("ETH")];
    let minutes: Vec<Minutes> = std::thread::scope(|s| {
        let h: Vec<_> = ["binance_btcusdt.csv", "binance_ethusdt.csv"].iter().map(|x| s.spawn(move || crypto_arb::load(&dir.join(x)).map(|m| Minutes::new(&m, a0, z)))).collect();
        h.into_iter().map(|h| h.join().unwrap()).collect::<Result<Vec<_>>>()
    })?;
    let vol = use_coins.iter().map(|c| cb::riskmetrics(&c.c, &c.age)).collect();
    let m = Market { coins: use_coins, minutes, vol };
    let m = &m;
    let firm = HYRO_2STEP_100K;
    let sets: [(&str, Vec<usize>); 2] = [("BTC", vec![0]), ("BTC+ETH", vec![0, 1])];
    let dirs = [("T1 long-only trend", Dir::Trend), ("T2 long/short trend", Dir::LongShort), ("T3 always long", Dir::Long)];
    let wins = [
        ("2019–2022", d(2019, 1, 1), d(2022, 12, 31)), ("2019–2020", d(2019, 1, 1), d(2020, 12, 31)), ("2021–2022", d(2021, 1, 1), d(2022, 12, 31)),
        ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z), ("after the paper", d(2025, 3, 20), z),
    ];
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    let directions: Vec<_> = dirs.iter().map(|x| cb::directions(m, x.1)).collect();
    let p_switch = cb::switching(&directions[1], ct::idx(a0), ct::idx(z));
    writeln!(o, "Addendum AB — HyroTrader Two-Step $100K, {} $; {H}-day attempts; stop {}% below the day's high; T2 changes direction every {:.1} days", firm.fee, 100.0 * PLAN.stop, 1.0 / p_switch)?;

    // 1. the contract: random directions
    writeln!(o, "\nPLACEBO: 200 random directions, average EV per evaluation ($), real prices, costs and funding")?;
    writeln!(o, "   {:<9} {:>7} | {}", "coins", "σ*/day", wins.iter().map(|w| format!("{:>16}", w.0)).collect::<String>())?;
    let mut plac = vec![];
    for (sn, set) in &sets {
        for sigma in SIGMAS {
            // 200 books × 7 windows × 100 paths
            let ev: Vec<Vec<f64>> = std::thread::scope(|s| {
                let h: Vec<_> = (0..4u64)
                    .map(|w| {
                        let wins = &wins;
                        s.spawn(move || {
                            let mut rng = Rng(0xA5A5_0000 + 7919 * (w + 1));
                            (0..50)
                                .map(|_| {
                                    let dir = cb::placebo(2, m.coins[0].c.len(), p_switch, &mut rng);
                                    let v = cb::run(m, set, &dir, &Plan { sigma, ..PLAN }, a0, z).0;
                                    wins.iter()
                                        .map(|w| {
                                            let days = cut(&v, w);
                                            (0..100).map(|_| ct::attempt(ct::resample(days.len(), H, 20, &mut rng).iter().map(|&i| &days[i]), &firm).paid).sum::<f64>() / 100.0 - firm.fee
                                        })
                                        .collect::<Vec<f64>>()
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                h.into_iter().flat_map(|h| h.join().unwrap()).collect()
            });
            let mean = |k: usize| ev.iter().map(|e| e[k]).sum::<f64>() / ev.len() as f64;
            let pos = |k: usize| ev.iter().filter(|e| e[k] > 0.0).count() as f64 / ev.len() as f64;
            writeln!(o, "   {sn:<9} {:>6.2}% | {}", 100.0 * sigma, (0..wins.len()).map(|k| format!("{:>+9.0} ({:>3.0}%)", mean(k), 100.0 * pos(k))).collect::<String>())?;
            plac.push(json!({"coins": sn, "sigma": sigma, "windows": wins.iter().enumerate().map(|(k, w)| json!({"window": w.0, "ev": mean(k), "books_positive": pos(k), "all": ev.iter().map(|e| e[k]).collect::<Vec<_>>()})).collect::<Vec<_>>()}));
        }
    }
    writeln!(o, "   (in brackets: share of the 200 random books with EV > 0)")?;

    // 2. the 30 books
    writeln!(o, "\nBOOKS: EV per evaluation ($), bootstrap. The choice uses 2019–2020 and 2021–2022 only (highest worse half)")?;
    writeln!(o, "   {:<20} {:<8} {:>6} | {}", "direction", "coins", "σ*/day", wins.iter().map(|w| format!("{:>16}", w.0)).collect::<String>())?;
    let mut grid = vec![];
    let mut best: Option<(f64, usize, usize, f64)> = None;
    for (di, (dn, _)) in dirs.iter().enumerate() {
        for (si, (sn, set)) in sets.iter().enumerate() {
            for sigma in SIGMAS {
                let v = cb::run(m, set, &directions[di], &Plan { sigma, ..PLAN }, a0, z).0;
                let ev: Vec<f64> = wins.iter().map(|w| f(&boot(&cut(&v, w), &firm, 31), "ev")).collect();
                writeln!(o, "   {dn:<20} {sn:<8} {:>5.2}% | {}", 100.0 * sigma, ev.iter().map(|e| format!("{e:>+16.0}")).collect::<String>())?;
                let worse = ev[1].min(ev[2]);
                if best.is_none_or(|b| worse > b.0) {
                    best = Some((worse, di, si, sigma));
                }
                grid.push(json!({"direction": dn, "coins": sn, "sigma": sigma, "ev": wins.iter().zip(&ev).map(|(w, e)| json!({"window": w.0, "ev": e})).collect::<Vec<_>>()}));
            }
        }
    }
    let (worse, di, si, sigma) = best.unwrap();
    let (dn, sn, set) = (dirs[di].0, sets[si].0, &sets[si].1);
    writeln!(o, "\nCHOSEN on 2019–2022: {dn}, {sn}, σ* = {:.2}% a day (worse half {worse:+.0} $)", 100.0 * sigma)?;
    let plan = Plan { sigma, ..PLAN };
    let (main, stops) = cb::run(m, set, &directions[di], &plan, a0, z);
    writeln!(o, "\nThe book itself, % of the initial balance a year (stopped on {stops} days of {})", main.len())?;
    let mut st = vec![];
    let years: Vec<(String, NaiveDate, NaiveDate)> = (2019..=2026).map(|y| (format!("{y}"), d(y, 1, 1), d(y, 12, 31))).collect();
    for w in wins.iter().copied().chain(years.iter().map(|y| (y.0.as_str(), y.1, y.2))) {
        let v = cut(&main, &w);
        let s = ct::stats(&v);
        writeln!(o, "   {:<16} net {:>+6.1}%  daily volatility {:.2}%  Sharpe {:>+5.2}  t {:>+5.2}  max drawdown {:>4.1}%  worst open {:>+5.1}% | position {:>3.0}%, funding {:>+5.1}%, costs {:>4.1}%", w.0, 100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year") / 365f64.sqrt(), f(&s, "sharpe"), f(&s, "t"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"), 100.0 * f(&s, "gross"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"))?;
        st.push(json!({"window": w.0, "stats": s}));
    }

    writeln!(o, "\nThe account")?;
    let mut res = vec![];
    let mut put = |o: &mut String, label: String, s: Value| -> Result<()> {
        writeln!(o, "   {label:<58} {}", line(&s))?;
        res.push(json!({"case": label, "summary": s}));
        Ok(())
    };
    for w in [&wins[0], &wins[3]] {
        put(&mut o, format!("(a) real history, a start every 5 days, {}", w.0), ct::summary(&ct::rolling(&cut(&main, w), &firm, H, 5), &firm))?;
    }
    for w in &wins {
        put(&mut o, format!("(b) bootstrap, {}", w.0), boot(&cut(&main, w), &firm, 32))?;
    }
    for w in [&wins[0], &wins[3], &wins[6]] {
        let u = ct::ev_uncertainty(&cut(&main, w), &firm, H, 300, 400, 33);
        let q = |p: f64| u[((u.len() - 1) as f64 * p) as usize];
        writeln!(o, "   {:<58} EV 90% range {:+.0} … {:+.0} $; EV > 0 in {:.0}% of resampled histories", format!("(c) uncertainty, {}", w.0), q(0.05), q(0.95), 100.0 * u.iter().filter(|x| **x > 0.0).count() as f64 / u.len() as f64)?;
    }
    writeln!(o, "\nPrudence and sensitivities, bootstrap on 2023–2026")?;
    let oos = |plan: &Plan, firm: &Firm| boot(&cut(&cb::run(m, set, &directions[di], plan, a0, z).0, &wins[3]), firm, 34);
    let double = Plan { cost: 2.0 * plan.cost, stop_cost: 2.0 * plan.stop_cost, ..plan };
    put(&mut o, "costs doubled".into(), oos(&double, &Firm { cost: 0.002, ..firm }))?;
    put(&mut o, "the 10% floor trails the best balance".into(), oos(&plan, &Firm { trailing: true, ..firm }))?;
    put(&mut o, "daily limit measured from the day's high".into(), oos(&plan, &Firm { daily_from_high: true, ..firm }))?;
    put(&mut o, "all three together".into(), oos(&double, &Firm { cost: 0.002, trailing: true, daily_from_high: true, ..firm }))?;
    put(&mut o, "only one payout is ever received".into(), oos(&plan, &Firm { one_payout: true, ..firm }))?;
    put(&mut o, "without the daily stop".into(), oos(&Plan { stop: 9.0, ..plan }, &firm))?;
    let one = Firm { fee: 749.0, stages: 1, target: [0.10, 0.0], max_loss: 0.08, daily: 0.04, min_days: 3, ..firm };
    put(&mut o, "One-Step $100K, 749 $ (10%, 8% floor, 4% daily)".into(), oos(&plan, &one))?;
    put(&mut o, "Core $100K, 349 $ not refunded (10%, 5% floor, 3% daily)".into(), oos(&Plan { stop: 0.02, ..plan }, &Firm { fee: 349.0, refund: false, stages: 1, target: [0.10, 0.0], max_loss: 0.05, daily: 0.03, ..firm }))?;
    let v: Vec<Attempt> = ct::bootstrap(&cut(&main, &wins[3]), &firm, H, PATHS, 34);
    let paid = v.iter().map(|a| a.paid).sum::<f64>() / v.len() as f64;
    writeln!(o, "\nEV stays positive until {:.0}% of the money due is refused.", 100.0 * (1.0 - firm.fee / paid).max(0.0))?;
    for (size, fee) in [(5_000.0, 59.0), (10_000.0, 119.0), (25_000.0, 249.0), (50_000.0, 379.0), (100_000.0, 579.0), (200_000.0, 969.0)] {
        let s = ct::summary(&ct::bootstrap(&cut(&main, &wins[3]), &Firm { size, fee, ..firm }, H, PATHS, 34), &Firm { size, fee, ..firm });
        writeln!(o, "   account {:>7} $, fee {:>4} $: received {:>6.0} $, EV {:>+6.0} $ ({:>+4.1}× the fee)", size, fee, f(&s, "paid"), f(&s, "ev"), f(&s, "ev") / fee)?;
    }
    js.insert("placebo".into(), json!(plac));
    js.insert("grid".into(), json!(grid));
    js.insert("chosen".into(), json!({"direction": dn, "coins": sn, "sigma": sigma, "stops": stops, "stats": st, "account": res}));
    js.insert("daily".into(), json!(main.iter().map(|x| json!([x.date, (x.net * 1e8).round() / 1e8, (x.worst * 1e8).round() / 1e8])).collect::<Vec<_>>()));
    print!("{o}");
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
