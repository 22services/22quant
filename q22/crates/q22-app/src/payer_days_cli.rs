//! Addendum BA: forex only on the days when somebody must trade, and what that is worth in FTMO's accounts.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate, Weekday};
use q22_research::clock::{weekdays, Hour, Series, Side};
use q22_research::crypto_trend::Rng;
use q22_research::ftmo::{Contract, Policy, Session, INSTANT, ONE_STEP, TWO_STEP};
use q22_research::payer_days::{month_ends, path, Book, Calendar, Hours, Position, DESCRIBED, LEGS, REGISTERED};
use serde_json::{json, Value};

use crate::clock_cli::{accounts, figures, part, prices, say, t_of, yes, Spreads, DOLLAR_FIRST, PIP};
use crate::macro_cli::{mean, sharpe, TABLE};
use crate::payer_fetch::SHARES;

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const FROM: NaiveDate = date(2012, 1, 2);
const TO: NaiveDate = date(2026, 11, 30);
/// First day of each leg that its authors had not seen.
const UNSEEN: [NaiveDate; 7] = [date(2021, 1, 1), date(2021, 1, 1), date(2019, 7, 1), FROM, FROM, date(2013, 1, 1), date(2013, 1, 1)];

/// FTMO's overnight charge for the pair bought and sold, in points of 29 December 2026; a tenth of a pip each.
const NIGHT: [[f64; 2]; 7] = [[-7.94, 0.10], [-5.15, -5.07], [1.77, -17.79], [1.66, -15.6], [0.13, -13.23], [-2.89, -6.75], [-5.22, 0.14]];

/// Chosen by `q22 ftmo-policy --busy 0.48` before any price was read by kind of day.
const POLICIES: [(Contract, Policy); 3] = [
    (INSTANT, Policy { risk: 0.005, full_at: 0.03, stop: 0.02, pay_min: 0.005 }),
    (ONE_STEP, Policy { risk: 0.01, full_at: 0.03, stop: 0.02, pay_min: 0.005 }),
    (TWO_STEP, Policy { risk: 0.0125, full_at: 0.05, stop: 0.02, pay_min: 0.005 }),
];

fn dates(p: &Path) -> Result<BTreeSet<NaiveDate>> {
    std::fs::read_to_string(p).with_context(|| format!("{} (run `q22 fetch-payers`)", p.display()))?.lines().skip(1).filter(|l| !l.trim().is_empty()).map(|l| Ok(l.split(',').next().unwrap().trim().parse()?)).collect()
}

fn shares(p: &Path) -> Result<Vec<Vec<(NaiveDate, f64)>>> {
    let t = std::fs::read_to_string(p).with_context(|| format!("{} (run `q22 fetch-payers`)", p.display()))?;
    SHARES.iter().map(|(c, _)| t.lines().filter_map(|l| l.strip_prefix(&format!("{c},"))).map(|l| {
        let (d, x) = l.split_once(',').context("short line")?;
        Ok((d.parse()?, x.parse()?))
    }).collect()).collect()
}

/// Costs of both sides, by pair and hour; asked for once.
struct Costs(HashMap<(usize, u32, u32, String), f64>);
impl Costs {
    fn new(s: &[Series], hours: &[Hours]) -> Costs {
        let sp = Spreads(s);
        let mut all: Vec<Hour> = hours.iter().flat_map(|h| [h.tokyo_in, h.fed_out]).collect();
        use q22_research::clock::{at, City::*};
        all.extend([at(Tokyo, 9, 55), at(Tokyo, 12, 0), at(Frankfurt, 0, 5), at(NewYork, 16, 0), at(London, 15, 0), at(London, 16, 0), at(London, 12, 0), at(NewYork, 16, 45)]);
        Costs((0..s.len()).flat_map(|p| all.iter().map(move |h| (p, *h))).map(|(p, h)| (Self::key(p, h), sp.price(p, h, 1.0))).collect())
    }
    fn key(p: usize, h: Hour) -> (usize, u32, u32, String) {
        (p, h.h, h.m, format!("{:?}", h.city))
    }
    fn of(&self, pair: usize, buys: bool, q: [f64; 2], hours: [Hour; 2], nights: f64, worse: f64) -> [f64; 2] {
        let mut c = [0, 1].map(|i| Side { commission: crate::clock_cli::COMMISSION, price: worse * self.0[&Self::key(pair, hours[i])] }.of(q[i], DOLLAR_FIRST[pair]));
        c[1] += nights * (-NIGHT[pair][if buys { 0 } else { 1 }]).max(0.0) * PIP[pair] / 10.0 / q[1];
        c
    }
}

