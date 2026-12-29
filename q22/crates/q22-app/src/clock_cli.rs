//! Addendum AZ: forex by the clock, and what it is worth in FTMO's accounts.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::clock::{against_the_dollar, at, costs, legs, median, paper, sessions, sizes, weekdays, City, Hour, Leg, Series, Side, Trade, TIMETABLE};
use q22_research::evaluation::{summary_of, Summary};
use q22_research::ftmo::{bootstrap, imagined, less, rolling, Contract, Policy, Session, INSTANT, ONE_STEP, TWO_STEP};
use serde_json::{json, Value};

use crate::clock_fetch::PAIRS;
use crate::macro_cli::{deepest, mean, put, sharpe, TABLE, YEAR};

/// Two years of weekdays: how long an account is followed.
pub const HORIZON: usize = 522;

/// `q22 ftmo-policy`: which risk suits each of FTMO's accounts, by arithmetic on imagined books of a known Sharpe — no market data.
pub fn policy(busy: f64) -> Result<()> {
    let sharpes = [0.0, 0.5, 1.0];
    let books: Vec<Vec<Session>> = sharpes.iter().map(|&s| imagined(120_000, s, busy, 11)).collect();
    println!("Books that trade on {:.0}% of the weekdays", 100.0 * busy);
    for c in [&INSTANT, &TWO_STEP, &ONE_STEP] {
        println!("\n{}: fee {:.0} $, followed for two years. Average result, and in the middle; share lost with nothing.", c.name, c.fee);
        println!("   risk/day  full risk at  taken out from   {}", sharpes.map(|s| format!("{:^34}", format!("Sharpe {s:.1}"))).join(""));
        let mut all: Vec<(Policy, Vec<Summary>)> = vec![];
        for risk in [0.002, 0.003, 0.004, 0.005, 0.0065, 0.008, 0.01, 0.0125, 0.015].into_iter().skip(if busy < 1.0 { 2 } else { 0 }).take(7) {
            for full_at in [0.0, 0.03, 0.05] {
                for pay_min in [0.005, 0.02, 0.035] {
                    let p = Policy { risk, full_at, stop: 0.02, pay_min };
                    all.push((p, books.iter().map(|b| on(b, c, &p, 4_000)).collect()));
                }
            }
        }
        all.sort_by(|a, b| b.1[1].ev.total_cmp(&a.1[1].ev));
        for (p, s) in all.iter().take(14) {
            line(p, s);
        }
        println!("   …");
        for (p, s) in all.iter().filter(|x| x.0.full_at == 0.03 && x.0.pay_min == 0.005) {
            line(p, s);
        }
    }
    Ok(())
}

fn on(b: &[Session], c: &Contract, p: &Policy, paths: usize) -> Summary {
    summary_of(&bootstrap(b, HORIZON, 1, paths, 5, c, p), c.fee)
}

fn line(p: &Policy, s: &[Summary]) {
    let cells: String = s.iter().map(|s| format!("{:>+9.0} {:>+9.0} {:>4.0}% ±{:<4.0} ", s.ev, s.middle, 100.0 * s.nothing, s.error)).collect();
    println!("   {:>6.2}%  {:>11}  {:>13.1}%   {cells}", 100.0 * p.risk, if p.full_at > 0.0 { format!("{:.0}% left", 100.0 * p.full_at) } else { "always".into() }, 100.0 * p.pay_min);
}

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const FROM: NaiveDate = date(2012, 1, 2);
/// First day that judges; the authors' sample ends before.
const JUDGED: NaiveDate = date(2019, 1, 1);
/// From this day the prices are Exness's.
const SECOND: NaiveDate = date(2026, 5, 1);
const TO: NaiveDate = date(2026, 11, 30);

/// Chosen by `q22 ftmo-policy` before any price was read.
pub const POLICIES: [(Contract, Policy); 3] = [(INSTANT, Policy { risk: 0.004, full_at: 0.03, stop: 0.02, pay_min: 0.005 }), (ONE_STEP, Policy { risk: 0.0065, full_at: 0.03, stop: 0.02, pay_min: 0.005 }), (TWO_STEP, Policy { risk: 0.01, full_at: 0.05, stop: 0.02, pay_min: 0.005 })];

