//! `q22 issuance`: Addendum AH report. New supply (coins whose supply grew most over a year do worse than those whose
//! supply did not) alone, then with the funding book of Addendum AF in one account, on Binance and on Bybit.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::premia::{self as pm, CapRule, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{load_perps, Data, What, FIRM, RISK};
use crate::premia_cli::{boot, corr, cut, d, f, sharpe};

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let z = d(2026, 11, 30);
    let mut perps = load_perps(dir, caps)?;
    pm::load_supply(&dir.join(caps), &dir.join("binance_daily.csv"), &mut perps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let what = What {
        skill: ("ISSUE (long the least new supply, short the most)", vec![Score::Issuance]),
        new_coins: false,
        account: ("BOTH (funding and new supply, half of the risk each)", vec![Score::Carry, Score::Issuance]),
    };
    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AH — new supply over one year, alone and with the funding book, σ* {:.2}% a day, costs {:.0} bp, weights 1/volatility, market caps from {caps}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;
    let mut masks = vec![];
    let mut gates = [true; 4];
    let mut table = String::new();
    for (k, label) in ["Binance", "Bybit, hole in the upload filled with Binance", "Bybit, hole forbidden (to 2026-07-14)"].into_iter().enumerate() {
        if k == 1 {
            masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?.to_vec();
        }
        if k > 0 {
            perps.iter_mut().zip(&masks[k - 1]).for_each(|(p, m)| p.venue = Some(m.clone()));
        }
        pm::allow(&mut perps, CapRule::Known);
        let mut w = World::new(perps, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]).by_risk();
        let mut dt = Data::new(if k == 2 { d(2026, 7, 14) } else { z });
        dt.wins[4] = ("after 2024-06-01", d(2024, 6, 1), dt.z);
        let (v, g, both, issue) = dt.evaluate(&mut o, &w, &what, label, 1000, 0x0AF8_0000 + 0x4_0000 * k as u64)?;
        let test = &dt.wins[1];
        let sim = |w: &World, s: &[&Sleeve]| -> Vec<Day> { pm::simulate(w, s, s.len() as f64, &RISK, dt.a0, dt.z).0 };
        let af = sim(&w, &[&both.sleeves[0]]);
        let row = |o: &mut String, name: &str, b: &[Day]| -> Result<Value> {
            let e = f(&boot(&cut(b, test), &FIRM, 51), "ev");
            let c: Vec<Value> = dt.wins.iter().map(|x| ct::stats(&cut(b, x))).collect();
            writeln!(o, "   {name:<46} {}| EV 2023–2026 {e:>+7.0} $", dt.wins.iter().zip(&c).map(|(x, s)| format!("{} {:+.2} (t {:+.1})  ", x.0, f(s, "sharpe"), f(s, "t"))).collect::<String>())?;
            Ok(json!({"book": name, "ev": e, "windows": dt.wins.iter().zip(&c).map(|(x, s)| json!([x.0, f(s, "sharpe"), f(s, "t"), f(s, "mean_year")])).collect::<Vec<_>>()}))
        };
        writeln!(table, "\n{label} — net Sharpe (t); correlation of ISSUE with the funding book {:+.2} in 2023–2026", corr(&cut(&issue.book, test), &cut(&af, test)))?;
        let mut rows = vec![row(&mut table, "ISSUE alone", &issue.book)?, row(&mut table, "funding alone (AF)", &af)?, row(&mut table, "BOTH", &both.book)?];

        // reported, no gate
        let all = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let late = |w: &World, s: Score, lag: usize| pm::cross_section_late(w, &all, s, None, lag);
        rows.push(row(&mut table, "BOTH, every trade one day late", &sim(&w, &[&late(&w, Score::Carry, 1), &late(&w, Score::Issuance, 1)]))?);
        rows.push(row(&mut table, "ISSUE, supply known 30 days late", &sim(&w, &[&late(&w, Score::Issuance, 30)]))?);
        rows.push(row(&mut table, "BOTH, supply known 30 days late", &sim(&w, &[&both.sleeves[0], &late(&w, Score::Issuance, 30)]))?);
        let by = pm::by_contract(&w, &issue.sleeves[0], RISK.sigma, ct::idx(test.1)..=ct::idx(test.2));
        let mut order: Vec<usize> = (0..n.min(by.len())).collect();
        order.sort_by(|a, b| by[*b].total_cmp(&by[*a]));
        let best = order[..10].to_vec();
        let name = |v: &[usize]| v.iter().map(|&i| format!("{} {:+.1}%", w.perps[i].base, 100.0 * by[i])).collect::<Vec<_>>().join(", ");
        let coins_line = format!("   ISSUE 2023–2026, best coins: {} (of {:+.0}% in all, before costs)\n   worst: {}", name(&best), 100.0 * by.iter().sum::<f64>(), name(&order.iter().rev().take(10).copied().collect::<Vec<_>>()));
        let kept: Vec<Vec<bool>> = best.iter().map(|&i| std::mem::replace(&mut w.perps[i].allowed, vec![false; n])).collect();
        let fewer = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let s = pm::cross_section(&w, &fewer, Score::Issuance, None);
        rows.push(row(&mut table, "ISSUE without its ten best coins", &sim(&w, &[&s]))?);
        best.iter().zip(kept).for_each(|(&i, k)| w.perps[i].allowed = k);
        writeln!(table, "{coins_line}")?;

        let (now, early) = (ct::stats(&cut(&both.book, test)), ct::stats(&cut(&both.book, &dt.wins[0])));
        let r = [g[0], g[1] && g[2] && g[3], f(&now, "t") >= 3.0 && f(&early, "mean_year") > 0.0, sharpe(&cut(&both.book, test)) > sharpe(&cut(&af, test))];
        writeln!(table, "   gates: 1 skill of ISSUE alone {} | 2 the account {} | 3 the owner's bar {} (t {:+.2}, {:+.1}% a year in 2021–22) | 4 better together {}", ok(r[0]), ok(r[1]), ok(r[2]), f(&now, "t"), 100.0 * f(&early, "mean_year"), ok(r[3]))?;
        for (i, x) in r.into_iter().enumerate() {
            // Binance counts for the fourth gate only
            gates[i] &= x || (k == 0 && i < 3);
        }
        js.insert(["binance", "bybit1", "bybit2"][k].into(), json!({"report": v, "rows": rows, "gates": r}));
        perps = w.perps;
    }
    writeln!(o, "\nSUMMARY{table}")?;
    writeln!(o, "\nGATES OF ADDENDUM AH (1–3 in both Bybit runs, 4 in all three): 1 skill of ISSUE alone {} | 2 the account {} | 3 the owner's bar {} | 4 better together {}", ok(gates[0]), ok(gates[1]), ok(gates[2]), ok(gates[3]))?;
    js.insert("gates".into(), json!(gates));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
