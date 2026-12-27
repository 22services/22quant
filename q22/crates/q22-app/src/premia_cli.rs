//! `q22 crypto-premia`: Addendum AC report.

use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDate;
use q22_research::contract_book::{Plan, PLAN};
use q22_research::crypto_trend::{self as ct, Attempt, Day, Firm, Rng, HYRO_2STEP_100K};
use q22_research::premia::{self as pm, Score, Sleeve, World};
use serde_json::{json, Value};

pub const H: usize = 730;
const PATHS: usize = 4000;
const BOOKS: usize = 1000;

pub fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}
pub fn d(y: i32, m: u32, dd: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, dd).unwrap()
}
pub type Win = (&'static str, NaiveDate, NaiveDate);
pub fn cut(v: &[Day], w: &Win) -> Vec<Day> {
    v.iter().filter(|x| x.date >= w.1 && x.date <= w.2).copied().collect()
}
pub fn boot(v: &[Day], firm: &Firm, seed: u64) -> Value {
    ct::summary(&ct::bootstrap(v, firm, H, PATHS, seed), firm)
}
pub fn sharpe(v: &[Day]) -> f64 {
    f(&ct::stats(v), "sharpe")
}
pub fn line(s: &Value) -> String {
    let day = |k: &str| s[k].as_u64().map_or("-".into(), |x| x.to_string());
    format!(
        "funded {:>3.0}%  paid {:>3.0}%  ({:.1} payouts)  received {:>6.0} $  EV {:>+6.0} $ | median days: funded {:>3}, first payout {:>3}",
        100.0 * f(s, "funded"), 100.0 * f(s, "any_payout"), f(s, "payouts"), f(s, "paid"), f(s, "ev"), day("days_to_funded"), day("days_to_first_payout")
    )
}
pub fn corr(a: &[Day], b: &[Day]) -> f64 {
    let n = a.len() as f64;
    let m = |v: &[Day]| v.iter().map(|x| x.net).sum::<f64>() / n;
    let (ma, mb) = (m(a), m(b));
    let s = |x: &[Day], mx: f64, y: &[Day], my: f64| x.iter().zip(y).map(|(p, q)| (p.net - mx) * (q.net - my)).sum::<f64>();
    s(a, ma, b, mb) / (s(a, ma, a, ma) * s(b, mb, b, mb)).sqrt()
}

/// 13-week T-bill, a year, on the grid of days.
pub fn tbill(dir: &Path, n: usize) -> Result<Vec<f64>> {
    let mut tbill = vec![f64::NAN; n];
    for l in std::fs::read_to_string(dir.join("tbill_13w.csv")).context("tbill_13w.csv (run `q22 fetch-carry`)")?.lines().skip(1) {
        let (a, b) = l.split_once(',').context("bad T-bill row")?;
        if let Some(x) = tbill.get_mut(ct::idx(a.parse()?)) {
            *x = b.parse::<f64>()? / 100.0;
        }
    }
    let mut y = 0.0;
    tbill.iter_mut().for_each(|x| if x.is_finite() { y = *x } else { *x = y });
    Ok(tbill)
}

pub fn load(dir: &Path, last: NaiveDate) -> Result<(World, std::collections::BTreeMap<String, std::collections::BTreeMap<usize, f64>>)> {
    let mut perps = pm::load(&dir.join("perp_daily.csv"), &dir.join("binance_daily.csv"))?;
    let funding = pm::load_funding(&dir.join("perp_funding.csv"), &mut perps)?;
    pm::load_hours(&dir.join("perp_1h.csv"), &mut perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), last)?;
    let get = |b: &str| coins.iter().find(|c| c.base == b).unwrap();
    let n = perps[0].c.len();
    let etfs = pm::load_etfs(&dir.join("etf_daily.csv"), n)?;
    let tbill = tbill(dir, n)?;
    Ok((World::new(perps, &[get("BTC"), get("ETH")], etfs, tbill), funding))
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let (a0, z) = (d(2020, 7, 1), d(2026, 11, 30));
    let (world, funding) = load(dir, d(2026, 12, 26))?;
    let w = &world;
    let firm = HYRO_2STEP_100K;
    let plan = Plan { sigma: 0.0075, cap: 1.9, ..PLAN };
    let wins: [Win; 5] = [("2020-07–2022", a0, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z), ("after 2025-03-20", d(2025, 3, 20), z)];
    let years: [Win; 7] = [("2020", a0, d(2020, 12, 31)), ("2021", d(2021, 1, 1), d(2021, 12, 31)), ("2022", d(2022, 1, 1), d(2022, 12, 31)), ("2023", d(2023, 1, 1), d(2023, 12, 31)), ("2024", d(2024, 1, 1), d(2024, 12, 31)), ("2025", d(2025, 1, 1), d(2025, 12, 31)), ("2026", d(2026, 1, 1), z)];
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AC — four premia in one account, σ* {:.2}% a day, costs {:.0} bp, HyroTrader Two-Step $100K, {} $", 100.0 * plan.sigma, 1e4 * plan.cost, firm.fee)?;

    let names = ["S1 crypto trend", "S2 crypto momentum", "S3 crypto carry", "S4 metals/oil/indices"];
    let real: [Sleeve; 4] = [pm::crypto_trend(w, None), pm::cross_section(w, &w.members, Score::Momentum, None), pm::cross_section(w, &w.members, Score::Carry, None), pm::other_trend(w, None)];
    let all: Vec<&Sleeve> = real.iter().collect();

    writeln!(o, "\nUNIVERSE of S2 and S3 (perpetuals, average number per year; smallest 30-day median volume)")?;
    for y in &years {
        let t: Vec<usize> = (ct::idx(y.1)..=ct::idx(y.2)).collect();
        let n = t.iter().map(|&t| w.members[t].len()).sum::<usize>() as f64 / t.len() as f64;
        let low = t.iter().filter(|&&t| ct::month_end(t)).filter_map(|&t| w.members[t].iter().map(|&i| w.perps[i].qv30[t]).min_by(|a, b| a.total_cmp(b))).fold(f64::MAX, f64::min);
        writeln!(o, "   {}: {n:>4.1} contracts, smallest {:>5.0} M$ a day", y.0, low / 1e6)?;
    }
    writeln!(o, "\nFUNDING really paid by longs on the firm's other markets, % a year (model: T-bill + 1%)")?;
    for s in crate::perp_fetch::TRADFI {
        if let Some(m) = funding.get(s) {
            writeln!(o, "   {s:<8} {:>+6.1}%  ({} days from {})", 36500.0 * m.values().sum::<f64>() / m.len() as f64, m.len(), ct::date(*m.keys().next().unwrap()))?;
        }
    }

    // each sleeve on its own, at the same risk as inside the book
    writeln!(o, "\nEACH SLEEVE ALONE, net Sharpe (t) | before trading costs in 2023–2026")?;
    writeln!(o, "   {:<22} {}| gross", "", wins[..4].iter().map(|x| format!("{:>18}", x.0)).collect::<String>())?;
    let free = Plan { cost: 0.0, stop_cost: 0.0, ..plan };
    let mut alone: Vec<Vec<Day>> = vec![];
    let mut sj = vec![];
    for (n, s) in names.iter().zip(&real) {
        let v = pm::simulate(w, &[s], 4.0, &plan, a0, z).0;
        let g = pm::simulate(w, &[s], 4.0, &free, a0, z).0;
        let st: Vec<Value> = wins.iter().map(|x| ct::stats(&cut(&v, x))).collect();
        writeln!(o, "   {n:<22} {}| {:>+5.2}", st[..4].iter().map(|s| format!("{:>+9.2} ({:>+5.2}) ", f(s, "sharpe"), f(s, "t"))).collect::<String>(), sharpe(&cut(&g, &wins[1])))?;
        sj.push(json!({"sleeve": n, "windows": wins.iter().zip(&st).map(|(a, b)| json!({"window": a.0, "stats": b})).collect::<Vec<_>>(), "gross_2023_2026": ct::stats(&cut(&g, &wins[1])), "years": years.iter().map(|y| json!({"year": y.0, "stats": ct::stats(&cut(&v, y))})).collect::<Vec<_>>()}));
        alone.push(v);
    }
    writeln!(o, "   net return by year, % of the balance (at a quarter of the risk)")?;
    for (n, v) in names.iter().zip(&alone) {
        writeln!(o, "   {n:<22} {}", years.iter().map(|y| format!("{:>7}{:>+6.1}", y.0, 100.0 * cut(v, y).iter().map(|x| x.net).sum::<f64>())).collect::<String>())?;
    }
    writeln!(o, "   correlation of the daily results, 2023–2026")?;
    for i in 0..4 {
        writeln!(o, "   {:<22} {}", names[i], (0..4).map(|j| format!("{:>+6.2}", corr(&cut(&alone[i], &wins[1]), &cut(&alone[j], &wins[1])))).collect::<String>())?;
    }

    // the book
    let (main, stops) = pm::simulate(w, &all, 4.0, &plan, a0, z);
    writeln!(o, "\nTHE BOOK (stopped on {stops} days of {})", main.len())?;
    let mut st = vec![];
    for x in wins.iter().chain(&years) {
        let s = ct::stats(&cut(&main, x));
        writeln!(o, "   {:<17} net {:>+6.1}%  daily volatility {:.2}%  Sharpe {:>+5.2}  t {:>+5.2}  max drawdown {:>4.1}%  worst open {:>+5.1}% | positions {:>3.0}%, funding {:>+5.1}%, costs {:>4.1}%", x.0, 100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year") / 365f64.sqrt(), f(&s, "sharpe"), f(&s, "t"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"), 100.0 * f(&s, "gross"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"))?;
        st.push(json!({"window": x.0, "stats": s}));
    }
    writeln!(o, "   without one sleeve, Sharpe 2023–2026: {}", (0..4).map(|k| {
        let s: Vec<&Sleeve> = real.iter().enumerate().filter(|x| x.0 != k).map(|x| x.1).collect();
        format!("{} {:+.2}; ", names[k].split(' ').next().unwrap(), sharpe(&cut(&pm::simulate(w, &s, 3.0, &plan, a0, z).0, &wins[1])))
    }).collect::<String>())?;

    // random books
    let from = ct::idx(a0);
    let rnd: Vec<Vec<Day>> = std::thread::scope(|s| {
        let (plan, real) = (&plan, &real);
        let h: Vec<_> = (0..4u64)
            .map(|k| {
                s.spawn(move || {
                    let mut rng = Rng(0x0AC0_0000 + 104_729 * (k + 1));
                    let _ = real;
                    (0..BOOKS / 4)
                        .map(|_| {
                            let d1 = pm::random_dirs(w.trend.iter().map(|x| x.1.as_slice()), from, &mut rng);
                            let d4 = pm::random_dirs(w.etfs.iter().map(|x| x.dir.as_slice()), from, &mut rng);
                            let (m2, m3) = (pm::swaps(&w.members, &mut rng), pm::swaps(&w.members, &mut rng));
                            let v = [pm::crypto_trend(w, Some(&d1)), pm::cross_section(w, &w.members, Score::Momentum, Some(&m2)), pm::cross_section(w, &w.members, Score::Carry, Some(&m3)), pm::other_trend(w, Some(&d4))];
                            pm::simulate(w, &v.iter().collect::<Vec<_>>(), 4.0, plan, a0, z).0
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    writeln!(o, "\n{BOOKS} RANDOM BOOKS (same construction, no information), net Sharpe")?;
    let mut beat = vec![];
    for x in &wins {
        let mut v: Vec<f64> = rnd.iter().map(|b| sharpe(&cut(b, x))).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let s = sharpe(&cut(&main, x));
        let p = v.iter().filter(|y| **y < s).count() as f64 / v.len() as f64;
        writeln!(o, "   {:<17} mean {:>+5.2}, 95% of them below {:>+5.2} | the book {s:>+5.2} is better than {:>5.1}%", x.0, v.iter().sum::<f64>() / v.len() as f64, v[v.len() * 95 / 100], 100.0 * p)?;
        beat.push(json!({"window": x.0, "book": s, "better_than": p, "random_mean": v.iter().sum::<f64>() / v.len() as f64, "random_95": v[v.len() * 95 / 100]}));
    }
    let costs = |v: &[Day]| 100.0 * f(&ct::stats(&cut(v, &wins[1])), "cost_year");
    writeln!(o, "   costs a year in 2023–2026: the book {:.1}%, random books {:.1}% on average", costs(&main), rnd.iter().take(200).map(|b| costs(b)).sum::<f64>() / 200.0)?;

    // the account
    writeln!(o, "\nTHE ACCOUNT")?;
    let mut res = vec![];
    let mut put = |o: &mut String, label: String, s: Value| -> Result<f64> {
        writeln!(o, "   {label:<56} {}", line(&s))?;
        let e = f(&s, "ev");
        res.push(json!({"case": label, "summary": s}));
        Ok(e)
    };
    let test = cut(&main, &wins[1]);
    let real_ev = put(&mut o, "(a) real history, a start every 5 days, 2023–2026".into(), ct::summary(&ct::rolling(&test, &firm, H, 5), &firm))?;
    let mut evs = vec![];
    for x in &wins {
        evs.push(put(&mut o, format!("(b) bootstrap, {}", x.0), boot(&cut(&main, x), &firm, 41))?);
    }
    for x in &years[3..] {
        put(&mut o, format!("    bootstrap of {} alone", x.0), boot(&cut(&main, x), &firm, 41))?;
    }
    let u = ct::ev_uncertainty(&test, &firm, H, 300, 400, 43);
    let mean_u = u.iter().sum::<f64>() / u.len() as f64;
    let q = |p: f64| u[((u.len() - 1) as f64 * p) as usize];
    let corrected = 2.0 * evs[1] - mean_u;
    writeln!(o, "   (c) 2023–2026: EV 90% range {:+.0} … {:+.0} $; EV > 0 in {:.0}% of resampled histories; bias-corrected EV {corrected:+.0} $", q(0.05), q(0.95), 100.0 * u.iter().filter(|x| **x > 0.0).count() as f64 / u.len() as f64)?;
    // no edge: a random book lived through once, never resampled from its own luck
    let v: Vec<Attempt> = rnd.iter().flat_map(|b| ct::rolling(&cut(b, &wins[1]), &firm, H, 50)).collect();
    let none = ct::summary(&v, &firm);
    let none_ev = put(&mut o, format!("no-edge books, {} attempts in 2023–2026", v.len()), none)?;

    writeln!(o, "\nPRUDENCE, bootstrap on 2023–2026")?;
    let run2 = |plan: &Plan, firm: &Firm| boot(&cut(&pm::simulate(w, &all, 4.0, plan, a0, z).0, &wins[1]), firm, 44);
    let double = Plan { cost: 2.0 * plan.cost, stop_cost: 2.0 * plan.stop_cost, ..plan };
    let pr = [
        put(&mut o, "costs doubled".into(), run2(&double, &Firm { cost: 0.002, ..firm }))?,
        put(&mut o, "the 10% floor trails the best balance".into(), run2(&plan, &Firm { trailing: true, ..firm }))?,
        put(&mut o, "daily limit measured from the day's high".into(), run2(&plan, &Firm { daily_from_high: true, ..firm }))?,
    ];
    put(&mut o, "all three together".into(), run2(&double, &Firm { cost: 0.002, trailing: true, daily_from_high: true, ..firm }))?;
    put(&mut o, "only one payout is ever received".into(), run2(&plan, &Firm { one_payout: true, ..firm }))?;

    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let g1 = f(&beat[1], "better_than") > 0.95 && f(&beat[2], "book") > 0.0 && f(&beat[3], "book") > 0.0;
    let g2 = real_ev > 0.0 && evs[2] > 0.0 && evs[3] > 0.0 && evs[4] > 0.0;
    let g3 = pr.iter().all(|e| *e > 0.0);
    let g4 = corrected > none_ev;
    writeln!(o, "\nGATES: 1 skill {} | 2 goal {} | 3 prudence {} | 4 not just the contract {} ({corrected:+.0} against {none_ev:+.0} $)", ok(g1), ok(g2), ok(g3), ok(g4))?;
    js.insert("sleeves".into(), json!(sj));
    js.insert("book".into(), json!({"stops": stops, "stats": st}));
    js.insert("random".into(), json!(beat));
    js.insert("account".into(), json!(res));
    js.insert("bias_corrected".into(), json!({"ev": corrected, "no_edge": none_ev}));
    js.insert("gates".into(), json!([g1, g2, g3, g4]));
    let r8 = |x: f64| (x * 1e8).round() / 1e8;
    js.insert("daily".into(), json!(main.iter().enumerate().map(|(i, x)| json!([x.date, r8(x.net), r8(x.worst), r8(alone[0][i].net), r8(alone[1][i].net), r8(alone[2][i].net), r8(alone[3][i].net)])).collect::<Vec<_>>()));
    print!("{o}");
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