pub const PIP: [f64; 7] = [1e-4, 1e-4, 1e-2, 1e-4, 1e-4, 1e-4, 1e-4];
pub const DOLLAR_FIRST: [bool; 7] = [false, false, true, true, true, false, false];
/// Spreads that FTMO's public page showed on the morning of 29 December 2026, in pips (the higher of my reading and propspread.com).
const SHOWN: [f64; 7] = [0.12, 0.41, 0.6, 0.325, 0.425, 0.275, 0.5];
/// $ per lot and side.
pub const COMMISSION: f64 = 2.5;
/// Pips lost on top of half the spread, each side.
const SLIP: f64 = 0.1;

fn midnight(d: NaiveDate) -> i64 {
    d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
}

/// FXCM's prices, Exness's from May 2026 for the first three pairs, or for `all`.
pub fn prices(data: &Path, pairs: usize, all: bool) -> Result<Vec<Series>> {
    PAIRS[..pairs].iter().enumerate().map(|(i, p)| {
        let s = Series::load(&data.join(format!("{p}.csv")))?;
        if i < 3 || all { Ok(s.between(0, midnight(SECOND)).then(Series::load(&data.join(format!("{p}_exness.csv")))?.between(midnight(SECOND), i64::MAX))) } else { Ok(s) }
    }).collect()
}

/// The usual spread of a pair at an hour, on FXCM from 2023 to April 2026, over that of 10:30.
pub struct Spreads<'a>(pub &'a [Series]);
impl Spreads<'_> {
    fn usual(&self, pair: usize, h: Hour) -> f64 {
        median(weekdays(date(2023, 1, 2), date(2026, 4, 30)).iter().filter_map(|d| self.0[pair].at(h.on(*d)).map(|x| x.1)).collect())
    }
    fn times(&self, pair: usize, h: Hour) -> f64 {
        self.usual(pair, h) / self.usual(pair, at(City::Frankfurt, 10, 30))
    }
    /// Costs of the two sides of a trade in FTMO's account, spread and slippage taken `worse` times.
    fn ftmo(&self, t: &Trade, worse: f64) -> [Side; 2] {
        [t.from, t.to].map(|h| Side { commission: COMMISSION, price: self.price(t.pair, h, worse) })
    }
    /// Half of FTMO's spread at this hour and the slippage, in price.
    pub fn price(&self, pair: usize, h: Hour, worse: f64) -> f64 {
        worse * PIP[pair] * (SHOWN[pair] * self.times(pair, h) / 2.0 + SLIP)
    }
}

#[derive(Clone, Copy)]
enum Paid {
    Nothing,
    /// FTMO's commission, spreads by the hour, slippage; the last two multiplied
    Ftmo(f64),
    /// the spread that FXCM showed at that minute, no commission
    Fxcm,
}

struct Book {
    table: Vec<Trade>,
    days: Vec<NaiveDate>,
    legs: Vec<Vec<Option<Leg>>>,
    sizes: Vec<Option<Vec<f64>>>,
    side: [Vec<[Side; 2]>; 2],
}

impl Book {
    fn new(s: &[Series], table: Vec<Trade>, to: NaiveDate) -> Book {
        let days = weekdays(FROM, to);
        let legs = legs(s, &table, &days, 0);
        let sp = Spreads(s);
        let side = [1.0, 2.0].map(|x| table.iter().map(|t| sp.ftmo(t, x)).collect());
        Book { sizes: sizes(&legs), table, days, legs, side }
    }
    fn cost(&self, i: usize, l: &Leg, p: Paid) -> [f64; 2] {
        match p {
            Paid::Nothing => [0.0; 2],
            Paid::Ftmo(x) => costs(l, self.side[(x > 1.0) as usize][i], DOLLAR_FIRST[self.table[i].pair]),
            Paid::Fxcm => [l.spread[0] / 2.0 / l.p[0], l.spread[1] / 2.0 / l.p[1]],
        }
    }
    /// Results of one trade, in basis points of its amount, before costs and its costs.
    fn one(&self, i: usize, from: NaiveDate, to: NaiveDate, p: Paid) -> (Vec<f64>, Vec<f64>) {
        self.days.iter().zip(&self.legs).filter(|x| (from..=to).contains(x.0)).filter_map(|(_, l)| l[i]).map(|l| (1e4 * l.r, 1e4 * self.cost(i, &l, p).iter().sum::<f64>())).unzip()
    }
    /// Days in units of risk, without the path inside the day.
    fn daily(&self, p: Paid) -> Vec<(NaiveDate, f64)> {
        self.days.iter().zip(&self.legs).zip(&self.sizes).filter_map(|((d, l), w)| {
            let w = w.as_ref()?;
            l.iter().any(|x| x.is_some()).then(|| (*d, l.iter().enumerate().filter_map(|(i, x)| x.map(|x| w[i] * (x.r - self.cost(i, &x, p).iter().sum::<f64>()))).sum()))
        }).collect()
    }
    fn sessions(&self, s: &[Series], p: Paid) -> Vec<(NaiveDate, Session)> {
        sessions(s, &self.table, &self.days, &self.legs, &self.sizes, |i, l| self.cost(i, l, p))
    }
}