/// One leg on one weekday, in units of risk.
#[derive(Clone)]
struct Done {
    /// weekday on which it ends
    ends: usize,
    gross: f64,
    cost: f64,
    /// amount by which `gross` is divided to read it in basis points
    amount: f64,
    v: Vec<Position>,
}

struct World {
    s: Vec<Series>,
    shares: Vec<Vec<(NaiveDate, f64)>>,
    cal: Calendar,
    days: Vec<NaiveDate>,
}

impl World {
    /// Every leg on every weekday, whatever the calendar says.
    fn all(&self, h: &Hours, c: &Costs, worse: f64) -> Vec<Vec<Option<Done>>> {
        let b = Book { s: &self.s, dollar_first: &DOLLAR_FIRST, yen: 2, shares: &self.shares };
        let cost = |pair: usize, buys: bool, q: [f64; 2], p: &q22_research::payer_days::Plan, n: f64| c.of(pair, buys, q, [p.from, p.to], n, worse);
        std::thread::scope(|t| {
            let (b, cost) = (&b, &cost);
            let run: Vec<_> = (0..4)
                .map(|w| {
                    t.spawn(move || {
                        (0..LEGS.len()).map(|k| self.days.iter().enumerate().skip(w).step_by(4).map(|(i, d)| {
                            let (ends, v) = b.trade(k, *d, h, cost)?;
                            let gross = v.iter().map(|x| x.gross(DOLLAR_FIRST[x.pair])).sum();
                            let amount = if k == 4 { v.iter().find(|x| x.pair == 2)?.amount } else { v.iter().map(|x| x.amount.abs()).sum() };
                            // an end after the last weekday of the test is left out
                            let ends = i + self.days[i..].iter().take(4).position(|x| *x == ends)?;
                            Some(Done { ends, gross, cost: v.iter().map(|x| x.costs()).sum(), amount, v })
                        }).collect::<Vec<_>>()).collect::<Vec<_>>()
                    })
                })
                .collect();
            let parts: Vec<Vec<Vec<Option<Done>>>> = run.into_iter().map(|h| h.join().unwrap()).collect();
            (0..LEGS.len()).map(|k| (0..self.days.len()).map(|i| parts[i % 4][k][i / 4].clone()).collect()).collect()
        })
    }

    /// Weekdays (their places) on which each leg is meant to trade.
    fn events(&self) -> Vec<Vec<usize>> {
        let pay = self.cal.payment_days(FROM.year(), TO.year());
        let on = |f: &dyn Fn(NaiveDate) -> bool| (0..self.days.len()).filter(|&i| f(self.days[i])).collect::<Vec<_>>();
        let late = |d: NaiveDate| d.weekday() != Weekday::Mon;
        vec![
            on(&|d| late(d) && pay.contains(&d)),
            on(&|d| late(d) && pay.contains(&d)),
            on(&|d| d.weekday() == Weekday::Fri && self.cal.business_day_in_japan(d) && !pay.contains(&d)),
            on(&|d| self.cal.fed.contains(&d)),
            on(&|d| self.cal.boj.contains(&d)),
            on(&|d| self.cal.month_ends.contains(&d)),
            on(&|d| self.cal.month_ends.contains(&d)),
        ]
    }

