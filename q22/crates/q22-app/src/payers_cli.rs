//! `q22 payers` (Addendum AV): nine pieces, each with somebody who pays, each asked to prove itself on the paper's sample and after it;
//! then the book of those that did, and what an evaluation of it is worth.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::evaluation::{Policy, Summary};
use q22_research::macro_book::{load_px, load_wide, month, run, since_first, Class, Costs, Day, Financing, Prices, Risk, Source, World, AS_REGISTERED, COSTS, MARKETS, N};
use q22_research::payers::{asked, asked_at, at_1610, book as together, hedgers, marks, netted, season, shelter, value, Close, Funds, Marks};
use q22_research::phases::{correlation, newey_west_t};
use serde_json::{json, Value};

use crate::macro_cli::{account, account_often, deepest, load, mean, net, path, put, sharpe, show, stats, FIRM, POLICY, START, TABLE, YEAR};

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

fn read(data: &Path, minutes: &Path) -> Result<(World, Pieces, BTreeMap<NaiveDate, Marks>)> {
    let (w, es, nq) = std::thread::scope(|s| {
        let (a, b, c) = (s.spawn(|| load(data)), s.spawn(|| marks(&minutes.join("ES_c1_1m.csv"))), s.spawn(|| marks(&minutes.join("NQ_c1_1m.csv"))));
        (a.join().unwrap(), b.join().unwrap(), c.join().unwrap())
    });
    let (w, es, nq) = (w?, es?, nq?);
    let (px, fx) = (load_px(&data.join("px.csv"))?, load_wide(&data.join("fx.csv"))?);
    let y10 = load_wide(&data.join("y10.csv"))?.remove("yield").context("y10.csv: run `q22 fetch-macro`")?;
    let p = Pieces {
        monthly: [(0, asked(&w, Source::Paid, Class::Shares)), (1, asked(&w, Source::Paid, Class::Commodity)), (2, asked(&w, Source::Economic, Class::Currency)), (5, value(&w, &fx)), (6, shelter(&w)), (7, season(&w)), (8, asked(&w, Source::Price, Class::Coin))],
        funds: Funds::new(&px["SPX"], &y10, *y10.keys().next().context("no yield")?).financed(|d| w.eco.short_rate(0, month(d))),
        es: Close::new(&es),
        nq: Close::new(&nq),
    };
    Ok((w, p, es))
}

