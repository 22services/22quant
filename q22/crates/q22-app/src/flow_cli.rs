//! `q22 flow`: Addendum AK report. Net taker flow (long the coins whose balance of impatient buying is unusually high over seven
//! days, short those where it is unusually low) alone, then with the frozen funding book of Addendum AJ in one account, on Bybit.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::premia::{self as pm, CapRule, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{load_perps, Data, What, FIRM, RISK};
use crate::premia_cli::{boot, corr, cut, d, f, sharpe, Win};

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let (z, z_known) = (d(2026, 11, 30), d(2026, 7, 14));
    let mut perps = load_perps(dir, caps)?;
    pm::load_flow(&dir.join("perp_flow.csv"), &mut perps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let zone = pm::load_zone(&dir.join("bybit_zone.csv"), &dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    let what = What {
        skill: ("FLOW (long the most bought by impatient traders, short the most sold, for each coin's habits)", vec![Score::Flow]),
        new_coins: false,
        account: ("BOTH (funding and flow, half of the risk each)", vec![Score::Carry, Score::Flow]),
    };
    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AK — net taker flow over seven days on Binance, alone and with the funding book of Addendum AJ, traded on Bybit\nσ* {:.2}% a day, costs {:.0} bp, weights 1/volatility, no contract of the Innovation Zone, market caps from {caps}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;
    let mut gates = [true; 4];
    let (mut table, mut rows_js) = (String::new(), vec![]);
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        let mut dt = Data::new(if hole == 0 { z } else { z_known });
        // both papers' samples end before
        dt.wins[4] = ("after 2024-01-01", d(2024, 1, 1), dt.z);
        let label = format!("unknown market cap {}, hole in the upload {}", if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        for (i, x) in perps.iter_mut().enumerate() {
            x.venue = Some((0..n).map(|t| masks[hole][i][t] && !zone[i][t]).collect());
        }
        pm::allow(&mut perps, rule);
        let mut w = World::new(perps, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]).by_risk();
        let (v, g, both, flow) = dt.evaluate(&mut o, &w, &what, &label, 1000, 0x0AC8_0000 + 0x4_0000 * k as u64)?;
        let test = &dt.wins[1];
        let early: Win = ("2021-07–2022", d(2021, 7, 1), d(2022, 12, 31));
        let sim = |w: &World, s: &[&Sleeve]| -> Vec<Day> { pm::simulate(w, s, s.len() as f64, &RISK, dt.a0, dt.z).0 };
        let fund = sim(&w, &[&both.sleeves[0]]);
        let row = |o: &mut String, name: &str, b: &[Day]| -> Result<Value> {
            let e = f(&boot(&cut(b, test), &FIRM, 51), "ev");
            let x: Vec<Win> = std::iter::once(early).chain(dt.wins[1..].iter().copied()).collect();
            let c: Vec<Value> = x.iter().map(|x| ct::stats(&cut(b, x))).collect();
            writeln!(o, "   {name:<44} {}| EV 2023–2026 {e:>+7.0} $", x.iter().zip(&c).map(|(x, s)| format!("{} {:+.2} (t {:+.1})  ", x.0, f(s, "sharpe"), f(s, "t"))).collect::<String>())?;
            Ok(json!({"book": name, "ev": e, "windows": x.iter().zip(&c).map(|(x, s)| json!([x.0, f(s, "sharpe"), f(s, "t"), f(s, "mean_year")])).collect::<Vec<_>>()}))
        };
        let all = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let trend = sim(&w, &[&pm::cross_section(&w, &all, Score::Momentum, None)]);
        writeln!(table, "\n{label} — net Sharpe (t); correlation of FLOW in 2023–2026 with the funding book {:+.2}, with the 7-day momentum of the same coins {:+.2}", corr(&cut(&flow.book, test), &cut(&fund, test)), corr(&cut(&flow.book, test), &cut(&trend, test)))?;
        let mut rows = vec![row(&mut table, "FLOW alone", &flow.book)?, row(&mut table, "funding alone (AJ)", &fund)?, row(&mut table, "BOTH", &both.book)?];

        // reported, no gate
        let late = |w: &World, s: Score, lag: usize| pm::cross_section_late(w, &all, s, None, lag);
        rows.push(row(&mut table, "BOTH, every trade one day late", &sim(&w, &[&late(&w, Score::Carry, 1), &late(&w, Score::Flow, 1)]))?);
        let dollars = late(&w, Score::Dollars, 0);
        rows.push(row(&mut table, "FLOW in dollars, as in the thesis", &sim(&w, &[&dollars]))?);
        rows.push(row(&mut table, "BOTH with the flow in dollars", &sim(&w, &[&both.sleeves[0], &dollars]))?);
        rows.push(row(&mut table, "7-day momentum of the same coins", &trend)?);
        let span = ct::idx(test.1)..=ct::idx(test.2);
        let parts: Vec<(f64, f64)> = [&flow.sleeves[0], &both.sleeves[0], &dollars].map(|s| pm::standing_part(&w, s, &all, RISK.sigma, span.clone())).into();
        let by = pm::by_contract(&w, &flow.sleeves[0], RISK.sigma, span);
        let mut order: Vec<usize> = (0..by.len()).collect();
        order.sort_by(|a, b| by[*b].total_cmp(&by[*a]));
        let best = order[..10].to_vec();
        let name = |v: &[usize]| v.iter().map(|&i| format!("{} {:+.1}%", w.perps[i].base, 100.0 * by[i])).collect::<Vec<_>>().join(", ");
        let coins_line = format!("   FLOW 2023–2026, best coins: {} (of {:+.0}% in all, before costs)\n   worst: {}", name(&best), 100.0 * by.iter().sum::<f64>(), name(&order.iter().rev().take(10).copied().collect::<Vec<_>>()));
        let kept: Vec<Vec<bool>> = best.iter().map(|&i| std::mem::replace(&mut w.perps[i].allowed, vec![false; n])).collect();
        let fewer = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let s = pm::cross_section(&w, &fewer, Score::Flow, None);
        rows.push(row(&mut table, "FLOW without its ten best coins", &sim(&w, &[&s]))?);
        best.iter().zip(kept).for_each(|(&i, k)| w.perps[i].allowed = k);
        writeln!(table, "{coins_line}")?;
        let part = |x: &(f64, f64)| format!("{:+.0}% before costs, of which {:+.0}% from standing positions", 100.0 * x.0, 100.0 * x.1);
        writeln!(table, "   2023–2026: FLOW {}; the funding book {}; the flow in dollars {}", part(&parts[0]), part(&parts[1]), part(&parts[2]))?;

        let net = |b: &[Day], x: &Win| f(&ct::stats(&cut(b, x)), "mean_year");
        let now = ct::stats(&cut(&both.book, test));
        let moving = parts[0].0 > 0.0 && parts[0].1 < 0.5 * parts[0].0;
        let r = [g[0] && net(&flow.book, &dt.wins[4]) > 0.0 && moving, g[1] && g[2] && g[3], f(&now, "t") >= 3.0 && net(&both.book, &early) > 0.0, sharpe(&cut(&both.book, test)) > sharpe(&cut(&fund, test))];
        writeln!(table, "   gates: 1 skill of FLOW alone {} | 2 the account {} (EV bias-corrected {:+.0} against {:+.0} $) | 3 the owner's bar {} (t {:+.2}, {:+.1}% a year in 2021-07–2022) | 4 better together {}", ok(r[0]), ok(r[1]), f(&v, "bias_corrected"), f(&v, "no_edge"), ok(r[2]), f(&now, "t"), 100.0 * net(&both.book, &early), ok(r[3]))?;
        gates.iter_mut().zip(r).for_each(|(g, x)| *g &= x);
        rows_js.push(json!({"run": label, "rows": rows, "parts": parts, "gates": r}));
        js.insert(format!("run{}", k + 1), v);
        perps = w.perps;
    }
    writeln!(o, "\nSUMMARY{table}")?;
    writeln!(o, "\nGATES OF ADDENDUM AK (in the four runs): 1 skill of FLOW alone {} | 2 the account {} | 3 the owner's bar {} | 4 better together {}", ok(gates[0]), ok(gates[1]), ok(gates[2]), ok(gates[3]))?;
    js.insert("table".into(), json!(rows_js));
    js.insert("gates".into(), json!(gates));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
