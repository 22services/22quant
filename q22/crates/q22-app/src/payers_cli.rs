//! `q22 payers` (Addendum AV): nine pieces, each with somebody who pays, each asked to prove itself on the paper's sample and after it;
//! then the book of those that did, and what an evaluation of it is worth.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::macro_book::{load_px, load_wide, run, Class, Costs, Day, Financing, Risk, Source, World, AS_REGISTERED, COSTS};
use q22_research::payers::{asked, at_1610, book as together, hedgers, marks, season, shelter, value, Close, Funds};
use q22_research::phases::{correlation, newey_west_t};
use serde_json::{json, Value};

use crate::macro_cli::{account, deepest, load, mean, net, path, put, sharpe, show, stats, FIRM, POLICY, START, TABLE, YEAR};

const fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

const PIECES: [&str; 9] = ["SHARES", "GOLD", "NEWS", "REBALANCERS", "HEDGERS", "VALUE", "SHELTER", "SEASON", "COINS"];
const REBALANCERS: usize = 3;
const HEDGERS: usize = 4;
const SHELTER: usize = 6;
/// Last day of the paper's own sample (all days of COINS count, its second half is a check).
const PAPER: [(usize, NaiveDate, NaiveDate); 4] = [(3, day(1997, 9, 10), day(2023, 3, 17)), (4, day(2010, 6, 6), day(2020, 5, 1)), (5, day(1979, 1, 1), day(2011, 7, 31)), (7, day(1976, 7, 1), day(2011, 12, 31))];
/// Days that have minutes.
const FROM: NaiveDate = day(2010, 6, 7);
const TO: NaiveDate = day(2026, 7, 9);
/// One way, on the firm's US indices.
const CLOSE_COST: f64 = 0.5e-4;

fn part(v: &[Day], a: NaiveDate, b: NaiveDate) -> Vec<Day> {
    v.iter().copied().filter(|d| d.date >= a && d.date <= b).collect()
}

struct Pieces {
    monthly: [(usize, Vec<Option<Risk>>); 7],
    funds: Funds,
    es: Close,
    nq: Close,
}

impl Pieces {
    /// Every piece on every weekday, one unit of risk.
    fn days(&self, w: &World, c: &Costs) -> Vec<Vec<Day>> {
        let mut out = vec![vec![]; 9];
        for (k, want) in &self.monthly {
            out[*k] = run(w, want, c, |_, _, _, _| {});
        }
        out[REBALANCERS] = self.funds.paid(c, 0, None);
        out[HEDGERS] = hedgers(&self.es, &self.nq, CLOSE_COST * c.times, 0, false);
        out.iter().map(|v| {
            let first = v.first().map_or(TO, |d| d.date);
            together(&w.days.iter().copied().filter(|d| *d >= first).collect::<Vec<_>>(), &[v])
        }).collect()
    }
}

fn line(name: &str, v: &[Day]) -> Value {
    let (s, x) = (stats(v), net(v));
    let vol = (x.iter().map(|r| r * r).sum::<f64>() / x.len().max(1) as f64).sqrt();
    println!("   {name:<34} {:>+7.2} {:>7.2} {:>7.2} {:>8.1}% {:>9.1}% {:>6.2}", s["a_year"].as_f64().unwrap_or(0.0), s["sharpe"].as_f64().unwrap_or(0.0), s["t_phases"].as_f64().unwrap_or(0.0), s["deepest"].as_f64().unwrap_or(0.0), deepest(&x) * TABLE / vol, vol);
    let mut s = s;
    s["deepest_same_vol"] = json!(deepest(&x) * TABLE / vol);
    s
}
fn head(name: &str) {
    println!("\n   {name:<34} {:>7} {:>7} {:>7} {:>9} {:>10} {:>6}", "% a yr", "Sharpe", "t", "deepest", "same vol.", "vol");
}

/// Share of placebos at least as good, their middle and their best.
fn placebo(real: f64, mut fake: Vec<f64>) -> (f64, f64, f64, usize) {
    let p = (1 + fake.iter().filter(|x| **x >= real).count()) as f64 / (1 + fake.len()) as f64;
    fake.sort_by(f64::total_cmp);
    (p, fake[fake.len() / 2], fake[fake.len() - 1], fake.len())
}