pub fn t_of(x: &[f64]) -> f64 {
    sharpe(x) / YEAR.sqrt() * (x.len() as f64).sqrt()
}
pub fn part(v: &[(NaiveDate, f64)], from: NaiveDate, to: NaiveDate) -> Vec<f64> {
    v.iter().filter(|x| (from..=to).contains(&x.0)).map(|x| x.1).collect()
}
/// In % a year at 10% of volatility.
pub fn figures(x: &[f64]) -> Value {
    json!({"days": x.len(), "a_year": mean(x) * YEAR * TABLE, "sharpe": sharpe(x), "t": t_of(x), "deepest": deepest(x) * TABLE})
}
pub fn say(name: &str, x: &[f64]) -> Value {
    println!("   {name:<46} {:>6} days  {:>+6.1}% a year   Sharpe {:>+5.2}   t {:>+5.2}   deepest {:>4.1}%", x.len(), mean(x) * YEAR * TABLE, sharpe(x), t_of(x), deepest(x) * TABLE);
    figures(x)
}
fn say_legs(b: &Book, from: NaiveDate, to: NaiveDate) -> Value {
    b.table.iter().enumerate().map(|(i, t)| {
        let (g, c) = b.one(i, from, to, Paid::Ftmo(1.0));
        let n: Vec<f64> = g.iter().zip(&c).map(|(g, c)| g - c).collect();
        println!("   {:<42} {} {:>5} trades  {:>+5.2} bp a trade (t {:>+5.2})   cost {:>4.2}   left {:>+5.2} (t {:>+5.2})", t.name, PAIRS[t.pair], g.len(), mean(&g), t_of(&g), mean(&c), mean(&n), t_of(&n));
        json!({"trade": t.name, "pair": PAIRS[t.pair], "n": g.len(), "gross_bp": mean(&g), "t_gross": t_of(&g), "cost_bp": mean(&c), "net_bp": mean(&n), "t_net": t_of(&n)})
    }).collect()
}

const LAST_OF_THEIRS: NaiveDate = date(2018, 12, 31);