    /// Other days of the same year from which the check draws; `None`: the day may not be drawn.
    fn others(&self) -> Vec<Vec<bool>> {
        let pay = self.cal.payment_days(FROM.year(), TO.year());
        let on = |f: &dyn Fn(NaiveDate) -> bool| self.days.iter().map(|d| f(*d)).collect::<Vec<_>>();
        let ordinary = on(&|d| matches!(d.weekday(), Weekday::Tue | Weekday::Wed | Weekday::Thu) && self.cal.business_day_in_japan(d) && !pay.contains(&d));
        let quiet = on(&|d| !self.cal.fed.contains(&d) && !self.cal.boj.contains(&d));
        let middle = on(&|d| !self.cal.month_ends.contains(&d));
        vec![ordinary.clone(), ordinary.clone(), ordinary, quiet.clone(), quiet, middle.clone(), middle]
    }
}

/// Days of the book: every weekday, those without a trade at nothing.
fn daily(w: &World, all: &[Vec<Option<Done>>], ev: &[Vec<usize>], legs: &[usize], from: &[NaiveDate; 7], net: bool) -> Vec<(NaiveDate, f64)> {
    let mut v: Vec<(NaiveDate, f64)> = w.days.iter().map(|d| (*d, 0.0)).collect();
    for &k in legs {
        for &i in ev[k].iter().filter(|i| w.days[**i] >= from[k]) {
            if let Some(x) = &all[k][i] {
                v[x.ends].1 += x.gross - if net { x.cost } else { 0.0 };
            }
        }
    }
    v
}

fn trades<'a>(w: &World, all: &'a [Vec<Option<Done>>], ev: &[Vec<usize>], k: usize, a: NaiveDate, z: NaiveDate) -> Vec<(NaiveDate, &'a Done)> {
    ev[k].iter().filter(|i| (a..=z).contains(&w.days[**i])).filter_map(|&i| all[k][i].as_ref().map(|x| (w.days[i], x))).collect()
}

fn say_leg(w: &World, all: &[Vec<Option<Done>>], ev: &[Vec<usize>], k: usize, a: NaiveDate, z: NaiveDate) -> Value {
    let v = trades(w, all, ev, k, a, z);
    let bp = |f: &dyn Fn(&Done) -> f64| mean(&v.iter().map(|(_, x)| 1e4 * f(x) / x.amount).collect::<Vec<_>>());
    let (g, n): (Vec<f64>, Vec<f64>) = v.iter().map(|(_, x)| (x.gross, x.gross - x.cost)).unzip();
    let t = |x: &[f64]| mean(x) / (x.iter().map(|y| (y - mean(x)).powi(2)).sum::<f64>() / (x.len() as f64 - 1.0)).sqrt() * (x.len() as f64).sqrt();
    let won = g.iter().filter(|x| **x > 0.0).count() as f64 / g.len() as f64;
    println!("   {:<48} {:>4} trades  {:>+6.2} bp (won {:>2.0}%)  cost {:>4.2}  left {:>+6.2} bp   in units of risk: {:>+6.3} (t {:>+5.2}), left {:>+6.3} (t {:>+5.2})", LEGS[k], v.len(), bp(&|x| x.gross), 100.0 * won, bp(&|x| x.cost), bp(&|x| x.gross - x.cost), mean(&g), t(&g), mean(&n), t(&n));
    json!({"leg": LEGS[k], "from": a.to_string(), "to": z.to_string(), "n": v.len(), "gross_bp": bp(&|x| x.gross), "won": won, "cost_bp": bp(&|x| x.cost), "gross": mean(&g), "t_gross": t(&g), "net": mean(&n), "t_net": t(&n)})
}