pub fn book(data: &Path, minutes: &Path, out: &Path) -> Result<()> {
    let (w, p, es) = read(data, minutes)?;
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

/// `q22 payers-why`, after the result: the same pieces with and without the interest a dealer would charge, the book without the piece
/// that needs a free swap most, an edge cut in half, and the size of what is held.
pub fn why(data: &Path, minutes: &Path) -> Result<()> {
    let (w, p, _) = read(data, minutes)?;
    let c = |financing| Costs { times: 1.0, financing };
    let ways = [("free", c(Financing::Free)), ("as a future", c(Financing::Fair)), ("fair + 1%", c(Financing::Dealer(0.01))), ("fair + 3%", c(Financing::Dealer(0.03)))];
    let v: Vec<Vec<Vec<Day>>> = ways.iter().map(|x| p.days(&w, &x.1)).collect();
    println!("Sharpe by who finances the position, June 2010 - 9 July 2026, then July 1976 - 2026\n   {:<14}{}   |{}", "", ways.each_ref().map(|x| format!("{:>13}", x.0)).join(""), ways.each_ref().map(|x| format!("{:>13}", x.0)).join(""));
    let last = w.days[w.days.len() - 1];
    for k in [0, 1, 2, 5, 6, 8] {
        let f = |a, b| (0..4).map(|j| format!("{:>+13.2}", sharpe(&net(&part(&v[j][k], a, b))))).collect::<Vec<_>>().join("");
        println!("   {:<14}{}   |{}", PIECES[k], f(FROM, TO), f(START, last));
    }
    let books: [(&str, &[usize]); 4] = [("the six", &[0, 1, 2, 5, 6, 8]), ("no SHELTER", &[0, 1, 2, 5, 8]), ("no COINS", &[0, 1, 2, 5, 6]), ("neither", &[0, 1, 2, 5])];
    let of = |v: &[Vec<Day>], keep: &[usize], a: NaiveDate, b: NaiveDate| together(&w.days.iter().copied().filter(|d| *d >= a && *d <= b).collect::<Vec<_>>(), &keep.iter().map(|&k| v[k].as_slice()).collect::<Vec<_>>());
    for (n, keep) in books {
        println!("   {n:<14}{}   |{}", (0..4).map(|j| format!("{:>+13.2}", sharpe(&net(&of(&v[j], keep, FROM, TO))))).collect::<Vec<_>>().join(""), (0..4).map(|j| format!("{:>+13.2}", sharpe(&net(&of(&v[j], keep, day(1997, 9, 10), last))))).collect::<Vec<_>>().join(""));
    }
    println!("   (books: June 2010 - July 2026, then September 1997 - 2026)");
    head("books");
    for (n, keep) in books {
        line(&format!("{n}, 2010-26"), &of(&v[0], keep, FROM, TO));
        line(&format!("{n}, 1997-2026"), &of(&v[0], keep, day(1997, 9, 10), last));
        line(&format!("{n}, 2020-26"), &of(&v[0], keep, day(2020, 1, 1), TO));
    }
    let paid = part(&path(&w, &AS_REGISTERED, [true, false, false], &COSTS), START, last);
    line("PAID alone, 1997-2026", &part(&paid, day(1997, 9, 10), last));
    line("PAID alone, 1976-2026", &paid);
    println!("\n   {:<44} {:>6} {:>8} {:>8} {:>8} {:>11}", "the account, June 2010 - July 2026", "funded", "paid", "lost", "weekdays", "EV");
    for (n, keep) in &books[..2] {
        for (what, j, cut) in [("", 0, 0.0), (", edge cut in half", 0, 0.5), (", edge cut by three quarters", 0, 0.75), (", as a future", 1, 0.0), (", fair + 1%", 2, 0.0), (", fair + 1%, edge in half", 2, 0.5)] {
            let d = of(&v[j], keep, FROM, TO);
            let (r, b) = account(&d, cut * mean(&net(&of(&v[0], keep, FROM, TO))), &FIRM, &POLICY);
            show(&format!("{n}{what}, as they came"), &r);
            show(&format!("{n}{what}, quarters at random"), &b);
        }
    }
    // what is held: the pieces added together, in $ on an account of 100,000 $ at full risk
    let k = POLICY.risk * FIRM.size;
    println!("\nheld on {:.0} $ at {:.2}% a day, month ends of June 2010 - June 2026, by class: middle and largest, in thousands of $", FIRM.size, 100.0 * POLICY.risk);
    for (n, keep) in &books[..2] {
        let scale = k / (keep.len() as f64).sqrt() / 1000.0;
        let mut rows: Vec<[f64; 6]> = vec![];
        for e in (0..w.ends.len()).filter(|&e| w.days[w.ends[e].1] >= FROM && w.days[w.ends[e].1] <= TO) {
            let mut a = [0.0; N];
            for (_, want) in p.monthly.iter().filter(|m| keep.contains(&m.0)) {
                if let Some(x) = &want[e] {
                    (0..N).for_each(|i| a[i] += scale * x[i]);
                }
            }
            let money: Vec<f64> = (0..N).map(|i| if a[i] == 0.0 { 0.0 } else { a[i] / w.vol[i][w.ends[e].1] }).collect();
            let of = |c: Class| (0..N).filter(move |&i| MARKETS[i].class == c);
            let fx: Vec<f64> = of(Class::Currency).map(|i| money[i]).collect();
            // margin: 1:20 shares, 1:100 currencies, 1:40 metals, 1:5 coins
            let margin = (0..N).map(|i| money[i].abs() / match MARKETS[i].class { Class::Shares => 20.0, Class::Currency => 100.0, Class::Commodity => 40.0, Class::Coin => 5.0 }).sum::<f64>();
            rows.push([of(Class::Shares).map(|i| money[i]).sum(), of(Class::Commodity).map(|i| money[i]).sum(), fx.iter().map(|x| x.abs()).sum(), fx.iter().sum::<f64>().abs(), of(Class::Coin).map(|i| money[i].abs()).sum(), margin]);
        }
        let q = |c: usize, x: f64| { let mut y: Vec<f64> = rows.iter().map(|r| r[c]).collect(); y.sort_by(f64::total_cmp); y[(x * (y.len() - 1) as f64) as usize] };
        println!("   {n:<12} {}", ["shares", "gold", "currencies, sum", "currencies, net against the dollar", "coins", "margin"].iter().enumerate().map(|(c, s)| format!("{s} {:.0} / {:.0}", q(c, 0.5), q(c, 1.0))).collect::<Vec<_>>().join("; "));
    }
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

/// Share of the stretches of `n` weekdays that end above zero.
fn above(v: &[Day], n: usize) -> f64 {
    let x = net(v);
    let k = x.len() + 1 - n.min(x.len());
    (0..k).filter(|&i| x[i..i + n.min(x.len())].iter().sum::<f64>() > 0.0).count() as f64 / k as f64
}

/// `q22 puzzle` (Addendum AW): the same pieces with the interest fairly charged; the book of those that stand, traded as one.
pub fn puzzle(data: &Path, minutes: &Path, out: &Path) -> Result<()> {
    let (w, p, _) = read(data, minutes)?;
    let cost = |times, financing| Costs { times, financing };
    let (free, fair) = (cost(1.0, Financing::Free), cost(1.0, Financing::Fair));
    let last = w.days[w.days.len() - 1];
    let all = p.days(&w, &fair);
    let mut report = json!({});
    println!("Addendum AW: every piece financed as a future, one unit of risk each, after costs; sized for 10% of volatility a year; data to {last}");

    // first test
    let mut pass = [false; 9];
    let up = |v: &Value| v["a_year"].as_f64().unwrap() > 0.0;
    head("on the paper's sample");
    let mut first = vec![];
    for (k, a, b) in PAPER {
        first.push((k, line(PIECES[k], &part(&all[k], a, b))));
    }
    first.push((8, line("COINS, all days", &all[8])));
    head("after it");
    for (k, a) in &first {
        let from = PAPER.iter().find(|x| x.0 == *k).map_or(day(2019, 1, 1), |x| x.2.succ_opt().unwrap());
        let b = line(PIECES[*k], &part(&all[*k], from, last));
        // REBALANCERS: my copy of the published version is not the paper's (Addendum AV)
        pass[*k] = a["t_phases"].as_f64().unwrap() >= 2.0 && up(&b) && *k != REBALANCERS;
        report["first_test"][PIECES[*k]] = json!({"first": a, "after": b, "pass": pass[*k]});
    }
    head("above zero twice");
    for (k, a, b) in [(0, START, last), (1, START, last), (2, START, last), (SHELTER, day(1993, 1, 1), day(2008, 12, 31))] {
        let from = if k == SHELTER { day(2009, 1, 1) } else { day(2010, 1, 1) };
        let (x, y) = (line(&format!("{} {}-{}", PIECES[k], a.year(), b.year()), &part(&all[k], a, b)), line(&format!("{} {}-{}", PIECES[k], from.year(), last.year()), &part(&all[k], from, last)));
        pass[k] = up(&x) && up(&y);
        report["first_test"][PIECES[k]] = json!({"first": x, "after": y, "pass": pass[k]});
    }
    println!("\nFirst test: {}", (0..9).map(|k| format!("{} {}", PIECES[k], if pass[k] { "in" } else { "OUT" })).collect::<Vec<_>>().join(", "));
    anyhow::ensure!(!pass[REBALANCERS] && !pass[HEDGERS], "a daily piece passed: the netted book has to be written for it");

    // the book, traded as one
    let monthly = |k: usize| p.monthly.iter().find(|m| m.0 == k).map(|m| m.1.as_slice()).unwrap();
    let ins: Vec<usize> = (0..9).filter(|&k| pass[k]).collect();
    let want = |keep: &[usize]| netted(&keep.iter().map(|&k| monthly(k)).collect::<Vec<_>>());
    let trade = |keep: &[usize], c: &Costs, a, b| part(&run(&w, &want(keep), c, |_, _, _, _| {}), a, b);
    let paid = |c: &Costs, a, b| part(&path(&w, &AS_REGISTERED, [true, false, false], c), a, b);
    let mut gates = [true; 5];
    println!("\n{}: fee {:.0} $, followed for two years; risk {:.2}% a day, less when under {:.0}% is left, out for the day at -{:.0}%", FIRM.name, FIRM.fee, 100.0 * POLICY.risk, 100.0 * POLICY.full_at, 100.0 * POLICY.stop);
    let mut acc = |name: &str, v: &[Day], less: f64| -> [f64; 2] {
        let (r, b) = account(v, less, &FIRM, &POLICY);
        show(&format!("{name}, as they came"), &r);
        show(&format!("{name}, quarters at random"), &b);
        report["account"][name] = json!({"rolling": put(&r), "bootstrap": put(&b)});
        [r.ev, b.ev]
    };
    let mut lines = json!({});
    for (name, c) in [("free swap", &free), ("financed", &fair)] {
        let (m, q) = (trade(&ins, c, FROM, TO), paid(c, FROM, TO));
        head(&format!("June 2010 - 9 July 2026, {name}"));
        lines[name]["book"] = line("THE BOOK", &m);
        lines[name]["paid"] = line("PAID alone", &q);
        for &k in &ins {
            let rest: Vec<usize> = ins.iter().copied().filter(|&j| j != k).collect();
            lines[name][format!("without {}", PIECES[k])] = line(&format!("without {}", PIECES[k]), &trade(&rest, c, FROM, TO));
        }
        lines[name]["from 1997"] = line("the book, 1997-2026", &trade(&ins, c, day(1997, 9, 10), last));
        lines[name]["PAID from 1997"] = line("PAID alone, 1997-2026", &paid(c, day(1997, 9, 10), last));
        lines[name]["from 1976"] = line("the book, 1976-2026", &trade(&ins, c, START, last));
        lines[name]["2020-26"] = line("the book, 2020-26", &trade(&ins, c, day(2020, 1, 1), TO));
        lines[name]["PAID 2020-26"] = line("PAID alone, 2020-26", &paid(c, day(2020, 1, 1), TO));
        let (x, y) = (net(&m), net(&q));
        let worst = |v: &[Day]| (2010..=2026).map(|k| v.iter().filter(|d| d.date.year() == k).map(|d| d.net).sum::<f64>()).fold(f64::INFINITY, f64::min) * TABLE;
        println!("   worst calendar year: {:+.1}% against {:+.1}%", worst(&m), worst(&q));
        lines[name]["worst_year"] = json!([worst(&m), worst(&q)]);
        println!("\n   {:<44} {:>6} {:>8} {:>8} {:>8} {:>11}", format!("the account, {name}"), "funded", "paid", "lost", "weekdays", "EV");
        let a = acc(&format!("the book, {name}"), &m, 0.0);
        let a0 = acc(&format!("without its average, {name}"), &m, mean(&x));
        let b = acc(&format!("PAID alone, {name}"), &q, 0.0);
        let half = acc(&format!("half of the edge, {name}"), &m, mean(&x) / 2.0);
        acc(&format!("a quarter of the edge, {name}"), &m, 0.75 * mean(&x));
        acc(&format!("the book 2020-26, {name}"), &trade(&ins, c, day(2020, 1, 1), TO), 0.0);
        acc(&format!("the book 1997-2026, {name}"), &trade(&ins, c, day(1997, 9, 10), last), 0.0);
        let x3 = acc(&format!("costs x3, {name}"), &trade(&ins, &cost(3.0, c.financing), FROM, TO), 0.0);
        gates[0] &= newey_west_t(&x, 90) >= 3.0;
        gates[1] &= sharpe(&x) > sharpe(&y) && deepest(&x) < deepest(&y);
        gates[2] &= worst(&m) > worst(&q);
        gates[3] &= (0..2).all(|i| a[i] > 0.0 && a[i] > a0[i] && a[i] > b[i]);
        gates[4] &= (0..2).all(|i| x3[i] > 0.0 && half[i] > 0.0);
    }
    println!();
    let one = trade(&ins, &cost(1.0, Financing::Dealer(0.01)), FROM, TO);
    lines["a dealer who takes 1%"] = line("a dealer who takes 1% a year", &one);
    lines["a dealer who takes 3%"] = line("a dealer who takes 3% a year", &trade(&ins, &cost(1.0, Financing::Dealer(0.03)), FROM, TO));
    let d = acc("a dealer who takes 1%", &one, 0.0);
    acc("a dealer who takes 3%", &trade(&ins, &cost(1.0, Financing::Dealer(0.03)), FROM, TO), 0.0);
    gates[4] &= d.iter().all(|x| *x > 0.0);
    report["books"] = lines;

    // odds, and who holds when shares fall
    let (m, whole) = (trade(&ins, &free, FROM, TO), trade(&ins, &free, day(1997, 9, 10), last));
    println!("\n   chance to be above zero after     1 day   1 month   3 months   6 months   1 year   2 years");
    for (n, v) in [("the book, 2010-26", &m), ("the book, 1997-2026", &whole)] {
        let o = [1, 22, 65, 130, 260, 520].map(|k| above(v, k));
        println!("   {n:<28} {}", o.map(|x| format!("{:>8.0}%", 100.0 * x)).join(" "));
        report["odds"][n] = json!(o);
    }
    let own = p.days(&w, &free);
    let months = |v: &[Day]| -> BTreeMap<usize, f64> { let mut o = BTreeMap::new(); part(v, FROM, TO).iter().for_each(|d| *o.entry(month(d.date)).or_insert(0.0) += d.net * TABLE); o };
    let by: Vec<BTreeMap<usize, f64>> = ins.iter().map(|&k| months(&own[k])).collect();
    let total = months(&m);
    let mut order: Vec<usize> = by[0].keys().copied().collect();
    order.sort_by(|a, b| by[0][a].total_cmp(&by[0][b]));
    println!("\n   average month, in %, by how SHARES did (fifths of {} months)\n   {:<14}{}  THE BOOK", order.len(), "", ins.iter().map(|&k| format!("{:>9}", PIECES[k])).collect::<Vec<_>>().join(""));
    report["by_shares"] = json!([null, null, null, null, null]);
    for f in 0..5 {
        let s = &order[f * order.len() / 5..(f + 1) * order.len() / 5];
        let avg = |x: &BTreeMap<usize, f64>| s.iter().filter_map(|k| x.get(k)).sum::<f64>() / s.len() as f64;
        println!("   {:<14}{} {:>+9.2}", ["worst fifth", "second", "third", "fourth", "best fifth"][f], by.iter().map(|x| format!("{:>+9.2}", avg(x))).collect::<Vec<_>>().join(""), avg(&total));
        report["by_shares"][f] = json!([by.iter().map(avg).collect::<Vec<_>>(), avg(&total)]);
    }

    // placebo: NEWS and COINS with the answers of another month
    let ends: Vec<usize> = (0..w.ends.len()).filter(|&e| w.days[w.ends[e].1] >= day(2010, 5, 1) && w.days[w.ends[e].1] <= TO).collect();
    let coin = monthly(8);
    let coins: Vec<usize> = ends.iter().copied().filter(|&e| coin[e].is_some()).collect();
    let turn = |v: &[usize], s: usize| -> BTreeMap<usize, usize> { (0..v.len()).map(|i| (v[i], v[(i + v.len() - s) % v.len()])).collect() };
    let still: Vec<usize> = ins.iter().copied().filter(|k| ![2, 8].contains(k)).collect();
    let fakes: Vec<f64> = std::thread::scope(|sc| {
        let shifts: Vec<usize> = (12..ends.len() - 12).collect();
        let h: Vec<_> = shifts.chunks(shifts.len().div_ceil(4)).map(|c| {
            let (w, ends, coins, still, fair, monthly, turn) = (&w, &ends, &coins, &still, &fair, &monthly, &turn);
            let c = c.to_vec();
            sc.spawn(move || c.into_iter().map(|s| {
                let (a, b) = (turn(ends, s), turn(coins, 12 + (s - 12) % (coins.len() - 24)));
                let (x, y) = (asked_at(w, Source::Economic, Class::Currency, |e| a.get(&e).copied()), asked_at(w, Source::Price, Class::Coin, |e| b.get(&e).copied()));
                let mut v: Vec<&[Option<Risk>]> = still.iter().map(|&k| monthly(k)).collect();
                v.extend([x.as_slice(), y.as_slice()]);
                sharpe(&net(&part(&run(w, &netted(&v), fair, |_, _, _, _| {}), FROM, TO)))
            }).collect::<Vec<_>>())
        }).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let real = sharpe(&net(&trade(&ins, &fair, FROM, TO)));
    let q = placebo(real, fakes);
    println!("\n   placebo, NEWS and COINS with the signals of another time, financed: Sharpe {:+.2} in the middle, {:+.2} at best, {} shifts; the real one {real:+.2}; p = {:.4}", q.1, q.2, q.3, q.0);
    report["placebo"] = json!({"p": q.0, "middle": q.1, "best": q.2, "n": q.3, "real": real});

    // orders and sizes
    let mut orders = vec![0usize; N];
    run(&w, &want(&ins), &free, |t, i, _, _| if w.days[t] >= FROM && w.days[t] <= TO { orders[i] += 1 });
    let n_months = ends.len() as f64 - 1.0;
    println!("   orders: {:.1} a month in all; {}", orders.iter().sum::<usize>() as f64 / n_months, (0..N).filter(|&i| orders[i] > 0).map(|i| format!("{} {:.1}", MARKETS[i].name, orders[i] as f64 / n_months)).collect::<Vec<_>>().join(", "));
    report["orders_a_month"] = json!(orders.iter().sum::<usize>() as f64 / n_months);
    println!("\n   year   THE BOOK (free swap)   {}", ins.iter().map(|&k| format!("{:>9}", PIECES[k])).collect::<Vec<_>>().join(""));
    let year = |v: &[Day], y: i32| v.iter().filter(|d| d.date.year() == y && d.date >= FROM && d.date <= TO).map(|d| d.net).sum::<f64>() * TABLE;
    let mut years = vec![];
    for y in 2010..=2026 {
        let o: Vec<f64> = ins.iter().map(|&k| year(&own[k], y)).collect();
        println!("   {y}   {:>+7.1}%               {}", year(&m, y), o.iter().map(|x| format!("{x:>+9.1}")).collect::<Vec<_>>().join(""));
        years.push(json!([y, year(&m, y), o]));
    }
    report["years"] = json!(years);
    let mut low: Vec<&Day> = m.iter().collect();
    low.sort_by(|a, b| a.net.total_cmp(&b.net));
    println!("   worst days, in usual days: {}", low[..8].iter().map(|d| format!("{} {:+.1}", d.date, d.net)).collect::<Vec<_>>().join(", "));

    println!("\nSecond test: 1 t >= 3 {}; 2 better and calmer than PAID {}; 3 better worst year {}; 4 the account {}; 5 the hard cases {}", ok(gates[0]), ok(gates[1]), ok(gates[2]), ok(gates[3]), ok(gates[4]));
    report["gates"] = json!(gates);
    report["pieces"] = json!(ins.iter().map(|&k| PIECES[k]).collect::<Vec<_>>());
    let f = trade(&ins, &fair, START, last);
    report["days"] = json!(trade(&ins, &free, START, last).iter().zip(&f).map(|(a, b)| json!([a.date, a.net, b.net, a.turn])).collect::<Vec<_>>());
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(out, serde_json::to_string(&report)?)?;
    println!("\n✓ {}", out.display());
    Ok(())
}

/// The pieces of the book, frozen on 28 December 2026.
const BOOK: [(&str, Source, Class); 5] = [("shares", Source::Paid, Class::Shares), ("gold", Source::Paid, Class::Commodity), ("news", Source::Economic, Class::Currency), ("value", Source::Paid, Class::Currency), ("coins", Source::Price, Class::Coin)];
fn pieces(w: &World, fx: &Prices) -> Vec<Vec<Option<Risk>>> {
    BOOK.iter().map(|(n, s, c)| if *n == "value" { value(w, fx) } else { asked(w, *s, *c) }).collect()
}
/// First day of the forward test.
const NEW: NaiveDate = day(2026, 12, 25);

/// How the firm quotes a market: its symbol, whether my side has to be turned round, and how many dollars one size is worth.
/// Sizes: lots of 100,000 for currencies, lots of 100 ounces for gold, one time the index or the coin for the rest.
fn quoted(i: usize, px: f64, home: f64) -> (&'static str, f64, f64) {
    match MARKETS[i].name {
        "US500" => ("US500", 1.0, px),
        "UK100" => ("UK100", 1.0, px * home),
        "GER40" => ("GER30", 1.0, px * home),
        "FRA40" => ("FRA40", 1.0, px * home),
        "JPN225" => ("JPN225", 1.0, px * home),
        "AUS200" => ("ASX", 1.0, px * home),
        "EURUSD" => ("EURUSD", 1.0, 100_000.0 * px),
        "GBPUSD" => ("GBPUSD", 1.0, 100_000.0 * px),
        "AUDUSD" => ("AUDUSD", 1.0, 100_000.0 * px),
        "NZDUSD" => ("NZDUSD", 1.0, 100_000.0 * px),
        "JPYUSD" => ("USDJPY", -1.0, 100_000.0),
        "CHFUSD" => ("USDCHF", -1.0, 100_000.0),
        "CADUSD" => ("USDCAD", -1.0, 100_000.0),
        "SEKUSD" => ("USDSEK", -1.0, 100_000.0),
        "XAUUSD" => ("XAUUSD", 1.0, 100.0 * px),
        "XAGUSD" => ("XAGUSD", 1.0, 5_000.0 * px),
        n => (n, 1.0, px),
    }
}

/// Reads "EURUSD=-0.35,US500=1.2". Anything else is an error: a position that is dropped in silence would be traded twice.
fn holdings(text: &str) -> Result<BTreeMap<String, f64>> {
    let mut out = BTreeMap::new();
    for x in text.split(',').map(str::trim).filter(|x| !x.is_empty()) {
        let help = || format!("cannot read \"{x}\": write symbol=size, for example EURUSD=-0.35,US500=1.2 (a point for decimals, a minus for what is sold)");
        let (a, b) = x.split_once('=').with_context(help)?;
        let a = a.trim().to_uppercase();
        anyhow::ensure!((0..N).any(|i| quoted(i, 1.0, 1.0).0 == a), "{a} is not a market of the book: {}", (0..N).map(|i| quoted(i, 1.0, 1.0).0).collect::<Vec<_>>().join(", "));
        anyhow::ensure!(out.insert(a.clone(), b.trim().parse::<f64>().ok().filter(|v| v.is_finite()).with_context(help)?).is_none(), "{a} is given twice");
    }
    Ok(out)
}

/// `q22 puzzle-today`.
pub fn today(data: &Path, balance: f64, equity: Option<f64>, held: Option<&str>) -> Result<()> {
    let (known, equity) = (equity.is_some(), equity.unwrap_or(balance));
    let w = load(data)?;
    let fx = load_wide(&data.join("fx.csv"))?;
    let pieces = pieces(&w, &fx);
    let want = netted(&pieces.iter().map(|p| p.as_slice()).collect::<Vec<_>>());
    let e = w.ends.len() - 1;
    let last = w.days[w.days.len() - 1];
    let left = (equity - balance * (1.0 - FIRM.floor)) / balance;
    anyhow::ensure!(left > 0.0, "{equity} $ is under the floor of {:.0} $: this account is lost", balance * (1.0 - FIRM.floor));
    let k = POLICY.risk * (left / POLICY.full_at).min(1.0) * balance;
    println!("The puzzle, prices to {last}, signals of the month that ended on {}", w.days[w.ends[e].1]);
    if w.days[w.ends[e].1] == last {
        println!("NEW SIGNALS: the rule trades them one weekday later, on the evening of {}", last.iter_days().skip(1).find(|d| d.weekday().num_days_from_monday() < 5).unwrap_or(last));
    }
    println!("account {equity:.0} $ (started at {balance:.0} $): {:.1}% above its floor of {:.0} $; risk {:.0}% of full, a usual day is about {:.0} $", 100.0 * left, balance * (1.0 - FIRM.floor), 100.0 * k / (POLICY.risk * balance), k);
    if !known {
        println!("NO --equity GIVEN: the account is taken as still at its start. Give the equity the platform shows, for example --equity {:.0}: under {:.0} $ the sizes shrink, and no other rule saves more accounts (Addendum AY).", balance * 1.01, balance * (1.0 - FIRM.floor + POLICY.full_at));
    }
    let hold = holdings(held.unwrap_or(""))?;

    // how often a position of this size made money in the month after, class by class, thirds by size
    let mut past: BTreeMap<u8, Vec<(f64, bool)>> = BTreeMap::new();
    for m in 0..e {
        let (x, y) = (w.ends[m].1 + 1, w.ends[m + 1].1 + 1);
        if let Some(a) = want[m].as_ref().filter(|_| w.days[x] >= START && y < w.days.len()) {
            for i in (0..N).filter(|&i| a[i] != 0.0) {
                past.entry(MARKETS[i].class as u8).or_default().push((a[i].abs(), (w.px[i][y] / w.px[i][x] - 1.0) * a[i] > 0.0));
            }
        }
    }
    past.values_mut().for_each(|v| v.sort_by(|a, b| a.0.total_cmp(&b.0)));
    let odds = |i: usize, a: f64| -> f64 {
        let v = &past[&(MARKETS[i].class as u8)];
        let third = (v.partition_point(|x| x.0 < a.abs()) * 3 / v.len().max(1)).min(2);
        let s = &v[third * v.len() / 3..(third + 1) * v.len() / 3];
        s.iter().filter(|x| x.1).count() as f64 / s.len().max(1) as f64
    };
    let a = want[e].context("no signal")?;
    println!("\n   {:<8} {:<5} {:>8}  {:<5} {:>10} {:>9}   {:<34} {:>6}   {}", "symbol", "side", "size", "", "amount", "usual day", "who wants it (usual day, $)*", "ahead", "what to do");
    let (mut long, mut fx_net, mut margin) = (0.0, 0.0, 0.0);
    for i in (0..N).filter(|&i| a[i] != 0.0 || hold.contains_key(quoted(i, 1.0, 1.0).0)) {
        // the last day this market really had a price
        let t = (0..w.days.len()).rev().find(|&t| w.ret[i][t] != 0.0 && w.ret[i][t].is_finite()).context("no price")?;
        let home = match MARKETS[i].name { "UK100" => "GBP", "GER40" | "FRA40" => "EUR", "JPN225" => "JPY", "AUS200" => "AUD", _ => "" };
        let home = fx.get(home).and_then(|s| s.values().next_back()).copied().unwrap_or(1.0);
        let money = k * a[i] / w.vol[i][t];
        let (symbol, turned, one) = quoted(i, w.px[i][t], home);
        let size = turned * money / one;
        let lots = matches!(MARKETS[i].class, Class::Currency | Class::Commodity);
        let who = BOOK.iter().zip(&pieces).filter_map(|((n, ..), p)| p[e].map(|x| (n, turned * k * x[i] / (BOOK.len() as f64).sqrt()))).filter(|x| x.1.abs() >= 0.5).map(|(n, x)| format!("{n} {x:+.0}")).collect::<Vec<_>>().join(", ");
        let small = lots && size.abs() < 0.005;
        let act = match (held, hold.get(symbol).copied().unwrap_or(0.0)) {
            (_, 0.0) if small && a[i] != 0.0 => "too small, skip".into(),
            (None, _) => String::new(),
            (_, h) if small && h != 0.0 => format!("{} {:.2}", if h > 0.0 { "sell" } else { "buy" }, h.abs()),
            (_, h) if (size - h).abs() <= 0.2 * size.abs().max(h.abs()) => "keep".into(),
            (_, h) => format!("{} {:.2}", if size > h { "buy" } else { "sell" }, (size - h).abs()),
        };
        let ahead = if a[i] == 0.0 { "-".into() } else { format!("{:.0}%", 100.0 * odds(i, a[i])) };
        println!("   {symbol:<8} {:<5} {:>8.2}  {:<5} {:>8.0} $ {:>7.0} $   {who:<34} {ahead:>6}   {act}{}", if a[i] == 0.0 { "NONE" } else if size > 0.0 { "BUY" } else { "SELL" }, size.abs(), if lots { "lots" } else { "units" }, money.abs(), (k * a[i]).abs(), if last > w.days[t] { format!(" (price of {})", w.days[t]) } else { String::new() });
        long += money.abs();
        if MARKETS[i].class == Class::Currency {
            fx_net += money;
        }
        margin += money.abs() / match MARKETS[i].class { Class::Shares => 20.0, Class::Currency => 100.0, Class::Commodity => 40.0, Class::Coin => 5.0 };
    }
    println!("   in all {long:.0} $ held; currencies net {} {:.0} $ of dollars; margin about {margin:.0} $", if fx_net > 0.0 { "short" } else { "long" }, fx_net.abs());
    println!("   \"units\" are times the index or the coin. The size to type is units ÷ the contract size shown in the platform's specification of the symbol.");
    println!("   * + wants to buy the symbol, - to sell it; the position is their sum.");
    println!("   \"ahead\": how often a position of this kind and size made money in the month after, 1976 to today.");
    println!("\nrules of the day\n   trade on Tuesday evenings and on the evening of a month's first weekday, about 21:00 to 22:00 in Paris, and only what is more than 20% away from this list\n   if the account falls {:.0} $ under its value at the start of the day, close everything and open it again the next day (the firm's limit is {:.0} $)\n   once funded: no order within five minutes of restricted news", POLICY.stop * balance, FIRM.daily * balance);

    // the forward test
    let y10 = load_wide(&data.join("y10.csv"))?.remove("yield").context("y10.csv")?;
    let spx = load_px(&data.join("px.csv"))?.remove("SPX").context("SPX")?;
    let funds = Funds::new(&spx, &y10, *y10.keys().next().context("no yield")?).financed(|d| w.eco.short_rate(0, month(d)));
    let (free, fair) = (run(&w, &want, &COSTS, |_, _, _, _| {}), run(&w, &want, &Costs { times: 1.0, financing: Financing::Fair }, |_, _, _, _| {}));
    let daily = funds.paid(&Costs { times: 1.0, financing: Financing::Fair }, 0, None);
    println!("\nforward test (Addendum AX), days from {NEW} on; looks from 2027-12-31 every half-year to 2031-12-31");
    for (n, v) in [("the book", &free), ("financed", &fair), ("REBALANCERS, on paper", &daily)] {
        let x = part(v, NEW, last);
        if x.len() < 5 {
            println!("   {n:<24} {} new days so far: nothing to say yet", x.len());
            continue;
        }
        let (r, t) = (net(&x), newey_west_t(&net(&x), 90));
        let bar = 2.42 * (1305.0 / x.len() as f64).powf(0.25);
        println!("   {n:<24} {} new days, {:+.1}% of the account at full risk, deepest loss {:.1}%, Sharpe {:+.2}, t {t:+.2} (proven at {bar:.2}, dead at -1.50): {}", x.len(), 100.0 * POLICY.risk * r.iter().sum::<f64>(), 100.0 * POLICY.risk * deepest(&r), sharpe(&r), if x.len() < 261 { "too early for a verdict" } else if t >= bar { "PROVEN" } else if t <= -1.5 { "DEAD" } else { "OPEN" });
    }
    Ok(())
}

/// `q22 puzzle-layers` (Addendum AY): what each source adds and what each protection saves, all at the same average risk.
/// Nothing is chosen from it.
pub fn layers(data: &Path, out: &Path) -> Result<()> {
    let mut w = load(data)?;
    let pieces = pieces(&w, &load_wide(&data.join("fx.csv"))?);
    let first = MARKETS.iter().position(|m| m.name == "US500").context("no US500")?;
    let one: Vec<Option<Risk>> = pieces[0].iter().map(|p| p.as_ref().filter(|x| x[first] != 0.0).map(|_| std::array::from_fn(|i| if i == first { 1.0 } else { 0.0 }))).collect();
    let up_to = |k: usize| netted(&pieces[..k].iter().map(|p| p.as_slice()).collect::<Vec<_>>());
    let of = |w: &World, want: &[Option<Risk>]| part(&run(w, want, &COSTS, |_, _, _, _| {}), FROM, TO);
    let wide = |v: &[Day]| (v.iter().map(|d| d.net * d.net).sum::<f64>() / v.len() as f64).sqrt();
    let book = of(&w, &up_to(5));
    let same = |v: Vec<Day>| -> (Vec<Day>, f64) {
        let k = wide(&book) / wide(&v);
        (v.iter().map(|d| Day { net: k * d.net, cost: k * d.cost, carry: k * d.carry, gross: k * d.gross, turn: k * d.turn, ..*d }).collect(), k)
    };
    let mut rows = vec![("the S&P 500 alone", same(of(&w, &one)), POLICY), ("six stock indices", same(of(&w, &up_to(1))), POLICY), ("+ gold", same(of(&w, &up_to(2))), POLICY), ("+ economic news", same(of(&w, &up_to(3))), POLICY), ("+ currency value", same(of(&w, &up_to(4))), POLICY), ("+ coins: the book", same(book.clone()), POLICY)];
    let (always, never) = (Policy { full_at: 0.0, ..POLICY }, Policy { stop: 1.0, ..POLICY });
    let none = Policy { full_at: 0.0, stop: 1.0, ..POLICY };
    rows.push(("sizes do not follow the swings", (vec![], 0.0), POLICY));
    rows.push(("no brake near the floor", same(book.clone()), always));
    rows.push(("no stop for the day", same(book.clone()), never));
    rows.push(("none of the three", (vec![], 0.0), none));
    rows.push(("the S&P 500 alone, none of the three", (vec![], 0.0), none));
    // the same signals, sized by the average volatility since the first day
    w.vol = w.ret.iter().map(|r| since_first(r)).collect();
    let slow = same(of(&w, &up_to(5)));
    rows[6].1 = slow.clone();
    rows[9].1 = slow;
    rows[10].1 = same(of(&w, &one));
    println!("Addendum AY: what each layer is worth; June 2010 - 9 July 2026, free swap, after costs, every line at the book's average risk");
    println!("{}: fee {:.0} $, followed for two years; every line over 50 draws of the days' lowest points\n", FIRM.name, FIRM.fee);
    println!("   {:<38} {:>7} {:>7} {:>8} {:>6}   {:<11} {:>6} {:>9} {:>6} {:>7} {:>10} {:>10}   {:>6} {:>9} {:>10} {:>10}", "", "% a yr", "Sharpe", "deepest", "scale", "", "paid", "lost with", "open", "lost", "average", "in the", "half:", "lost with", "average", "in the");
    println!("   {:<38} {:>7} {:>7} {:>8} {:>6}   {:<11} {:>6} {:>9} {:>6} {:>7} {:>10} {:>10}   {:>6} {:>9} {:>10} {:>10}", "", "", "", "", "", "", "once", "nothing", "", "in all", "", "middle", "paid", "nothing", "", "middle");
    let mut report = vec![];
    for (k, (name, (v, scale), policy)) in rows.iter().enumerate() {
        if k == 6 {
            println!("\n   the book without one protection");
        }
        let x = net(v);
        let (full, half) = (account_often(v, 0.0, &FIRM, policy), account_often(v, mean(&x) / 2.0, &FIRM, policy));
        let s = stats(v);
        let say = |how: &str, a: &Summary, b: &Summary| format!("{how:<11} {:>5.0}% {:>8.0}% {:>5.0}% {:>6.0}% {:>+9.0}$ {:>+9.0}$   {:>5.0}% {:>8.0}% {:>+9.0}$ {:>+9.0}$", 100.0 * a.any_payout, 100.0 * a.nothing, 100.0 * (1.0 - a.any_payout - a.nothing), 100.0 * a.failed, a.ev, a.middle, 100.0 * b.any_payout, 100.0 * b.nothing, b.ev, b.middle);
        println!("   {name:<38} {:>+7.2} {:>7.2} {:>7.1}% {scale:>6.2}   {}", s["a_year"].as_f64().unwrap(), sharpe(&x), deepest(&x) * TABLE, say("in order", &full.0, &half.0));
        println!("   {:<38} {:>7} {:>7} {:>8} {:>6}   {}", "", "", "", "", "", say("at random", &full.1, &half.1));
        let put = |a: &Summary| json!({"paid_once": a.any_payout, "lost_with_nothing": a.nothing, "lost": a.failed, "ev": a.ev, "middle": a.middle, "error": a.error, "weekdays_to_payout": a.to_payout});
        report.push(json!({"name": name, "a_year": s["a_year"], "sharpe": sharpe(&x), "deepest": deepest(&x) * TABLE, "scale": scale, "in_order": put(&full.0), "at_random": put(&full.1), "half_in_order": put(&half.0), "half_at_random": put(&half.1)}));
    }
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?)?;
    println!("\n✓ {}", out.display());
    Ok(())
}

/// The markets of the book under FTMO's names.
const AT_FTMO: [&str; N] = ["US500.cash", "UK100.cash", "GER40.cash", "FRA40.cash", "JP225.cash", "AUS200.cash", "EURUSD", "GBPUSD", "USDJPY", "USDCHF", "USDCAD", "AUDUSD", "NZDUSD", "USDSEK", "XAUUSD", "XAGUSD", "USOIL.cash", "BTCUSD", "ETHUSD"];

/// `q22 puzzle-at-ftmo` (Addendum AZ, part 3): the frozen pieces and their book with the overnight margin that FTMO takes on each market,
/// then with one round trip a week on top, because nothing may be held over a weekend. The book itself is not touched.
pub fn at_ftmo(data: &Path, costs: &Path, out: &Path) -> Result<()> {
    let w = load(data)?;
    let pieces = pieces(&w, &load_wide(&data.join("fx.csv"))?);
    let table: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(costs).context("run `q22 ftmo-costs`")?)?;
    let of = |code: &str| table.iter().find(|x| x["code"] == code).with_context(|| format!("{code} is not in {}", costs.display()));
    let (mut margin, mut trip, mut kept) = ([0.0; N], [0.0; N], [0.0; N]);
    for (i, code) in AT_FTMO.iter().enumerate() {
        let x = of(code)?;
        margin[i] = x["margin_a_year"].as_f64().context("no margin")?;
        // no spread was shown for the French index and the Swedish krona: the Euro Stoxx's, and the book's own cost
        let spread = if *code == "FRA40.cash" { of("EU50.cash")? } else { x };
        trip[i] = spread["trade_bp"].as_f64().map_or(2.0 * MARKETS[i].cost, |b| b / 1e4);
        kept[i] = if x["converted"].as_bool().unwrap_or(false) { crate::ftmo_costs::CONVERSION } else { 0.0 };
    }
    let fair = Costs { times: 1.0, financing: Financing::Fair };
    let at: BTreeMap<NaiveDate, usize> = w.days.iter().enumerate().map(|(t, d)| (*d, t)).collect();
    let mut report = json!({});
    println!("Addendum AZ, part 3: the frozen pieces at FTMO's prices, {FROM} to {}; ten years and more counted as if weekends could be held", w.days[w.days.len() - 1]);
    let mut rows: Vec<(String, Vec<Option<Risk>>)> = BOOK.iter().zip(&pieces).map(|(b, p)| (b.0.to_string(), p.clone())).collect();
    rows.push(("the book".into(), netted(&pieces.iter().map(|p| p.as_slice()).collect::<Vec<_>>())));
    for (name, want) in &rows {
        let mut trades: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
        let v = run(&w, want, &fair, |t, i, new, _| trades.entry(t).or_default().push((i, new)));
        let (mut held, mut nights, mut weeks) = ([0.0; N], v.clone(), v.clone());
        let mut won = [0.0; N];
        for k in 0..v.len() {
            let t = at[&v[k].date];
            for (i, new) in trades.get(&(t - 1)).into_iter().flatten() {
                held[*i] = *new;
            }
            let night: f64 = (0..N).map(|i| held[i].abs() * margin[i]).sum::<f64>() / 260.0;
            nights[k].net -= night;
            weeks[k].net -= night;
            let week = |k: usize| v[k].date.iso_week();
            if k == 0 || week(k) != week(k - 1) {
                weeks[k].net -= (0..N).map(|i| held[i].abs() * trip[i]).sum::<f64>();
            }
            (0..N).filter(|&i| held[i] != 0.0).for_each(|i| won[i] += held[i] * w.ret[i][t]);
            if k + 1 == v.len() || week(k) != week(k + 1) {
                weeks[k].net -= (0..N).map(|i| kept[i] * won[i].abs()).sum::<f64>();
                won = [0.0; N];
            }
        }
        let last = w.days[w.days.len() - 1];
        head(name);
        let r = [("a future's interest", &v), ("FTMO's nights", &nights), ("and one round trip a week", &weeks)].map(|(n, x)| line(n, &part(x, FROM, last)));
        report[name] = json!({"fair": r[0], "nights": r[1], "weeks": r[2]});
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?)?;
    println!("\n✓ {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_and_sizes() {
        // 20,000 $ of euros at 1.25: buy 0.16 lot
        let (s, side, one) = quoted(6, 1.25, 1.0);
        assert!(s == "EURUSD" && side == 1.0 && (20_000.0 / one - 0.16).abs() < 1e-12);
        // 20,000 $ of yen: sell 0.20 lot of USDJPY, whatever the price
        let (s, side, one) = quoted(8, 0.0064, 1.0);
        assert!(s == "USDJPY" && side == -1.0 && (20_000.0 / one - 0.2).abs() < 1e-12);
        // 5,000 $ of Nikkei at 50,000 yen and 0.01 $ a yen: ten times the index
        assert!((5_000.0 / quoted(4, 50_000.0, 0.01).2 - 10.0).abs() < 1e-9);
        assert!((0..N).all(|i| MARKETS[i].class != Class::Currency || quoted(i, 1.0, 1.0).0.len() == 6));
    }

    #[test]
    fn what_is_held_is_read_whole_or_refused() {
        let h = holdings(" eurusd=-0.35, US500=1.2 ,").unwrap();
        assert!(h.len() == 2 && h["EURUSD"] == -0.35 && h["US500"] == 1.2);
        assert!(holdings("").unwrap().is_empty());
        for bad in ["EURUSD=0,35", "EURUSD", "EURUSD=x", "EURUSD=nan", "TSLA=1", "US500=1,US500=2"] {
            assert!(holdings(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_frozen_book_is_the_registered_one() {
        assert_eq!(BOOK.map(|b| b.0), ["shares", "gold", "news", "value", "coins"]);
        assert_eq!((POLICY.risk, POLICY.full_at, POLICY.stop), (0.0075, 0.04, 0.03));
    }
}