/// `q22 clock --check`: the data, the two brokers, the costs, and whether 2012–2018 shows what the authors found. Nothing after 2018 is read,
/// but for the months in which the two brokers are compared, and of those only the differences.
fn check(data: &Path) -> Result<(Vec<Series>, Value)> {
    let s = prices(data, 3, false)?;
    let days = weekdays(FROM, TO);
    println!("DATA. Days with a price at both ends of the trade, of the weekdays of each year:");
    let l = legs(&s, &TIMETABLE, &days, 0);
    for y in 2012..=2026 {
        let of: Vec<_> = days.iter().zip(&l).filter(|x| x.0.year() == y).collect();
        println!("   {y}: {} weekdays;  {}", of.len(), (0..6).map(|i| format!("{} {}", &TIMETABLE[i].name[..2], of.iter().filter(|x| x.1[i].is_some()).count())).collect::<Vec<_>>().join("  "));
    }
    println!("\nTWO BROKERS (January, August to November 2026): difference between the results of the same trade, in basis points");
    let two: Vec<[Series; 2]> = PAIRS[..3].iter().map(|p| anyhow::Ok([Series::load(&data.join(format!("{p}.csv")))?, Series::load(&data.join(format!("{p}_exness.csv")))?])).collect::<Result<_>>()?;
    let common: Vec<NaiveDate> = weekdays(date(2026, 1, 5), date(2026, 11, 30)).into_iter().filter(|d| d.month() == 1 || d.month() >= 8).collect();
    let of = |k: usize| legs(&two.iter().map(|x| x[k].clone()).collect::<Vec<_>>(), &TIMETABLE, &common, 0);
    let (a, b) = (of(0), of(1));
    let mut brokers = vec![];
    for (i, t) in TIMETABLE.iter().enumerate() {
        let d: Vec<f64> = a.iter().zip(&b).filter_map(|(a, b)| Some(1e4 * (a[i]?.r - b[i]?.r))).collect();
        let rms = (d.iter().map(|x| x * x).sum::<f64>() / d.len() as f64).sqrt();
        println!("   {:<42} {:>4} days   average {:>+6.3}   usual {:>5.3}   largest {:>5.2}", t.name, d.len(), mean(&d), rms, d.iter().fold(0.0f64, |m, x| m.max(x.abs())));
        brokers.push(json!({"trade": t.name, "days": d.len(), "average_bp": mean(&d), "rms_bp": rms}));
    }
    println!("\nCOSTS in FTMO's account: spread of 10:30 shown there, times the usual spread at the hour of the trade over that of 10:30 (FXCM since 2023)");
    let sp = Spreads(&s);
    for t in &TIMETABLE {
        println!("   {:<42} spread x{:.2} going in, x{:.2} coming out", t.name, sp.times(t.pair, t.from), sp.times(t.pair, t.to));
    }
    let b = Book::new(&s, TIMETABLE.to_vec(), LAST_OF_THEIRS);
    println!("\nGATE 1. 2012-2018, the authors' own years");
    let own = say_legs(&b, FROM, LAST_OF_THEIRS);
    let x: Vec<f64> = b.daily(Paid::Nothing).iter().map(|x| x.1).collect();
    let y: Vec<f64> = b.daily(Paid::Ftmo(1.0)).iter().map(|x| x.1).collect();
    let (g, n) = (say("the book before costs", &x), say("the book after FTMO's costs", &y));
    println!("  at the paper's own hours");
    let p = Book::new(&s, paper(), LAST_OF_THEIRS);
    let theirs = say_legs(&p, FROM, LAST_OF_THEIRS);
    let pg = say("the book before costs", &p.daily(Paid::Nothing).iter().map(|x| x.1).collect::<Vec<_>>());
    let pass = own.as_array().unwrap().iter().all(|x| x["gross_bp"].as_f64().unwrap() > 0.0) && t_of(&x) >= 3.0;
    println!("  gate 1 (six signs as expected, t of the book at least 3): {}", if pass { "PASSED" } else { "NOT PASSED" });
    Ok((s, json!({"brokers": brokers, "gate1": {"trades": own, "gross": g, "net": n, "paper_hours": theirs, "paper_hours_gross": pg, "passed": pass}})))
}