/// Profits over losses, average win over average loss, share won.
fn like_the_paper(name: &str, v: &[(NaiveDate, &Done)], net: bool) -> Value {
    let x: Vec<f64> = v.iter().map(|(_, x)| (x.gross - if net { x.cost } else { 0.0 }) / x.amount).collect();
    let (w, l): (Vec<f64>, Vec<f64>) = x.iter().copied().partition(|x| *x > 0.0);
    let (pf, pay) = (w.iter().sum::<f64>() / -l.iter().sum::<f64>(), mean(&w) / -mean(&l));
    println!("   {name:<58} {:>4} trades   profits {pf:.2} x losses   usual win {pay:.2} x usual loss   {:.0}% won", x.len(), 100.0 * w.len() as f64 / x.len() as f64);
    json!({"n": x.len(), "profit_factor": pf, "payoff": pay, "won": w.len() as f64 / x.len() as f64})
}

fn world(data: &Path, calendars: &Path) -> Result<World> {
    let s = prices(data, 7, true)?;
    let sh = shares(&data.join("shares.csv"))?;
    let open = |c: usize| sh[c].iter().map(|x| x.0).collect::<BTreeSet<_>>();
    let cal = Calendar { japan: dates(&calendars.join("jp_holidays.csv"))?, fed: dates(&calendars.join("fomc.csv"))?, boj: dates(&calendars.join("boj.csv"))?, month_ends: month_ends(&open(0), &open(2)) };
    Ok(World { s, shares: sh, cal, days: weekdays(FROM, TO) })
}

/// What the legs hold on each weekday, by the day on which it ends, since nobody had published on them.
fn held(w: &World, all: &[Vec<Option<Done>>], ev: &[Vec<usize>], legs: &[usize]) -> Vec<Vec<Position>> {
    let mut on: Vec<Vec<Position>> = vec![vec![]; w.days.len()];
    for &k in legs {
        for &i in ev[k].iter().filter(|i| w.days[**i] >= UNSEEN[k]) {
            if let Some(x) = &all[k][i] {
                on[x.ends].extend(&x.v);
            }
        }
    }
    on
}

/// The seven legs of Addendum BA for another book: prices of the pairs, and the positions of each weekday, costs included.
pub fn seven(data: &Path, calendars: &Path) -> Result<(Vec<Series>, Vec<(NaiveDate, Vec<Position>)>)> {
    let w = world(data, calendars)?;
    let all = w.all(&REGISTERED, &Costs::new(&w.s, &[REGISTERED]), 1.0);
    let on = held(&w, &all, &w.events(), &[0, 1, 2, 3, 4, 5, 6]);
    Ok((w.s, w.days.into_iter().zip(on).collect()))
}

