//! `q22 rankings`: Addendum AL report. Ten documented rankings from daily public figures, each alone and then with the frozen
//! funding book of Addendum AJ in one account, on Bybit, judged with a bar for ten tests.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::premia::{self as pm, CapRule, Ranking, Score, Sleeve, World};
use serde_json::json;

use crate::carry_book_cli::{load_perps, Data, What, RISK};
use crate::premia_cli::{cut, d, f, sharpe, Win};

/// 5% shared by ten one-sided tests.
const BAR: f64 = 2.58;

/// What `v` earns beyond `beta` times `x`: (beta, % a year, t).
fn beyond(v: &[Day], x: &[Day]) -> (f64, f64, f64) {
    let n = v.len() as f64;
    let mean = |v: &[Day]| v.iter().map(|d| d.net).sum::<f64>() / n;
    let (mv, mx) = (mean(v), mean(x));
    let sxx: f64 = x.iter().map(|d| (d.net - mx).powi(2)).sum();
    let beta = v.iter().zip(x).map(|(a, b)| (a.net - mv) * (b.net - mx)).sum::<f64>() / sxx;
    let alpha = mv - beta * mx;
    let s2 = v.iter().zip(x).map(|(a, b)| (a.net - alpha - beta * b.net).powi(2)).sum::<f64>() / (n - 2.0);
    (beta, 36500.0 * alpha, alpha / (s2 * (1.0 / n + mx * mx / sxx)).sqrt())
}

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let (z, z_known) = (d(2026, 11, 30), d(2026, 7, 14));
    let mut perps = load_perps(dir, caps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let zone = pm::load_zone(&dir.join("bybit_zone.csv"), &dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    let early: Win = ("2021-07–2022", d(2021, 7, 1), d(2022, 12, 31));
    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AL — ten documented rankings, alone and with the funding book of Addendum AJ, traded on Bybit\nσ* {:.2}% a day, costs {:.0} bp, weights 1/volatility, no contract of the Innovation Zone, market caps from {caps}; bar for one of ten tests t ≥ {BAR}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;
    let mut gates = [[true; 2]; 10];
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        let dt = Data::new(if hole == 0 { z } else { z_known });
        let label = format!("unknown market cap {}, hole in the upload {}", if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        for (i, x) in perps.iter_mut().enumerate() {
            x.venue = Some((0..n).map(|t| masks[hole][i][t] && !zone[i][t]).collect());
        }
        pm::allow(&mut perps, rule);
        let mut w = World::new(perps, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]).by_risk();
        let all = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let wins = [early, dt.wins[1], dt.wins[2], dt.wins[3]];
        let test = &dt.wins[1];
        let span = ct::idx(test.1)..=ct::idx(test.2);
        let sim = |w: &World, s: &[&Sleeve]| -> Vec<Day> { pm::simulate(w, s, s.len() as f64, &RISK, dt.a0, dt.z).0 };
        let st = |b: &[Day]| -> Vec<(f64, f64, f64)> { wins.iter().map(|x| ct::stats(&cut(b, x))).map(|s| (f(&s, "sharpe"), f(&s, "t"), f(&s, "mean_year"))).collect() };
        let show = |v: &[(f64, f64, f64)]| v.iter().map(|x| format!("{:+.2} ({:+.1})", x.0, x.1)).map(|x| format!("{x:>13}")).collect::<Vec<_>>().join(" ");
        let carry = pm::cross_section(&w, &all, Score::Carry, None);
        let fund = sim(&w, &[&carry]);
        let base = st(&fund);
        writeln!(o, "\n════ {label} ════\nnet Sharpe (t)   {}", wins.map(|x| format!("{:>13}", x.0)).join(" "))?;
        writeln!(o, "funding (AJ)     {}", show(&base))?;
        let mut rows = vec![];
        for (r, gate) in Ranking::ALL.into_iter().zip(&mut gates) {
            (0..w.perps.len()).for_each(|i| w.perps[i].given = pm::rank(&w.perps[i], r));
            let s = pm::cross_section(&w, &all, Score::Given, None);
            let (alone, both) = (sim(&w, &[&s]), sim(&w, &[&carry, &s]));
            let (a, b) = (st(&alone), st(&both));
            let before = sharpe(&cut(&alone, test).into_iter().map(|x| Day { net: x.net + x.cost, ..x }).collect::<Vec<_>>());
            let (total, standing) = pm::standing_part(&w, &s, &all, RISK.sigma, span.clone());
            let (beta, left, tl) = beyond(&cut(&alone, test), &cut(&fund, test));
            let g = [a[1].1 >= BAR && a[2].2 > 0.0 && a[3].2 > 0.0, b[1].1 >= 3.0 && b[0].2 > 0.0 && b[1].0 > base[1].0];
            gate.iter_mut().zip(g).for_each(|(x, y)| *x &= y);
            let name = format!("{r:?}").to_uppercase();
            writeln!(o, "{name:<7} alone    {} | 2023–2026 before costs {before:+.2}; profit before costs {:+.0}%, of which {:+.0}% standing; beyond {beta:+.2} × funding {left:+.1}% a year (t {tl:+.1})\n        +funding {} | gates 1 {} 2 {}", show(&a), 100.0 * total, 100.0 * standing, show(&b), ok(g[0]), ok(g[1]))?;
            rows.push(json!({"ranking": name, "alone": a, "with_funding": b, "before_costs": before, "profit": [total, standing], "beyond_funding": [beta, left, tl], "gates": g}));
        }
        let best = rows.iter().max_by(|a, b| a["alone"][1][1].as_f64().unwrap().total_cmp(&b["alone"][1][1].as_f64().unwrap())).unwrap();
        writeln!(o, "best of the ten alone in 2023–2026: {} t {:+.2}", best["ranking"].as_str().unwrap(), best["alone"][1][1].as_f64().unwrap())?;
        js.insert(format!("run{}", k + 1), json!({"label": label, "funding": base, "rows": rows}));
        perps = w.perps;
    }
    let passed: Vec<Ranking> = Ranking::ALL.into_iter().zip(gates).filter(|(_, g)| g[0] && g[1]).map(|(r, _)| r).collect();
    writeln!(o, "\nGATES OF ADDENDUM AL (in the four runs)")?;
    for (r, g) in Ranking::ALL.into_iter().zip(gates) {
        writeln!(o, "   {:<7} 1 alone {} | 2 with the funding book {}", format!("{r:?}").to_uppercase(), ok(g[0]), ok(g[1]))?;
    }
    writeln!(o, "   to the account's gates: {}", if passed.is_empty() { "none".into() } else { format!("{passed:?}") })?;
    js.insert("gates".into(), json!(gates));

    // gate 3: whatever passed, on the account with 1,000 random books
    for r in passed {
        for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
            let dt = Data::new(if hole == 0 { z } else { z_known });
            for (i, x) in perps.iter_mut().enumerate() {
                x.venue = Some((0..n).map(|t| masks[hole][i][t] && !zone[i][t]).collect());
                x.given = pm::rank(x, r);
            }
            pm::allow(&mut perps, rule);
            let w = World::new(perps, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]).by_risk();
            let what = What { skill: ("RANKING alone", vec![Score::Given]), new_coins: false, account: ("BOTH (funding and the ranking, half of the risk each)", vec![Score::Carry, Score::Given]) };
            let (v, ..) = dt.evaluate(&mut o, &w, &what, &format!("{r:?}, run {}", k + 1), 1000, 0x0A10_0000 + 0x4_0000 * k as u64)?;
            js.insert(format!("{r:?}_run{}", k + 1), v);
            perps = w.perps;
        }
    }
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_beyond_another_book() {
        let day = |net: f64| Day { date: d(2024, 1, 1), net, worst: 0.0, drop: 0.0, gross: 0.0, coins: 0, fund: 0.0, cost: 0.0 };
        let x: Vec<Day> = (0..200).map(|t| day([0.01, -0.02, 0.005, 0.015][t % 4])).collect();
        // 0.5 × the other book, one basis point a day, and a small noise unrelated to it
        let v: Vec<Day> = x.iter().enumerate().map(|(t, d)| day(0.5 * d.net + 1e-4 + if t % 8 < 4 { 1e-5 } else { -1e-5 })).collect();
        let (beta, a, t) = beyond(&v, &x);
        assert!((beta - 0.5).abs() < 1e-9 && (a - 3.65).abs() < 1e-6 && t > 100.0, "{beta} {a} {t}");
    }
}