pub fn run(data: &Path, only_check: bool, out: &Path) -> Result<()> {
    let (s, first) = check(data)?;
    if only_check {
        return Ok(());
    }
    anyhow::ensure!(first["gate1"]["passed"] == true, "gate 1 has not passed: the data and the clock come first");
    let mut report = json!({"check": first});
    let b = Book::new(&s, TIMETABLE.to_vec(), TO);
    println!("\nTHE YEARS THAT JUDGE, 2019 to November 2026");
    report["trades"] = say_legs(&b, JUDGED, TO);
    let (gross, net) = (b.daily(Paid::Nothing), b.daily(Paid::Ftmo(1.0)));
    let periods = [("2019-2026", JUDGED, TO), ("2019-2022", JUDGED, date(2022, 12, 31)), ("2023-2026", date(2023, 1, 1), TO)];
    for (name, a, z) in periods {
        report["gross"][name] = say(&format!("before costs, {name}"), &part(&gross, a, z));
        report["net"][name] = say(&format!("after FTMO's costs, {name}"), &part(&net, a, z));
    }
    let twice = b.daily(Paid::Ftmo(2.0));
    let retail = b.daily(Paid::Fxcm);
    report["controls"]["spread_and_slippage_twice"] = say("spread and slippage twice as large", &part(&twice, JUDGED, TO));
    report["controls"]["fxcm_spreads"] = say("FXCM's own spreads instead", &part(&retail, JUDGED, TO));
    let p = Book::new(&s, paper(), TO);
    report["controls"]["paper_hours_gross"] = say("the paper's own hours, before costs", &part(&p.daily(Paid::Nothing), JUDGED, TO));
    println!("   by year, after costs: {}", (2012..=2026).map(|y| {
        let x = part(&net, date(y, 1, 1), date(y, 12, 31));
        report["years"][y.to_string()] = json!({"net": mean(&x) * x.len() as f64 * TABLE, "gross": part(&gross, date(y, 1, 1), date(y, 12, 31)).iter().sum::<f64>() * TABLE, "days": x.len()});
        format!("{y} {:+.1}%", x.iter().sum::<f64>() * TABLE)
    }).collect::<Vec<_>>().join("  "));

    // the same timetable at other hours
    let real = sharpe(&part(&gross, JUDGED, TO));
    let days = weekdays(FROM, TO);
    let mut moved: Vec<(i64, f64)> = (2..=46).map(|k| {
        let l = legs(&s, &TIMETABLE, &days, k * 1800);
        let w = sizes(&l);
        let x: Vec<f64> = days.iter().zip(&l).zip(&w).filter(|((d, l), w)| **d >= JUDGED && w.is_some() && l.iter().any(|x| x.is_some())).map(|((_, l), w)| l.iter().zip(w.as_ref().unwrap()).map(|(x, w)| x.map_or(0.0, |x| w * x.r)).sum()).collect();
        (k * 30, sharpe(&x))
    }).collect();
    let beaten = moved.iter().filter(|x| x.1 < real).count() as f64 / moved.len() as f64;
    moved.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("\nTHE CLOCK. Before costs: Sharpe {real:+.2} at the right hours; moved by 1 to 23 hours the same timetable is worse {:.0}% of the time (middle {:+.2}, best {:+.2} when moved by {:.1} h)", 100.0 * beaten, moved[moved.len() / 2].1, moved[0].1, moved[0].0 as f64 / 60.0);
    report["clock"] = json!({"right_hours": real, "beats": beaten, "moved": moved.iter().map(|x| json!({"minutes": x.0, "sharpe": x.1})).collect::<Vec<_>>()});

    let (t_gross, t_net) = (t_of(&part(&gross, JUDGED, TO)), t_of(&part(&net, JUDGED, TO)));
    let halves = periods[1..].iter().all(|(_, a, z)| mean(&part(&net, *a, *z)) > 0.0);
    let gates = [t_gross >= 2.0, t_net >= 2.0 && halves, beaten >= 0.95];
    println!("  gate 2 (alive, before costs t at least 2): {}\n  gate 3 (tradable, after costs t at least 2 and both halves above zero): {}\n  gate 4 (the clock): {}", yes(gates[0]), yes(gates[1]), yes(gates[2]));
    report["gates"] = json!({"alive": gates[0], "tradable": gates[1], "clock": gates[2]});

    let mut chosen = b.sessions(&s, Paid::Ftmo(1.0));
    if gates[0] && !gates[1] {
        let keep: Vec<Trade> = TIMETABLE.iter().enumerate().filter(|(i, _)| { let (g, c) = b.one(*i, FROM, LAST_OF_THEIRS, Paid::Ftmo(1.0)); mean(&g) > mean(&c) }).map(|x| *x.1).collect();
        println!("\nSECOND TRY: only what earned something after costs in 2012-2018: {}", keep.iter().map(|t| &t.name[..2]).collect::<Vec<_>>().join(", "));
        let c = Book::new(&s, keep, TO);
        let x = c.daily(Paid::Ftmo(1.0));
        report["second"]["trades"] = c.table.iter().map(|t| t.name).collect();
        report["second"]["net"] = say("after FTMO's costs, 2019-2026", &part(&x, JUDGED, TO));
        println!("  t at least 2.3: {}", yes(t_of(&part(&x, JUDGED, TO)) >= 2.3));
        if t_of(&part(&x, JUDGED, TO)) >= 2.3 {
            chosen = c.sessions(&s, Paid::Ftmo(1.0));
        }
    }

    println!("\nSEVEN CURRENCIES AGAINST THE DOLLAR, sold into each fixing and bought after it (FXCM only, to April 2026); basis points a trade");
    let all: Vec<Series> = PAIRS.iter().map(|p| Series::load(&data.join(format!("{p}.csv")))).collect::<Result<_>>()?;
    let foreign: Vec<f64> = DOLLAR_FIRST.iter().map(|d| if *d { -1.0 } else { 1.0 }).collect();
    let w = Book::new(&all, against_the_dollar(&foreign), date(2026, 4, 30));
    for (name, a, z) in [("2012-2018", FROM, LAST_OF_THEIRS), ("2019-2026", JUDGED, date(2026, 4, 30))] {
        for k in 0..4 {
            let per: Vec<(Vec<f64>, Vec<f64>)> = (0..7).map(|c| w.one(7 * k + c, a, z, Paid::Ftmo(1.0))).collect();
            println!("   {name} {:<13} {}", w.table[7 * k].name, per.iter().enumerate().map(|(c, x)| format!("{} {:+.2} (t {:+.1}, cost {:.2})", PAIRS[c].replace("USD", ""), mean(&x.0), t_of(&x.0), mean(&x.1))).collect::<Vec<_>>().join("  "));
            report["seven"][name][w.table[7 * k].name] = per.iter().enumerate().map(|(c, x)| json!({"pair": PAIRS[c], "gross_bp": mean(&x.0), "t": t_of(&x.0), "cost_bp": mean(&x.1)})).collect();
        }
        report["seven"][name]["gross"] = say(&format!("{name}, before costs"), &part(&w.daily(Paid::Nothing), a, z));
        report["seven"][name]["net"] = say(&format!("{name}, after FTMO's costs"), &part(&w.daily(Paid::Ftmo(1.0)), a, z));
    }

    let v: Vec<Session> = chosen.iter().filter(|x| x.0 >= JUDGED).map(|x| x.1).collect();
    println!("\nTHE ACCOUNTS, days of 2019 to November 2026, two years each, after costs and fee. In the order of the days (one started every week) / on quarters drawn at random");
    report["accounts"] = accounts(&v, &POLICIES);
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?).with_context(|| out.display().to_string())?;
    println!("\nwritten: {}", out.display());
    Ok(())
}