pub fn run(data: &Path, calendars: &Path, only_check: bool, out: &Path) -> Result<()> {
    let w = world(data, calendars)?;
    let ev = w.events();
    println!("DAYS. How many of each kind, 2012 to November 2026:");
    for y in 2012..=2026 {
        println!("   {y}: {}", [0, 2, 3, 4, 5].iter().map(|&k| format!("{} {}", &LEGS[k][..2], ev[k].iter().filter(|i| w.days[**i].year() == y).count())).collect::<Vec<_>>().join("  "));
    }
    let costs = Costs::new(&w.s, &[REGISTERED, DESCRIBED]);
    let all = w.all(&REGISTERED, &costs, 1.0);

    println!("\nGATE 1. The published years");
    let n = ev[0].iter().filter(|i| (2018..=2020).contains(&w.days[**i].year())).count();
    println!("   payment days on Tuesdays to Fridays of 2018-2020: {n} (the paper: 185)");
    let (a, z) = (date(2018, 1, 1), date(2020, 12, 31));
    let mut first = json!({"payment_days": n});
    for (name, k, of) in [("P1 before costs, 2018-2020", 0, false), ("P1 after costs, 2018-2020 (paper: 185, 1.46, 0.94, 60%)", 0, true), ("P2 before costs, 2018-2020", 1, false), ("P2 after costs, 2018-2020 (paper: 113, 2.09, 1.51, 57%)", 1, true)] {
        first["paper"][name] = like_the_paper(name, &trades(&w, &all, &ev, k, a, z), of);
    }
    first["published"] = [0, 1].iter().map(|&k| say_leg(&w, &all, &ev, k, FROM, z)).chain([say_leg(&w, &all, &ev, 2, FROM, date(2019, 6, 30))]).chain([5, 6].iter().map(|&k| say_leg(&w, &all, &ev, k, FROM, date(2012, 12, 31)))).collect();
    let pass = (180..=190).contains(&n) && first["published"][0]["gross"].as_f64().unwrap() > 0.0 && first["published"][0]["t_gross"].as_f64().unwrap() >= 2.0;
    println!("  gate 1 (185 days give or take 5; P1 before costs t at least 2 in 2012-2020): {}", yes(pass));
    first["passed"] = json!(pass);
    if only_check {
        return Ok(());
    }
    anyhow::ensure!(pass, "gate 1 has not passed: the calendar and the clock come first");

    let mut report = json!({"check": first});
    println!("\nTHE YEARS THAT JUDGE, each leg from the first day its authors had not seen");
    let legs: Vec<Value> = (0..7).map(|k| say_leg(&w, &all, &ev, k, UNSEEN[k], TO)).collect();
    let every: Vec<usize> = (0..7).collect();
    let (gross, net) = (daily(&w, &all, &ev, &every, &UNSEEN, false), daily(&w, &all, &ev, &every, &UNSEEN, true));
    let periods = [("2012-2026", FROM, TO), ("2012-2019", FROM, date(2019, 12, 31)), ("2020-2026", date(2020, 1, 1), TO)];
    println!("  THE BOOK of all seven, none left out");
    for (name, a, z) in periods {
        report["gross"][name] = say(&format!("before costs, {name}"), &part(&gross, a, z));
        report["net"][name] = say(&format!("after FTMO's costs, {name}"), &part(&net, a, z));
    }
    report["legs"] = json!(legs);
    let twice = w.all(&REGISTERED, &costs, 2.0);
    report["controls"]["spread_and_slippage_twice"] = say("spread and slippage twice as large", &part(&daily(&w, &twice, &ev, &every, &UNSEEN, true), FROM, TO));
    println!("   by year, after costs: {}", (2012..=2026).map(|y| {
        let x = part(&net, date(y, 1, 1), date(y, 12, 31));
        report["years"][y.to_string()] = figures(&x);
        format!("{y} {:+.1}%", x.iter().sum::<f64>() * TABLE)
    }).collect::<Vec<_>>().join("  "));
    let busy = net.iter().filter(|x| x.1 != 0.0).count() as f64 / net.len() as f64;
    println!("   days with a trade: {:.0}%", 100.0 * busy);

    // the same legs on other days of the same years
    let others = w.others();
    let real = t_of(&part(&gross, FROM, TO));
    let mut rng = Rng(77);
    let mut draws: Vec<f64> = (0..1000).map(|_| {
        let mut other: Vec<Vec<usize>> = vec![vec![]; 7];
        for k in [0usize, 2, 3, 4, 5] {
            // P: any ordinary day of the year; the others: the same weekday too
            let key = |i: usize| (w.days[i].year(), if k < 3 { 0 } else { w.days[i].weekday().number_from_monday() });
            let mut pool: HashMap<_, Vec<usize>> = HashMap::new();
            // a leg is drawn among the days on which it could have traded
            let could = |i: usize| all[if k == 5 { 6 } else { k }][i].is_some() || all[k][i].is_some();
            (0..w.days.len()).filter(|&i| others[k][i] && could(i)).for_each(|i| pool.entry(key(i)).or_default().push(i));
            for &i in ev[k].iter().filter(|i| w.days[**i] >= UNSEEN[k] && could(**i)) {
                if let Some(p) = pool.get_mut(&key(i)).filter(|p| !p.is_empty()) {
                    let j = (q22_research::evaluation::uniform(&mut rng) * p.len() as f64) as usize;
                    other[k].push(p.swap_remove(j));
                }
            }
        }
        (other[1], other[6]) = (other[0].clone(), other[5].clone());
        t_of(&part(&daily(&w, &all, &other, &every, &[FROM; 7], false), FROM, TO))
    }).collect();
    draws.sort_by(f64::total_cmp);
    let beaten = draws.iter().filter(|x| **x < real).count() as f64 / draws.len() as f64;
    println!("\nTHE DAYS. Before costs: t {real:+.2} on the right days; on other days of the same years the same legs give {:+.2} in the middle, {:+.2} for the best twentieth: the right days beat {:.1}% of 1,000 draws", draws[500], draws[950], 100.0 * beaten);
    report["days"] = json!({"t": real, "beats": beaten, "middle": draws[500], "best_twentieth": draws[950]});

    let of = |n: &str| part(&net, periods.iter().find(|p| p.0 == n).unwrap().1, periods.iter().find(|p| p.0 == n).unwrap().2);
    let gates = [t_of(&of("2012-2026")) >= 2.0 && mean(&of("2012-2019")) > 0.0 && mean(&of("2020-2026")) > 0.0, beaten >= 0.95];
    println!("  gate 2 (the book after costs: t at least 2, both halves above zero): {}\n  gate 3 (the days matter): {}", yes(gates[0]), yes(gates[1]));
    report["gates"] = json!({"book": gates[0], "days": gates[1]});
    let mut chosen = every.clone();
    if !gates[0] {
        chosen = (0..7).filter(|&k| legs[k]["t_net"].as_f64().unwrap() >= 2.4).collect();
        println!("\nSECOND TRY: legs with t of 2.4 or more after costs: {}", if chosen.is_empty() { "none".into() } else { chosen.iter().map(|&k| &LEGS[k][..2]).collect::<Vec<_>>().join(", ") });
        report["second"]["legs"] = chosen.iter().map(|&k| LEGS[k]).collect();
        if !chosen.is_empty() {
            let x = daily(&w, &all, &ev, &chosen, &UNSEEN, true);
            for (name, a, z) in periods {
                report["second"][name] = say(&format!("these legs after FTMO's costs, {name}"), &part(&x, a, z));
            }
        }
    }

    println!("\nDESCRIBED ONLY. P1 and P3 from 00:05 Frankfurt; the Fed's day until five minutes before the statement");
    let v = w.all(&DESCRIBED, &costs, 1.0);
    report["described"] = [0, 2, 3].iter().map(|&k| say_leg(&w, &v, &ev, k, UNSEEN[k], TO)).collect();
    println!("  each leg by half: ");
    for k in 0..7 {
        for (a, z) in [(UNSEEN[k], date(2019, 12, 31)), (UNSEEN[k].max(date(2020, 1, 1)), TO)] {
            if a < z {
                report["halves"][LEGS[k]][a.to_string()] = say_leg(&w, &all, &ev, k, a, z);
            }
        }
    }

    // the accounts, on the path inside each day
    let from = if chosen.is_empty() { &every } else { &chosen };
    let on = held(&w, &all, &ev, from);
    let v: Vec<Session> = on.iter().map(|p| path(&w.s, p, &DOLLAR_FIRST)).collect();
    println!("\nTHE ACCOUNTS with {}, 2012 to November 2026, two years each, after costs and fee. In the order of the days (one started every week) / on quarters drawn at random", if chosen.is_empty() { "all seven legs (no leg passed)" } else { "the legs that passed" });
    report["accounts"] = accounts(&v, &POLICIES);
    println!("   Sharpe of these days {:+.2}", sharpe(&v.iter().map(|d| d.net).collect::<Vec<_>>()));
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?).with_context(|| out.display().to_string())?;
    println!("\nwritten: {}", out.display());
    Ok(())
}
