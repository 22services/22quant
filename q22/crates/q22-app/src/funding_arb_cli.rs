//! `q22 funding-arb`: Addendum AM report. The same perpetual contract on Binance and Bybit, sold where funding is high and
//! bought where it is low, with and without break-even, judged as the owner's own money against T-bills.

use std::fmt::Write;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::NaiveDate;
use q22_research::crypto_trend as ct;
use q22_research::funding_arb::{run as simulate, Both, Day, Rule, Trade, Why};
use q22_research::premia::{self as pm, MIN_VOLUME};
use serde_json::json;

use crate::premia_cli::d;

const CAPITAL: f64 = 20_000.0;

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
}

/// (% a year, t) of a daily series.
fn mean_t(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let s = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0)).sqrt();
    (36500.0 * m, m / s * n.sqrt())
}

/// The contracts of both exchanges and the days on which a pair may be held.
pub fn load(dir: &Path) -> Result<(Vec<String>, Vec<Both>)> {
    let mut perps = pm::load(&dir.join("perp_daily.csv"), &dir.join("binance_daily.csv"))?;
    for x in ["", "_wide"] {
        pm::load_funding(&dir.join(format!("perp_funding{x}.csv")), &mut perps)?;
    }
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let n = perps[0].c.len();
    Ok(perps.into_iter().zip(twins).filter(|(_, y)| y.on.iter().any(|x| *x)).map(|(mut x, y)| {
        // another coin under the same name: the day before has no price to compare with
        (1..n).filter(|&t| x.age[t] == 1).collect::<Vec<_>>().into_iter().for_each(|t| x.c[t - 1] = f64::NAN);
        let ok = (0..n).map(|t| {
            let mut v: Vec<f64> = y.volume[t.saturating_sub(29)..=t].iter().copied().filter(|v| v.is_finite()).collect();
            t >= 29 && (t - 6..=(t + 1).min(n - 1)).all(|u| y.on[u]) && x.qv30[t] >= MIN_VOLUME && v.len() >= 15 && median(&mut v) >= MIN_VOLUME && [x.c[t], y.c[t], x.fund[t], y.rate[t]].iter().all(|v| v.is_finite())
        }).collect();
        (x.sym, Both { close: [x.c, y.c], fund: [x.fund, y.rate], ok })
    }).unzip())
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let (names, pairs) = load(dir)?;
    let mut bill = vec![f64::NAN; pairs[0].ok.len()];
    for l in std::fs::read_to_string(dir.join("tbill_13w.csv")).context("tbill_13w.csv (run `q22 fetch-carry`)")?.lines().skip(1) {
        let (a, b) = l.split_once(',').context("bad T-bill row")?;
        if let Some(x) = bill.get_mut(ct::idx(a.parse()?)) {
            *x = b.parse::<f64>()? / 100.0;
        }
    }
    let mut last = 0.0;
    bill.iter_mut().for_each(|x| if x.is_finite() { last = *x } else { *x = last });
    let (from, to) = (ct::idx(d(2021, 6, 30)), ct::idx(d(2026, 7, 14)));
    let mut wins: Vec<(String, NaiveDate, NaiveDate)> = vec![("2021-07–2022".into(), d(2021, 7, 1), d(2022, 12, 31)), ("2023–2026".into(), d(2023, 1, 1), d(2026, 7, 14)), ("2023–2024".into(), d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026".into(), d(2025, 1, 1), d(2026, 7, 14))];
    wins.extend((2021..=2026).map(|y| (y.to_string(), d(y, if y == 2021 { 7 } else { 1 }, 1), if y == 2026 { d(2026, 7, 14) } else { d(y, 12, 31) })));
    let mut o = String::new();
    let mut js = vec![];
    writeln!(o, "Addendum AM — the same perpetual on Binance and Bybit, sold where funding is high, bought where it is low; to 2026-07-14\n{} contracts; 20 places of 1/20 of the capital on each side; T-bills subtracted; dollars on {CAPITAL:.0} $", names.len())?;
    let mut summary = String::new();
    for cost in [0.00065, 0.001] {
        writeln!(o, "\n════ costs {:.3}% of every trade, {:.2}% per round trip ════", 100.0 * cost, 400.0 * cost)?;
        for window in [1, 3, 7] {
            for break_even in [false, true] {
                let (days, trades) = simulate(&pairs, &Rule { window, break_even, cost, places: 20 }, from, to);
                let label = format!("gap of {window} day{}, {}", if window > 1 { "s" } else { "" }, if break_even { "break-even" } else { "no break-even" });
                writeln!(o, "\n{label}")?;
                let (mut rows, mut pass) = (vec![], true);
                for (k, (name, a, b)) in wins.iter().enumerate() {
                    let v: Vec<&Day> = days.iter().filter(|x| (ct::idx(*a)..=ct::idx(*b)).contains(&x.t)).collect();
                    let excess: Vec<f64> = v.iter().map(|x| x.net() - bill[x.t] / 365.0).collect();
                    let (e, t) = mean_t(&excess);
                    let year = |f: &dyn Fn(&Day) -> f64| 36500.0 * v.iter().map(|x| f(x)).sum::<f64>() / v.len() as f64;
                    let (net, worst) = (year(&|x| x.net()), 100.0 * v.iter().map(|x| x.net()).fold(0.0, f64::min));
                    let w: Vec<&Trade> = trades.iter().filter(|p| (ct::idx(*a)..=ct::idx(*b)).contains(&p.to)).collect();
                    let r: Vec<f64> = w.iter().map(|p| 100.0 * (p.funding + p.price - 4.0 * cost)).collect();
                    let avg = |g: &dyn Fn(f64) -> bool| { let x: Vec<f64> = r.iter().copied().filter(|x| g(*x)).collect(); x.iter().sum::<f64>() / x.len().max(1) as f64 };
                    let (won, mean) = (100.0 * r.iter().filter(|x| **x > 0.0).count() as f64 / r.len().max(1) as f64, avg(&|_| true));
                    let (win, loss, held) = (avg(&|x| x > 0.0), avg(&|x| x <= 0.0), w.iter().map(|p| (p.to - p.from) as f64).sum::<f64>() / w.len().max(1) as f64);
                    let low = r.iter().copied().fold(0.0, f64::min);
                    writeln!(o, "   {name:<13} above T-bills {e:>+6.2}% a year (t {t:>+5.1}) | net {net:>+6.2}% = funding {:>+5.2} price {:>+5.2} costs −{:.2} | {:>5.0} $ a year | {:>4.1} pairs open, worst day {worst:.2}% | {:>5} trades of {held:.0} days: {won:.0}% win, average win {win:+.2}%, loss {loss:+.2}%, trade {mean:+.3}%, worst {low:+.1}%", year(&|x| x.funding), year(&|x| x.price), year(&|x| x.cost), net / 100.0 * CAPITAL, v.iter().map(|x| x.pairs as f64).sum::<f64>() / v.len() as f64, r.len())?;
                    if k == 1 {
                        pass &= t >= 3.0;
                    }
                    if k == 2 || k == 3 {
                        pass &= e > 0.0;
                    }
                    if k == 1 {
                        writeln!(summary, "   {:.3}% | {label:<30} | above T-bills {e:>+6.2}% a year (t {t:>+5.1}) | {won:.0}% win, win {win:+.2}%, loss {loss:+.2}%, average trade {mean:+.3}%", 100.0 * cost)?;
                    }
                    rows.push(json!({"window": name, "excess": e, "t": t, "net": net, "funding": year(&|x| x.funding), "price": year(&|x| x.price), "cost": year(&|x| x.cost), "trades": r.len(), "won": won, "win": win, "loss": loss, "trade": mean, "worst_trade": low, "worst_day": worst, "held": held}));
                }
                let count = |w: Why| trades.iter().filter(|p| p.why == w).count();
                writeln!(o, "   closed because: gap reversed {}, contract gone or without data {}, break-even {}, end {} | gate {}", count(Why::Reversed), count(Why::Gone), count(Why::BreakEven), count(Why::End), if pass { "PASS" } else { "FAIL" })?;
                let mut by: Vec<&Trade> = trades.iter().collect();
                by.sort_by(|a, b| (a.funding + a.price).total_cmp(&(b.funding + b.price)));
                let name = |p: &&Trade| format!("{} {}…{} funding {:+.1}% price {:+.1}%", names[p.who], ct::date(p.from), ct::date(p.to), 100.0 * p.funding, 100.0 * p.price);
                writeln!(o, "   three worst pairs: {}\n   three best: {}", by.iter().take(3).map(name).collect::<Vec<_>>().join("; "), by.iter().rev().take(3).map(name).collect::<Vec<_>>().join("; "))?;
                js.push(json!({"cost": cost, "window": window, "break_even": break_even, "pass": pass, "rows": rows, "daily": days.iter().map(|x| (x.net() * 1e9).round() / 1e9).collect::<Vec<_>>(), "first_day": ct::date(from).to_string()}));
            }
        }
    }
    writeln!(o, "\nSUMMARY 2023-01-01–2026-07-14\n{summary}\nGATE OF ADDENDUM AM (t ≥ 3.0 and both halves above T-bills, at 0.065%): {}", js.iter().take(6).map(|x| if x["pass"].as_bool().unwrap() { "PASS" } else { "FAIL" }).collect::<Vec<_>>().join(" "))?;
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
