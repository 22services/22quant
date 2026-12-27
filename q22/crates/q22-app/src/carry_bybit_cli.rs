//! `q22 carry-book --bybit`: Addendum AE report. The book of Addendum AD on the exchange where the account trades:
//! how much of it exists there, what its funding and prices differ by, and AD's four gates on Bybit's own data.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use q22_research::crypto_trend::{self as ct, Rng};
use q22_research::premia::{self as pm, CapRule, Perp, Score, Twin, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{left_of_the_payment, Data, Style, FIRM, RISK};
use crate::premia_cli::{boot, cut, d, f, sharpe};

/// Spearman correlation of two lists.
fn ranks(a: &[f64], b: &[f64]) -> f64 {
    let r = |v: &[f64]| {
        let mut o: Vec<usize> = (0..v.len()).collect();
        o.sort_by(|x, y| v[*x].total_cmp(&v[*y]));
        let mut r = vec![0.0; v.len()];
        o.iter().enumerate().for_each(|(k, i)| r[*i] = k as f64);
        r
    };
    let (x, y, m) = (r(a), r(b), (a.len() as f64 - 1.0) / 2.0);
    let (mut c, mut v) = (0.0, 0.0);
    for (p, q) in x.iter().zip(&y) {
        c += (p - m) * (q - m);
        v += (p - m) * (p - m);
    }
    c / v
}

pub fn run(dir: &Path, caps: &str, style: Style, out: &Path) -> Result<()> {
    let z = d(2026, 11, 30);
    // the upload's funding stops between 14 and 16 July 2026: the bound that forbids its holes ends there
    let z_known = d(2026, 7, 14);
    let dt = Data::new(z);
    let load = || -> Result<Vec<Perp>> {
        let mut p = pm::load(&dir.join("perp_daily.csv"), &dir.join("binance_daily.csv"))?;
        pm::load_caps(&dir.join(caps), &mut p)?;
        for x in ["", "_wide"] {
            pm::load_funding(&dir.join(format!("perp_funding{x}.csv")), &mut p)?;
            pm::load_hours(&dir.join(format!("perp_1h{x}.csv")), &mut p)?;
        }
        Ok(p)
    };
    let mut perps = load()?;
    let twins: Vec<Twin> = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let world = |p: Vec<Perp>| style.world(World::new(p, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]));
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    o += style.title();
    writeln!(o, "Addendum AE — the carry book on Bybit, σ* {:.2}% a day, costs {:.0} bp, market caps from {caps}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;

    // AD's own positions, valued on both exchanges
    pm::allow(&mut perps, CapRule::Known);
    let w = world(perps);
    let members = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
    let s = pm::cross_section(&w, &members, Score::Carry, None);
    let (mut held, mut there, mut priced) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let (mut fa, mut fb, mut dp) = (vec![[0.0f64; 2]; n], vec![[0.0f64; 2]; n], vec![0.0; n]);
    let mut rho = vec![f64::NAN; n];
    for t in ct::idx(dt.a0)..=ct::idx(z) {
        for &(i, x) in &s.w[t - 1] {
            let (x, p, y) = (x * s.k[t - 1] * RISK.sigma, &w.perps[i], &twins[i]);
            held[t] += x.abs();
            if y.on[t] {
                there[t] += x.abs();
            }
            if y.on[t] && y.rate[t].is_finite() && p.fund[t].is_finite() {
                let leg = (x < 0.0) as usize;
                fa[t][leg] -= x * p.fund[t];
                fb[t][leg] -= x * y.rate[t];
            }
            if y.on[t] && y.c[t].is_finite() && y.c[t - 1].is_finite() && p.c[t].is_finite() && p.c[t - 1].is_finite() {
                priced[t] += x.abs();
                dp[t] += x * (y.c[t] / y.c[t - 1] - p.c[t] / p.c[t - 1]);
            }
        }
        let v: Vec<(f64, f64)> = members[t].iter().filter(|&&i| w.perps[i].allowed[t]).map(|&i| (w.perps[i].fund[t - 6..=t].iter().sum::<f64>(), twins[i].rate[t - 6..=t].iter().sum::<f64>())).filter(|x| x.0.is_finite() && x.1.is_finite()).collect();
        if v.len() >= 10 {
            rho[t] = ranks(&v.iter().map(|x| x.0).collect::<Vec<_>>(), &v.iter().map(|x| x.1).collect::<Vec<_>>());
        }
    }
    let sum = |v: &[f64], a: usize, b: usize| v[a..=b].iter().sum::<f64>();
    writeln!(o, "\nPARTS 1 AND 2 — the positions of AD's book ALL, seen on Bybit")?;
    let mut pj = vec![];
    for x in dt.years.iter().chain(&dt.wins[1..2]) {
        let (a, b) = (ct::idx(x.1), ct::idx(x.2));
        let y = 365.0 / (b - a + 1) as f64;
        let leg = |v: &[[f64; 2]], k: usize| 100.0 * y * v[a..=b].iter().map(|x| x[k]).sum::<f64>();
        let (la, sa, lb, sb) = (leg(&fa, 0), leg(&fa, 1), leg(&fb, 0), leg(&fb, 1));
        let r: Vec<f64> = rho[a..=b].iter().copied().filter(|x| x.is_finite()).collect();
        let c = sum(&there, a, b) / sum(&held, a, b);
        writeln!(o, "   {:<10} on Bybit {:>5.1}% of the book | funding a year on positions known on both: Binance {:>+6.1}% (longs {la:>+5.1}, shorts {sa:>+5.1}), Bybit {:>+6.1}% (longs {lb:>+5.1}, shorts {sb:>+5.1}), ratio {:>5.2} | price {:>+5.2}% a year on {:>3.0}% of the book | rank correlation {:.2}", x.0, 100.0 * c, la + sa, lb + sb, (lb + sb) / (la + sa), 100.0 * y * sum(&dp, a, b), 100.0 * sum(&priced, a, b) / sum(&held, a, b), r.iter().sum::<f64>() / r.len().max(1) as f64)?;
        pj.push(json!({"window": x.0, "coverage": c, "funding_binance": [la, sa], "funding_bybit": [lb, sb], "price_gap_year": y * sum(&dp, a, b), "rank_correlation": r.iter().sum::<f64>() / r.len().max(1) as f64}));
    }
    let (a, b) = (ct::idx(dt.wins[1].1), ct::idx(z));
    let coverage = sum(&there, a, b) / sum(&held, a, b);
    let t2: Vec<usize> = (a..=b).filter(|&t| fa[t] != [0.0; 2]).collect();
    let both = |v: &[[f64; 2]], t: usize| v[t][0] + v[t][1];
    let ratio = |ix: &mut dyn Iterator<Item = usize>| {
        let (x, y) = ix.fold((0.0, 0.0), |s, t| (s.0 + both(&fa, t), s.1 + both(&fb, t)));
        y / x
    };
    let r = ratio(&mut t2.iter().copied());
    let mut rng = Rng(0x0AE0_0001);
    let mut rb: Vec<f64> = (0..10_000).map(|_| ratio(&mut ct::resample(t2.len(), t2.len(), 20, &mut rng).into_iter().map(|k| t2[k]))).collect();
    rb.sort_by(|a, b| a.total_cmp(b));
    let gap: Vec<f64> = (a..=b).filter(|&t| priced[t] > 0.0).map(|t| dp[t]).collect();
    let m = gap.iter().sum::<f64>() / gap.len() as f64;
    let sd = (gap.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (gap.len() - 1) as f64).sqrt();
    let t_gap = m / sd * (gap.len() as f64).sqrt();
    writeln!(o, "   2023–2026: coverage {:.1}%; R = {r:.3} on {} days, 90% range {:.3} … {:.3}; price difference {:+.2}% a year, t {t_gap:+.2}", 100.0 * coverage, t2.len(), rb[500], rb[9500], 36500.0 * m)?;
    js.insert("parts".into(), json!({"years": pj, "coverage": coverage, "ratio": r, "ratio_low": rb[500], "ratio_high": rb[9500], "price_gap_year": 365.0 * m, "price_gap_t": t_gap}));

    // AD's gates on Bybit's own data
    let mut perps = w.perps;
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    let mut all = [true; 4];
    let (mut table, mut ag, mut agj) = (String::new(), String::new(), vec![]);
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        perps.iter_mut().zip(&masks[hole]).for_each(|(p, m)| p.venue = Some(m.clone()));
        pm::allow(&mut perps, rule);
        let mut w = world(perps);
        let label = format!("unknown market cap {}, hole in the upload {}", if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        let dt = Data::new(if hole == 0 { z } else { z_known });
        let (v, g, t_all, t_new) = dt.evaluate(&mut o, &w, &label, 1000, 0x0AE1_0000 + 0x4_0000 * k as u64)?;
        (0..4).for_each(|i| all[i] &= g[i]);
        if style.until_median {
            let pay = [1, 2, 3].map(|x| left_of_the_payment(&cut(&t_all.book, &dt.wins[x])));
            let (now, af) = (ct::stats(&cut(&t_all.book, &dt.wins[1])), dt.without_memory(&mut w));
            let ok = [pay[1].0 > 0.0 && pay[2].0 > 0.0 && pay[0].1 >= 3.0, g.iter().all(|x| *x), f(&now, "sharpe") > af, f(&now, "t") >= 3.0];
            writeln!(ag, "   {label:<75} left of the payment {:+.1}% a year (t {:+.1}), halves {:+.1}% / {:+.1}% | net Sharpe {:+.2} (t {:+.2}) against {af:+.2} without memory | {}", pay[0].0, pay[0].1, pay[1].0, pay[2].0, f(&now, "sharpe"), f(&now, "t"), ok.map(|x| if x { "PASS" } else { "FAIL" }).join(" "))?;
            agj.push(json!({"run": label, "left_of_the_payment": pay, "sharpe": f(&now, "sharpe"), "t": f(&now, "t"), "sharpe_af": af, "ok": ok}));
        }
        let sh = |b: &[ct::Day]| [0, 1, 2, 3].map(|x| format!("{:+.2}", sharpe(&cut(b, &dt.wins[x])))).join(" / ");
        writeln!(table, "   {label:<75} ALL {} | NEW {} | EV bias-corrected {:+.0} against {:+.0} $ | gates {}", sh(&t_all.book), sh(&t_new.book), f(&v, "bias_corrected"), f(&v, "no_edge"), g.map(|x| if x { "PASS" } else { "FAIL" }).join(" "))?;
        js.insert(format!("run{}", k + 1), v);
        perps = w.perps;
    }

    writeln!(o, "\nREPORTED, NO GATE (unknown caps forbidden, holes filled)")?;
    perps.iter_mut().zip(&masks[0]).for_each(|(p, m)| p.venue = Some(m.clone()));
    pm::allow(&mut perps, CapRule::Known);
    let mut w = world(perps);
    let (u_all, u_new) = pm::allowed_universe(&w.perps);
    let (all_m, new_m) = (pm::daily_members(&u_all, n), pm::daily_members(&u_new, n));
    let mut rj: Vec<Value> = vec![];
    let mut show = |o: &mut String, name: &str, w: &World, m: &[Vec<usize>], lag: usize, from| -> Result<()> {
        let b = pm::simulate(w, &[&pm::cross_section_late(w, m, Score::Carry, None, lag)], 1.0, &RISK, from, z).0;
        let e = f(&boot(&cut(&b, &dt.wins[1]), &FIRM, 51), "ev");
        writeln!(o, "   {name:<58} net Sharpe {}| EV 2023–2026 {e:+.0} $", dt.wins.iter().map(|x| format!("{} {:+.2}  ", x.0, sharpe(&cut(&b, x)))).collect::<String>())?;
        rj.push(json!({"case": name, "ev": e, "sharpe": dt.wins.iter().map(|x| json!([x.0, sharpe(&cut(&b, x))])).collect::<Vec<_>>()}));
        Ok(())
    };
    let n0 = d(2021, 9, 1);
    show(&mut o, "ALL, every trade one day late", &w, &all_m, 1, dt.a0)?;
    show(&mut o, "NEW, every trade one day late", &w, &new_m, 1, n0)?;
    w.perps.iter_mut().for_each(|p| p.signal = None);
    show(&mut o, "ALL, ranked on Bybit's own funding", &w, &all_m, 0, dt.a0)?;
    show(&mut o, "NEW, ranked on Bybit's own funding", &w, &new_m, 0, n0)?;
    js.insert("reported".into(), json!(rj));

    let gates = [coverage >= 0.90, rb[500] >= 0.75, t_gap > -2.0, all.iter().all(|x| *x)];
    writeln!(o, "\nSUMMARY (net Sharpe 2020-07–2022 / 2023–2026 / 2023–2024 / 2025–2026; gates skill, goal, prudence, not just the contract)\n{table}")?;
    writeln!(o, "GATES OF ADDENDUM AE: 1 coverage {} | 2 funding {} | 3 price {} | 4 AD's gates in all four runs {}", ["FAIL", "PASS"][gates[0] as usize], ["FAIL", "PASS"][gates[1] as usize], ["FAIL", "PASS"][gates[2] as usize], ["FAIL", "PASS"][gates[3] as usize])?;
    js.insert("gates".into(), json!(gates));
    if style.until_median {
        writeln!(o, "\nADDENDUM AG (gates: 1 left of the payment > 0 in both halves and t ≥ 3 | 2 AD's four | 3 better than AF | 4 net t ≥ 3, required of the first run only)\n{ag}")?;
        js.insert("ag".into(), json!(agj));
    }
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn rank_correlation() {
        let a = [1.0, 2.0, 3.0, 4.0];
        assert!((super::ranks(&a, &[10.0, 20.0, 30.0, 40.0]) - 1.0).abs() < 1e-12);
        assert!((super::ranks(&a, &[4.0, 3.0, 2.0, 1.0]) + 1.0).abs() < 1e-12);
        assert!((super::ranks(&a, &[1.0, 3.0, 2.0, 4.0]) - 0.8).abs() < 1e-12);
    }
}