pub fn book(data: &Path, minutes: &Path, out: &Path) -> Result<()> {
    let (w, es, nq) = std::thread::scope(|s| {
        let (a, b, c) = (s.spawn(|| load(data)), s.spawn(|| marks(&minutes.join("ES_c1_1m.csv"))), s.spawn(|| marks(&minutes.join("NQ_c1_1m.csv"))));
        (a.join().unwrap(), b.join().unwrap(), c.join().unwrap())
    });
    let (w, es, nq) = (w?, es?, nq?);
    let (px, fx) = (load_px(&data.join("px.csv"))?, load_wide(&data.join("fx.csv"))?);
    let y10 = load_wide(&data.join("y10.csv"))?.remove("yield").context("y10.csv: run `q22 fetch-macro`")?;
    let p = Pieces {
        monthly: [(0, asked(&w, Source::Paid, Class::Shares)), (1, asked(&w, Source::Paid, Class::Commodity)), (2, asked(&w, Source::Economic, Class::Currency)), (5, value(&w, &fx)), (6, shelter(&w)), (7, season(&w)), (8, asked(&w, Source::Price, Class::Coin))],
        funds: Funds::new(&px["SPX"], &y10, *y10.keys().next().context("no yield")?),
        es: Close::new(&es),
        nq: Close::new(&nq),
    };
    let all = p.days(&w, &COSTS);
    let mut report = json!({});
    let last = w.days[w.days.len() - 1];
    println!("Addendum AV: nine pieces, one unit of risk each, after costs; sized for 10% of volatility a year; data to {last}");

    // the code against the paper
    let v: Vec<f64> = p.funds.published().iter().filter(|x| x.0 >= day(1997, 9, 10) && x.0 <= day(2023, 3, 17)).map(|x| x.1).collect();
    let quiet: Vec<f64> = p.funds.published().iter().filter(|x| x.0 >= day(1997, 9, 10) && x.0 <= day(2023, 3, 17) && !(x.0 >= day(2008, 9, 1) && x.0 <= day(2009, 3, 31)) && (x.0.year(), x.0.month()) != (2020, 3)).map(|x| x.1).collect();
    let (m, sd) = (mean(&v), (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64 - mean(&v).powi(2)).sqrt());
    let skew = v.iter().map(|x| ((x - m) / sd).powi(3)).sum::<f64>() / v.len() as f64;
    let sr = |v: &[f64]| sharpe(v) / YEAR.sqrt() * 252f64.sqrt();
    println!("\nREBALANCERS as published (shares against bonds, no costs), 10 Sep 1997 - 17 Mar 2023, {} days; the paper in brackets", v.len());
    println!("   {:+.2}% a year (10.20), volatility {:.2}% (9.17), Sharpe {:.2} (1.11), skewness {:.2} (5.23), without the two crises {:.2} (0.90)", 25_200.0 * m, 100.0 * sd * 252f64.sqrt(), sr(&v), skew, sr(&quiet));
    let copy = (sr(&v) - 1.11).abs() <= 0.15;
    report["published"] = json!({"days": v.len(), "a_year": 25_200.0 * m, "vol": 100.0 * sd * 252f64.sqrt(), "sharpe": sr(&v), "skew": skew, "without_crises": sr(&quiet), "ok": copy});

    // first test
    let mut pass = [true, true, true, false, false, false, false, false, false];
    head("on the paper's sample");
    let mut first = vec![];
    for (k, a, b) in PAPER {
        first.push((k, line(PIECES[k], &part(&all[k], a, b))));
    }
    first.push((8, line("COINS, all days", &all[8])));
    head("after it");
    for (k, a) in &mut first {
        let from = PAPER.iter().find(|x| x.0 == *k).map_or(day(2019, 1, 1), |x| x.2.succ_opt().unwrap());
        let b = line(PIECES[*k], &part(&all[*k], from, last));
        pass[*k] = a["t_phases"].as_f64().unwrap() >= 2.0 && b["a_year"].as_f64().unwrap() > 0.0 && (*k != REBALANCERS || copy);
        report["first_test"][PIECES[*k]] = json!({"paper": a, "after": b, "pass": pass[*k]});
    }
    let worst = |a: NaiveDate, b: NaiveDate| -> (usize, f64, f64) {
        let shares: BTreeMap<NaiveDate, f64> = part(&all[0], a, b).iter().map(|d| (d.date, d.net)).collect();
        let mut x: Vec<(f64, f64)> = part(&all[SHELTER], a, b).iter().filter_map(|d| Some((*shares.get(&d.date)?, d.net))).collect();
        x.sort_by(|p, q| p.0.total_cmp(&q.0));
        let n = x.len() / 20;
        (n, mean(&x[..n].iter().map(|x| x.0).collect::<Vec<_>>()), mean(&x[..n].iter().map(|x| x.1).collect::<Vec<_>>()))
    };
    let (a, b) = (worst(day(1993, 1, 1), day(2008, 12, 31)), worst(day(2009, 1, 1), last));
    println!("\n   SHELTER on the 5% worst days of SHARES, in units of risk: {:+.2} in 1993-2008 ({} days, SHARES {:+.2}); {:+.2} since 2009 ({} days, SHARES {:+.2})", a.2, a.0, a.1, b.2, b.0, b.1);
    head("fifty years");
    let whole: Vec<Value> = (0..9).map(|k| line(PIECES[k], &part(&all[k], START, last))).collect();
    pass[SHELTER] = a.2 > 0.0 && b.2 > 0.0 && whole[SHELTER]["a_year"].as_f64().unwrap() >= 0.0;
    report["first_test"]["SHELTER"] = json!({"paper": [a.0 as f64, a.1, a.2], "after": [b.0 as f64, b.1, b.2], "whole": whole[SHELTER], "pass": pass[SHELTER]});
    report["whole"] = json!(PIECES.iter().zip(&whole).map(|(n, s)| json!([n, s])).collect::<Vec<_>>());
    println!("\n   Sharpe by period        {}", PERIODS.map(|d| format!("{}-{:02}", d.0, d.1 % 100)).join("  "));
    for k in 0..9 {
        println!("   {:<20} {}", PIECES[k], PERIODS.map(|(a, b)| { let x = part(&all[k], day(a, 1, 1), day(b, 12, 31)); if x.len() < 200 { "      -".into() } else { format!("{:>+7.2}", sharpe(&net(&x))) } }).join("  "));
    }
    println!("\nFirst test: {}", (0..9).map(|k| format!("{} {}", PIECES[k], if pass[k] { "in" } else { "OUT" })).collect::<Vec<_>>().join(", "));

    // second test
    let of = |v: &[Vec<Day>], keep: &dyn Fn(usize) -> bool, a: NaiveDate, b: NaiveDate| -> Vec<Day> {
        let days: Vec<NaiveDate> = w.days.iter().copied().filter(|d| *d >= a && *d <= b).collect();
        together(&days, &(0..9).filter(|&k| keep(k)).map(|k| v[k].as_slice()).collect::<Vec<_>>())
    };
    let in_book = |k: usize| pass[k];
    let main = of(&all, &in_book, FROM, TO);
    let paid = part(&path(&w, &AS_REGISTERED, [true, false, false], &COSTS), FROM, TO);
    let three = part(&path(&w, &AS_REGISTERED, [true; 3], &COSTS), FROM, TO);
    head("June 2010 - 9 July 2026");
    report["book"]["book"] = line("THE BOOK", &main);
    report["book"]["paid"] = line("PAID alone (AU)", &paid);
    report["book"]["au"] = line("all three of AU", &three);
    report["book"]["nine"] = line("all nine pieces", &of(&all, &|_| true, FROM, TO));
    for k in 0..9 {
        report["pieces_2010_2026"][PIECES[k]] = line(&format!("  {}{}", PIECES[k], if pass[k] { "" } else { " (not in)" }), &part(&all[k], FROM, TO));
    }
    for k in (0..9).filter(|&k| pass[k]) {
        report["without"][PIECES[k]] = line(&format!("the book without {}", PIECES[k]), &of(&all, &|j| pass[j] && j != k, FROM, TO));
    }
    let x3 = p.days(&w, &Costs { times: 3.0, financing: Financing::Free });
    let free = p.days(&w, &Costs { times: 0.0, financing: Financing::Free });
    let fair = p.days(&w, &Costs { times: 1.0, financing: Financing::Fair });
    let dealer = p.days(&w, &Costs { times: 1.0, financing: Financing::Dealer(0.03) });
    head("variants of the book");
    for (n, v) in [("no costs", &free), ("costs x3", &x3), ("financed as a future", &fair), ("dealer's margin of 3% a year", &dealer)] {
        report["variants"][n] = line(n, &of(v, &in_book, FROM, TO));
    }
    report["variants"]["1997-2026 without HEDGERS"] = line("1997-2026 without HEDGERS", &of(&all, &|k| pass[k] && k != HEDGERS, day(1997, 9, 10), last));
    head("variants of the pieces");
    let mut signs = all.clone();
    signs[HEDGERS] = hedgers(&p.es, &p.nq, CLOSE_COST, 0, true);
    report["variants"]["HEDGERS, side only"] = line("HEDGERS, side only", &part(&signs[HEDGERS], FROM, TO));
    report["variants"]["HEDGERS, S&P 500"] = line("HEDGERS, S&P 500", &hedgers(&p.es, &p.es, CLOSE_COST, 0, false));
    report["variants"]["HEDGERS, Nasdaq 100"] = line("HEDGERS, Nasdaq 100", &hedgers(&p.nq, &p.nq, CLOSE_COST, 0, false));
    report["variants"]["HEDGERS, no costs"] = line("HEDGERS, no costs", &hedgers(&p.es, &p.nq, 0.0, 0, false));
    report["variants"]["HEDGERS, costs x3"] = line("HEDGERS, costs x3", &hedgers(&p.es, &p.nq, 3.0 * CLOSE_COST, 0, false));
    report["variants"]["REBALANCERS, at 16:00"] = line("REBALANCERS, index at the close", &part(&all[REBALANCERS], FROM, TO));
    report["variants"]["REBALANCERS, at 16:10"] = line("REBALANCERS, ES at 16:10", &part(&p.funds.paid(&COSTS, 0, Some(&at_1610(&es))), FROM, TO));
    report["variants"]["REBALANCERS, 1971-1997"] = line("REBALANCERS, 1971 - Sep 1997", &part(&all[REBALANCERS], day(1971, 1, 1), day(1997, 9, 9)));
    report["variants"]["REBALANCERS, costs x3"] = line("REBALANCERS, costs x3", &part(&x3[REBALANCERS], FROM, TO));

    println!("\n   daily correlations, June 2010 - July 2026\n   {:<14}{}", "", PIECES.map(|n| format!("{:>8.7}", n)).join(""));
    let here: Vec<Vec<Day>> = (0..9).map(|k| of(&all, &|j| j == k, FROM, TO)).collect();
    let cor: Vec<Vec<f64>> = (0..9).map(|a| (0..9).map(|b| correlation(&here[a].iter().zip(&here[b]).filter(|(x, y)| x.net != 0.0 && y.net != 0.0).map(|(x, y)| (x.net, y.net)).collect::<Vec<_>>())).collect()).collect();
    for a in 0..9 {
        println!("   {:<14}{}", PIECES[a], (0..9).map(|b| if b < a { format!("{:>+8.2}", cor[a][b]) } else { String::new() }).collect::<Vec<_>>().join(""));
    }
    report["correlations"] = json!(cor);
    let year = |v: &[Day], y: i32| v.iter().filter(|d| d.date.year() == y).map(|d| d.net).sum::<f64>() * TABLE;
    println!("\n   year   THE BOOK   PAID   {}", (0..9).filter(|&k| pass[k]).map(|k| format!("{:>8.7}", PIECES[k])).collect::<Vec<_>>().join(""));
    let mut years = vec![];
    for y in 2010..=2026 {
        let own: Vec<f64> = (0..9).map(|k| year(&here[k], y)).collect();
        println!("   {y}   {:>+7.1}% {:>+6.1}%  {}", year(&main, y), year(&paid, y), (0..9).filter(|&k| pass[k]).map(|k| format!("{:>+8.1}", own[k])).collect::<Vec<_>>().join(""));
        years.push(json!([y, year(&main, y), year(&paid, y), own]));
    }
    report["years"] = json!(years);
    let mut low: Vec<&Day> = main.iter().collect();
    low.sort_by(|a, b| a.net.total_cmp(&b.net));
    println!("   worst days, in usual days: {}", low[..8].iter().map(|d| format!("{} {:+.1}", d.date, d.net)).collect::<Vec<_>>().join(", "));

    // placebo: the signal of other days, by whole weeks, a year or more away
    let (f, e, q) = (p.funds.within(FROM, TO), p.es.within(FROM, TO), p.nq.within(FROM, TO));
    let shifts = |n: usize| (252..n.saturating_sub(252)).step_by(5).collect::<Vec<_>>();
    let sh = |v: &[Day]| sharpe(&net(v));
    let r = placebo(sh(&f.paid(&COSTS, 0, None)), shifts(f.days.len()).iter().map(|&s| sh(&f.paid(&COSTS, s, None))).collect());
    let h = placebo(sh(&hedgers(&e, &q, CLOSE_COST, 0, false)), shifts(e.days.len()).iter().map(|&s| sh(&hedgers(&e, &q, CLOSE_COST, s, false))).collect());
    let l = p.funds.within(day(1997, 9, 10), last);
    let long = placebo(sh(&l.paid(&COSTS, 0, None)), shifts(l.days.len()).iter().map(|&s| sh(&l.paid(&COSTS, s, None))).collect());
    println!("\n   placebo, the signal of other days: REBALANCERS p = {:.4} (middle Sharpe {:+.2}, best {:+.2}, {} shifts); HEDGERS p = {:.4} ({:+.2}, {:+.2}, {}); REBALANCERS 1997-2026 p = {:.4} ({:+.2}, {:+.2}, {})", r.0, r.1, r.2, r.3, h.0, h.1, h.2, h.3, long.0, long.1, long.2, long.3);
    report["placebo"] = json!({"REBALANCERS": [r.0, r.1, r.2, r.3 as f64], "HEDGERS": [h.0, h.1, h.2, h.3 as f64], "REBALANCERS 1997-2026": [long.0, long.1, long.2, long.3 as f64]});

    // the account
    println!("\n{}: fee {:.0} $, followed for two years; risk {:.2}% a day, less when under {:.0}% is left, out for the day at -{:.0}%", FIRM.name, FIRM.fee, 100.0 * POLICY.risk, 100.0 * POLICY.full_at, 100.0 * POLICY.stop);
    println!("   {:<44} {:>6} {:>8} {:>8} {:>8} {:>11}", "", "funded", "paid", "lost", "weekdays", "EV");
    let mut acc = |name: &str, v: &[Day], less: f64| -> [f64; 2] {
        let (r, b) = account(v, less, &FIRM, &POLICY);
        show(&format!("{name}, days as they came"), &r);
        show(&format!("{name}, quarters at random"), &b);
        report["account"][name] = json!({"rolling": put(&r), "bootstrap": put(&b)});
        [r.ev, b.ev]
    };
    let tripled = of(&x3, &in_book, FROM, TO);
    let a = acc("the book", &main, 0.0);
    let a0 = acc("without its average", &main, mean(&net(&main)));
    let b = acc("costs x3", &tripled, 0.0);
    let b0 = acc("costs x3, without its average", &tripled, mean(&net(&tripled)));
    let c = acc("PAID alone", &paid, 0.0);
    acc("dealer's margin of 3% a year", &of(&dealer, &in_book, FROM, TO), 0.0);
    acc("the book, 2020-26", &part(&main, day(2020, 1, 1), TO), 0.0);
    acc("PAID alone, 2020-26", &part(&paid, day(2020, 1, 1), TO), 0.0);
    acc("1997-2026 without HEDGERS", &of(&all, &|k| pass[k] && k != HEDGERS, day(1997, 9, 10), last), 0.0);

    // gates
    let (x, y) = (net(&main), net(&paid));
    let worst_year = |v: &[Day]| (2010..=2026).map(|k| year(v, k)).fold(f64::INFINITY, f64::min);
    let gates = [
        newey_west_t(&x, 90) >= 3.0,
        sharpe(&x) > sharpe(&y) && deepest(&x) < deepest(&y),
        worst_year(&main) > worst_year(&paid),
        (!pass[REBALANCERS] || r.0 <= 0.01) && (!pass[HEDGERS] || h.0 <= 0.01),
        (0..2).all(|i| a[i] > 0.0 && a[i] > a0[i] && a[i] > c[i] && b[i] > 0.0 && b[i] > b0[i]),
    ];
    println!("\nSecond test: 1 t >= 3 {}; 2 better and calmer than PAID {}; 3 better worst year {}; 4 placebos {}; 5 the account {}", ok(gates[0]), ok(gates[1]), ok(gates[2]), ok(gates[3]), ok(gates[4]));
    report["gates"] = json!(gates);
    report["pass"] = json!(PIECES.iter().zip(pass).collect::<BTreeMap<_, _>>());
    report["days"] = json!(main.iter().enumerate().map(|(i, d)| json!([d.date, d.net, paid.get(i).map(|x| x.net), here.iter().map(|v| v[i].net).collect::<Vec<_>>(), d.cost, d.gross, d.turn])).collect::<Vec<_>>());
    report["since_1976"] = json!((0..9).map(|k| part(&all[k], START, last).iter().map(|d| json!([d.date, d.net])).collect::<Vec<_>>()).collect::<Vec<_>>());
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(out, serde_json::to_string(&report)?)?;
    println!("\n✓ {}", out.display());
    Ok(())
}

const PERIODS: [(i32, i32); 7] = [(1976, 1979), (1980, 1989), (1990, 1999), (2000, 2009), (2010, 2019), (2020, 2026), (2023, 2026)];

fn ok(x: bool) -> &'static str {
    if x {
        "PASS"
    } else {
        "FAIL"
    }
}