pub fn yes(b: bool) -> &'static str {
    if b { "PASSED" } else { "NOT PASSED" }
}

/// Days of a book in FTMO's three accounts: with its whole average, with half of it, without.
pub fn accounts(v: &[Session], policies: &[(Contract, Policy)]) -> Value {
    let m = v.iter().map(|d| d.net).sum::<f64>() / v.len() as f64;
    let mut out = json!({});
    for (c, p) in policies {
        for (name, off) in [("whole average", 0.0), ("half of it", 0.5), ("none", 1.0)] {
            let d = less(v, off * m);
            let (a, b) = (summary_of(&rolling(&d, HORIZON, 5, c, p), c.fee), summary_of(&bootstrap(&d, HORIZON, 65, 20_000, 3, c, p), c.fee));
            println!("   {:<22} {name:<14} average {:>+7.0} / {:>+7.0} $   in the middle {:>+7.0} / {:>+7.0}   paid once {:>3.0} / {:>3.0}%   lost with nothing {:>3.0} / {:>3.0}%   lost in all {:>3.0} / {:>3.0}%", c.name.trim_end_matches(", $100K"), a.ev, b.ev, a.middle, b.middle, 100.0 * a.any_payout, 100.0 * b.any_payout, 100.0 * a.nothing, 100.0 * b.nothing, 100.0 * a.failed, 100.0 * b.failed);
            let mut both = json!({"in_order": put(&a), "at_random": put(&b)});
            (both["in_order"]["middle"], both["at_random"]["middle"], both["in_order"]["nothing"], both["at_random"]["nothing"]) = (json!(a.middle), json!(b.middle), json!(a.nothing), json!(b.nothing));
            out[c.name][name] = both;
        }
    }
    out
}
