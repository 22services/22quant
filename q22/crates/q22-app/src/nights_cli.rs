//! Addendum BB: shares and gold bought while their home market sleeps, and what it is worth in FTMO's accounts.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::clock::{at, legs, median, weekdays, City, Hour, Leg, Series, Trade};
use q22_research::ftmo::Session;
use q22_research::nights::{classes, futures, positions, results, sizes, usual, ALL_DAY, HOME, INSTRUMENTS, NEW, NIGHTS};
use q22_research::payer_days::{path, Position};
use serde_json::{json, Value};

use crate::clock_cli::{accounts, part, say, t_of, yes, DOLLAR_FIRST, POLICIES};
use crate::ftmo_costs::{in_dollars, listed, CONVERSION};
use crate::macro_cli::{mean, sharpe, TABLE, YEAR};

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const FROM: NaiveDate = date(2010, 6, 7);
const TO: NaiveDate = date(2026, 11, 30);
/// First day whose American night comes from Exness; until then the futures.
const SECOND: NaiveDate = date(2026, 7, 10);
const HALVES: [(&str, NaiveDate, NaiveDate); 2] = [("2010-2018", FROM, date(2018, 12, 31)), ("2019-2026", date(2019, 1, 1), TO)];
/// Names in FTMO's table.
pub const LISTED: [&str; 6] = ["US500.cash", "US100.cash", "GER40.cash", "UK100.cash", "JP225.cash", "XAUUSD"];

/// The market is closed at this hour in New York, the evening before `d`.
fn pause(d: NaiveDate) -> i64 {
    Hour { eve: true, ..at(City::NewYork, 17, 30) }.on(d)
}

pub struct Prices {
    /// the futures, then Exness, for the two American indices
    pub s: Vec<Series>,
    /// Exness's own two American indices, to compare
    second: Vec<Series>,
    /// moments from which the prices of the two American indices are those of another contract, and what to add to older ones
    pub changes: Vec<Vec<(i64, f64)>>,
}

impl Prices {
    pub fn load(data: &Path, minutes: &Path) -> Result<Prices> {
        std::thread::scope(|t| {
            let cfd = |s: &'static str| t.spawn(move || Series::load(&data.join(format!("{s}_cfd.csv"))));
            let usa = |f: &'static str| t.spawn(move || futures(&minutes.join(format!("{f}_c1_1m.csv"))));
            let (es, nq) = (usa("ES"), usa("NQ"));
            let own: Vec<_> = ["US500", "USTEC", "DE30", "UK100", "JP225", "XAUUSD"].map(cfd).into_iter().map(|h| h.join().unwrap()).collect::<Result<_>>()?;
            let cut = pause(SECOND);
            let first = [es, nq].into_iter().map(|h| h.join().unwrap()).collect::<Result<Vec<_>>>()?;
            let last = at(City::NewYork, 16, 0).on(SECOND.pred_opt().unwrap());
            let (mut s, mut changes) = (vec![], vec![]);
            for ((a, mut c), b) in first.into_iter().zip(&own) {
                c.push((cut, b.at(last).context("no price")?.0 - a.at(last).context("no price")?.0));
                changes.push(c);
                s.push(a.between(0, cut).then(b.between(cut, i64::MAX)));
            }
            s.extend_from_slice(&own[2..]);
            Ok(Prices { s, second: own[..2].to_vec(), changes })
        })
    }
}

/// What FTMO takes, as shares of the amount.
pub struct Costs {
    /// spread of the morning of 29 December 2026
    spread: Vec<f64>,
    /// in and out together
    commission: Vec<f64>,
    /// share of each result that the conversion into dollars takes
    pub kept: Vec<f64>,
    s: Vec<Series>,
}
/// What one trade of a table costs: going in, coming out, and the share of its result that the conversion takes.
#[derive(Clone, Copy)]
pub struct Sides {
    pub way: [f64; 2],
    pub kept: f64,
}

impl Costs {
    /// `names`: the instruments of `s` in FTMO's table.
    pub fn new(table: &Path, names: &[&str], s: &[Series]) -> Result<Costs> {
        let l = listed(table)?;
        let of = |c: &str| l.iter().find(|x| x.code == c).with_context(|| format!("{c} is not in the table"));
        let spread = names.iter().map(|c| { let x = of(c)?; Ok(x.spread.with_context(|| format!("no spread for {c}"))? / x.price) }).collect::<Result<_>>()?;
        let commission = names.iter().map(|c| { let x = of(c)?; anyhow::ensure!(!x.flat, "{c}: a share is expected"); Ok(x.commission / 100.0) }).collect::<Result<_>>()?;
        let kept = names.iter().map(|c| if in_dollars(c) { 0.0 } else { CONVERSION }).collect();
        Ok(Costs { spread, commission, kept, s: s.iter().map(|x| x.between(pause(date(2026, 7, 13)), i64::MAX)).collect() })
    }
    /// Exness's usual spread at this hour since 13 July 2026, over that of 10:30 in Frankfurt.
    fn times(&self, pair: usize, h: Hour) -> f64 {
        let at_hour = |h: Hour| median(weekdays(date(2026, 7, 13), TO).iter().filter_map(|d| self.s[pair].at(h.on(*d)).map(|x| x.1)).collect());
        at_hour(h) / at_hour(at(City::Frankfurt, 10, 30))
    }
    /// One side of a trade: half of the spread at that hour and half as much again for slippage, `worse` times; half of the commission.
    pub fn side(&self, pair: usize, h: Hour, worse: f64) -> f64 {
        worse * 0.75 * self.spread[pair] * self.times(pair, h) + self.commission[pair] / 2.0
    }
    /// Costs going in and coming out of each trade of a table.
    pub fn of(&self, table: &[Trade], worse: f64) -> Vec<Sides> {
        table.iter().map(|t| Sides { way: [t.from, t.to].map(|h| self.side(t.pair, h, worse)), kept: self.kept[t.pair] }).collect()
    }
}

pub struct Book {
    pub table: Vec<Trade>,
    pub days: Vec<NaiveDate>,
    pub legs: Vec<Vec<Option<Leg>>>,
    pub sizes: Vec<Option<Vec<f64>>>,
}

impl Book {
    pub fn new(s: &[Series], table: &[Trade], from: NaiveDate, to: NaiveDate, shift: i64) -> Book {
        let days = weekdays(from, to);
        let legs = legs(s, table, &days, shift);
        Book { sizes: sizes(&results(&legs), &classes(table)), table: table.to_vec(), days, legs }
    }
    /// In and out. The conversion is taken with the way out.
    fn cost(sides: Option<&[Sides]>, i: usize, l: &Leg) -> [f64; 2] {
        sides.map_or([0.0; 2], |c| [c[i].way[0], c[i].way[1] + c[i].kept * l.r.abs()])
    }
    /// Every weekday from the first one with a size, in units of risk; a day without a trade is nothing.
    pub fn daily(&self, sides: Option<&[Sides]>) -> Vec<(NaiveDate, f64)> {
        self.days.iter().zip(&self.legs).zip(&self.sizes).filter_map(|((d, l), w)| {
            let w = w.as_ref()?;
            Some((*d, l.iter().enumerate().filter_map(|(i, x)| x.map(|x| w[i] * (x.r - Self::cost(sides, i, &x).iter().sum::<f64>()))).sum()))
        }).collect()
    }
    pub fn held(&self, sides: Option<&[Sides]>) -> Vec<(NaiveDate, Vec<Position>)> {
        self.days.iter().zip(&self.legs).zip(&self.sizes).filter_map(|((d, l), w)| Some((*d, positions(&self.table, l, w.as_ref()?, |i, l| Self::cost(sides, i, l))))).collect()
    }
    /// Results of one trade in basis points of its amount: before costs, and its costs.
    fn one(&self, i: usize, from: NaiveDate, to: NaiveDate, sides: &[Sides]) -> (Vec<f64>, Vec<f64>) {
        self.days.iter().zip(&self.legs).filter(|x| (from..=to).contains(x.0)).filter_map(|(_, l)| l[i]).map(|l| (1e4 * l.r, 1e4 * Self::cost(Some(sides), i, &l).iter().sum::<f64>())).unzip()
    }
    fn say(&self, from: NaiveDate, to: NaiveDate, sides: &[Sides]) -> Value {
        self.table.iter().enumerate().filter_map(|(i, t)| {
            let (g, c) = self.one(i, from, to, sides);
            if g.is_empty() {
                return None;
            }
            let n: Vec<f64> = g.iter().zip(&c).map(|(g, c)| g - c).collect();
            println!("   {:<34} {:>5} trades  {:>+6.2} bp (t {:>+5.2}, Sharpe {:>+5.2})   cost {:>4.2}   left {:>+6.2} bp (t {:>+5.2}, Sharpe {:>+5.2})", t.name, g.len(), mean(&g), t_of(&g), sharpe(&g), mean(&c), mean(&n), t_of(&n), sharpe(&n));
            Some(json!({"trade": t.name, "instrument": INSTRUMENTS[t.pair], "n": g.len(), "gross_bp": mean(&g), "t_gross": t_of(&g), "sharpe_gross": sharpe(&g), "cost_bp": mean(&c), "net_bp": mean(&n), "t_net": t_of(&n), "sharpe_net": sharpe(&n)}))
        }).collect()
    }
}

pub fn values(v: &[(NaiveDate, f64)]) -> Vec<f64> {
    v.iter().map(|x| x.1).collect()
}

/// `q22 nights --check`: days with prices, two sources of the same American nights, and the costs. No result is shown.
fn check(p: &Prices, c: &Costs) -> Value {
    println!("DATA. Weekdays with a price at both ends of the trade:");
    let days = weekdays(FROM, TO);
    let l = legs(&p.s, &NIGHTS, &days, 0);
    let mut cover = json!({});
    for y in 2010..=2026 {
        let of: Vec<_> = days.iter().zip(&l).filter(|x| x.0.year() == y).collect();
        let n: Vec<usize> = (0..NIGHTS.len()).map(|i| of.iter().filter(|x| x.1[i].is_some()).count()).collect();
        println!("   {y}: {:>3} weekdays;  {}", of.len(), n.iter().zip(&NIGHTS).map(|(n, t)| format!("{} {n:>3}", &t.name[..2])).collect::<Vec<_>>().join("  "));
        cover[y.to_string()] = json!(n);
    }
    println!("\nTWO SOURCES of the American nights, January (S&P: 2020) to 9 July 2026: difference between the results of the same trade, basis points");
    let mut two = vec![];
    for i in 0..2 {
        let d = weekdays(if i == 0 { date(2020, 1, 2) } else { date(2026, 1, 2) }, date(2026, 7, 9));
        let of = |s: &Series| { let mut v = vec![Series::default(); INSTRUMENTS.len()]; v[i] = s.clone(); legs(&v, &NIGHTS[i..=i], &d, 0) };
        let x: Vec<f64> = of(&p.s[i]).iter().zip(&of(&p.second[i])).filter_map(|(a, b)| Some(1e4 * (a[0]?.r - b[0]?.r))).collect();
        let rms = (x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt();
        println!("   {}: {} nights   average {:+.3}   usual {:.2}   largest {:.1}", INSTRUMENTS[i], x.len(), mean(&x), rms, x.iter().fold(0.0f64, |m, x| m.max(x.abs())));
        two.push(json!({"instrument": INSTRUMENTS[i], "nights": x.len(), "average_bp": mean(&x), "rms_bp": rms}));
    }
    println!("\nCOSTS at FTMO, basis points: spread shown on 29 December 2026 times Exness's spread at that hour over that of 10:30; slippage; commission");
    let mut costs = vec![];
    for t in [NIGHTS.as_slice(), &HOME, &ALL_DAY] {
        for (t, x) in t.iter().zip(c.of(t, 1.0)) {
            println!("   {:<34} spread {:.2} bp, x{:.2} going in, x{:.2} coming out: {:.2} in and out{}", t.name, 1e4 * c.spread[t.pair], c.times(t.pair, t.from), c.times(t.pair, t.to), 1e4 * x.way.iter().sum::<f64>(), if x.kept > 0.0 { ", and 0.7% of the result" } else { "" });
            costs.push(json!({"trade": t.name, "in_and_out_bp": 1e4 * x.way.iter().sum::<f64>()}));
        }
    }
    json!({"days_with_prices": cover, "two_sources": two, "costs": costs})
}

/// Largest sum of amounts held at once, in times the account, for a usual day of `risk`.
pub fn largest(v: &[(NaiveDate, Vec<Position>)], risk: f64) -> (NaiveDate, f64) {
    v.iter().filter_map(|(d, p)| p.iter().map(|a| p.iter().filter(|b| b.from <= a.from && a.from < b.to).map(|b| b.amount.abs() * risk).sum::<f64>()).max_by(f64::total_cmp).map(|x| (*d, x))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((TO, 0.0))
}

/// The same positions when `by` other instruments come before theirs.
pub fn moved_by(v: &[(NaiveDate, Vec<Position>)], by: usize) -> Vec<(NaiveDate, Vec<Position>)> {
    v.iter().map(|(d, p)| (*d, p.iter().map(|x| Position { pair: x.pair + by, ..*x }).collect())).collect()
}

/// One unit of risk of each book, the sum brought back to one unit by its own past; only days on which every book has a size.
pub fn together(books: &[&[(NaiveDate, Vec<Position>)]], dollar_first: &[bool]) -> Vec<(NaiveDate, Vec<Position>)> {
    let of: Vec<std::collections::BTreeMap<NaiveDate, &Vec<Position>>> = books[1..].iter().map(|b| b.iter().map(|x| (x.0, &x.1)).collect()).collect();
    let (mut sums, mut out): (Vec<f64>, Vec<_>) = (vec![], vec![]);
    for (d, first) in books[0] {
        let Some(rest) = of.iter().map(|b| b.get(d).copied()).collect::<Option<Vec<_>>>() else { continue };
        let day: Vec<Position> = first.iter().chain(rest.into_iter().flatten()).copied().collect();
        if let Some(u) = usual(sums.iter().rev().map(|x| Some(*x))).filter(|_| sums.len() >= 60) {
            out.push((*d, day.iter().map(|x| Position { amount: x.amount / u, ..*x }).collect()));
        }
        sums.push(day.iter().map(|x| x.gross(dollar_first[x.pair])).sum());
    }
    out
}

pub fn walk(s: &[Series], v: &[(NaiveDate, Vec<Position>)], dollar_first: &[bool]) -> Vec<Session> {
    v.iter().map(|(_, p)| path(s, p, dollar_first)).collect()
}

pub fn run(data: &Path, minutes: &Path, table: &Path, calendars: &Path, bot: &Path, only_check: bool, out: &Path) -> Result<()> {
    let p = Prices::load(data, minutes)?;
    let c = Costs::new(table, &LISTED, &p.s)?;
    let mut report = json!({"check": check(&p, &c)});
    if only_check {
        return Ok(());
    }
    let s = &p.s;
    let sides = |t: &[Trade]| c.of(t, 1.0);

    println!("\nGATE 1. The indices I had never looked at by the hour, 2020 to November 2026, before costs");
    let new: Vec<Trade> = NEW.iter().map(|&i| NIGHTS[i]).collect();
    let (asleep, awake) = (Book::new(s, &new, date(2020, 1, 2), TO, 0), Book::new(s, &HOME[2..5], date(2020, 1, 2), TO, 0));
    report["gate1"]["asleep_trades"] = asleep.say(FROM, TO, &sides(&new));
    report["gate1"]["awake_trades"] = awake.say(FROM, TO, &sides(&HOME[2..5]));
    let (a, b) = (values(&asleep.daily(None)), values(&awake.daily(None)));
    report["gate1"]["asleep"] = say("home market closed, one basket", &a);
    report["gate1"]["awake"] = say("home market open, one basket", &b);
    let gate1 = t_of(&a) >= 1.65 && sharpe(&a) > sharpe(&b);
    println!("  gate 1 (t at least 1.65, and better than the home hours): {}", yes(gate1));

    println!("\nGATE 2. The whole book after FTMO's costs");
    let nights = Book::new(s, &NIGHTS, FROM, TO, 0);
    let cost = sides(&NIGHTS);
    let (gross, net) = (nights.daily(None), nights.daily(Some(&cost)));
    report["trades"] = nights.say(FROM, TO, &cost);
    let whole = [("2010-2026", FROM, TO)];
    for (name, a, z) in whole.iter().chain(&HALVES) {
        report["gross"][name] = say(&format!("before costs, {name}"), &part(&gross, *a, *z));
        report["net"][name] = say(&format!("after costs, {name}"), &part(&net, *a, *z));
    }
    report["controls"]["spread_and_slippage_twice"] = say("spread and slippage twice as large", &values(&nights.daily(Some(&c.of(&NIGHTS, 2.0)))));
    println!("   by year, after costs: {}", (2010..=2026).map(|y| {
        let x = part(&net, date(y, 1, 1), date(y, 12, 31));
        report["years"][y.to_string()] = json!({"net": x.iter().sum::<f64>() * TABLE, "gross": part(&gross, date(y, 1, 1), date(y, 12, 31)).iter().sum::<f64>() * TABLE, "sharpe": sharpe(&x), "days": x.len()});
        format!("{y} {:+.1}%", x.iter().sum::<f64>() * TABLE)
    }).collect::<Vec<_>>().join("  "));
    let x = values(&net);
    let gate2 = t_of(&x) >= 2.0 && HALVES.iter().all(|(_, a, z)| mean(&part(&net, *a, *z)) > 0.0);
    println!("  gate 2 (t at least 2 after costs, both parts above zero): {}", yes(gate2));

    println!("\nGATE 3. The same instruments held all day, one trade a day each");
    let all_day = Book::new(s, &ALL_DAY, FROM, TO, 0);
    let day_cost = sides(&ALL_DAY);
    let held_net = all_day.daily(Some(&day_cost));
    report["all_day"]["trades"] = all_day.say(FROM, TO, &day_cost);
    for (name, a, z) in whole.iter().chain(&HALVES) {
        report["all_day"]["gross"][name] = say(&format!("all day, before costs, {name}"), &part(&all_day.daily(None), *a, *z));
        report["all_day"]["net"][name] = say(&format!("all day, after costs, {name}"), &part(&held_net, *a, *z));
    }
    let y = values(&held_net);
    let gate3 = sharpe(&x) > sharpe(&y);
    println!("  gate 3 (the hours are better than the whole day, after costs): {}", yes(gate3));

    let second = !gate2 && t_of(&y) >= 2.3;
    if !gate2 {
        println!("\nSECOND TRY. Held all day, t at least 2.3 after costs: {}", yes(second));
    }
    let v = if second { all_day.held(Some(&day_cost)) } else { nights.held(Some(&cost)) };
    println!("\nGATE 4. THE ACCOUNTS with {}, two years each, after costs and fee. In the order of the days (one started every week) / on quarters drawn at random", if second { "the instruments held all day" } else { "the nights" });
    report["accounts"] = accounts(&walk(s, &v, &[false; 6]), &POLICIES);
    let ev = |name: &str, how: &str| report["accounts"][POLICIES[0].0.name][name][how]["ev"].as_f64().unwrap_or(f64::NAN);
    let gate4 = ["in_order", "at_random"].iter().all(|how| ev("half of it", how) > 0.0 && ev("half of it", how) > ev("none", how));
    println!("  gate 4 (Instant with half of the average: above zero after the fee, better than with none; both ways of drawing the days): {}", yes(gate4));
    let (d, m) = largest(&v, POLICIES[0].1.risk);
    println!("   largest sum of positions held at once in Instant: {m:.1} times the account, on {d}");
    report["largest_exposure"] = json!({"day": d.to_string(), "times_the_account": m});
    report["gates"] = json!({"new_indices": gate1, "after_costs": gate2, "the_hours": gate3, "second_try": second, "instant": gate4});

    println!("\nDESCRIBED ONLY");
    println!("  the home hours of all six, and the American nights since 10 July 2026");
    report["home"] = Book::new(s, &HOME, FROM, TO, 0).say(FROM, TO, &sides(&HOME));
    report["american_nights_since"] = Book { table: NIGHTS[..2].to_vec(), days: nights.days.clone(), legs: nights.legs.iter().map(|l| l[..2].to_vec()).collect(), sizes: vec![] }.say(SECOND, TO, &cost[..2]);
    for (name, a, z) in [("2016-2019", date(2016, 1, 1), date(2019, 12, 31)), ("2020-2022", date(2020, 1, 1), date(2022, 12, 31)), ("2023-2026", date(2023, 1, 1), TO)] {
        println!("  each trade, {name}");
        report["trades_by_period"][name] = nights.say(a, z, &cost);
    }

    let real = sharpe(&values(&gross));
    let mut moved: Vec<(i64, f64)> = std::thread::scope(|t| {
        let h: Vec<_> = (0..4).map(|w| t.spawn(move || (1..48).skip(w).step_by(4).map(|k| (30 * k, sharpe(&values(&Book::new(s, &NIGHTS, FROM, TO, 1800 * k).daily(None))))).collect::<Vec<_>>())).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    moved.sort_by(|a, b| b.1.total_cmp(&a.1));
    let beaten = moved.iter().filter(|x| x.1 < real).count() as f64 / moved.len() as f64;
    println!("  the clock: before costs {real:+.2}; the same timetable moved by half an hour to 23 hours and a half is worse {:.0}% of the time (middle {:+.2}, best {:+.2} moved by {:.1} h)", 100.0 * beaten, moved[moved.len() / 2].1, moved[0].1, moved[0].0 as f64 / 60.0);
    report["clock"] = json!({"right_hours": real, "beats": beaten, "moved": moved.iter().map(|x| json!({"minutes": x.0, "sharpe": x.1})).collect::<Vec<_>>()});

    // forex on heavy days: a unit of each on its day, the sum brought back to one
    let (fx, fx_days) = crate::payer_days_cli::seven(data, calendars)?;
    let both: Vec<Series> = s.iter().chain(&fx).cloned().collect();
    let first_dollar: Vec<bool> = [false; 6].into_iter().chain(DOLLAR_FIRST).collect();
    let mixed = together(&[&v, &moved_by(&fx_days, 6)], &first_dollar);
    let m = walk(&both, &mixed, &first_dollar);
    println!("  with the forex of Addendum BA, 2012 to November 2026");
    let same: Vec<f64> = net.iter().filter(|x| x.0 >= mixed[0].0).map(|x| x.1).collect();
    report["with_forex"]["without"] = say("the nights alone, same days", &same);
    report["with_forex"]["with"] = say("the nights and forex", &m.iter().map(|d| d.net).collect::<Vec<_>>());
    report["with_forex"]["accounts"] = accounts(&m, &POLICIES[..1]);

    // the day-trading program on the NQ and the ES: its daily results only
    let r: Value = serde_json::from_str(&std::fs::read_to_string(bot).with_context(|| bot.display().to_string())?)?;
    let pnl: Vec<(NaiveDate, f64)> = r["daily_pnl"].as_array().context("daily_pnl")?.iter().map(|x| Ok((x[0].as_str().context("day")?.parse()?, x[1].as_f64().context("result")?))).collect::<Result<_>>()?;
    let of: std::collections::BTreeMap<NaiveDate, f64> = net.iter().copied().collect();
    let (mut own, mut together) = (vec![], vec![]);
    for (t, (d, x)) in pnl.iter().enumerate().skip(60) {
        if let (Some(u), Some(n)) = (usual(pnl[..t].iter().rev().map(|x| Some(x.1))), of.get(d)) {
            own.push((x / u, *n));
            together.push(x / u + n);
        }
    }
    let (a, b): (Vec<f64>, Vec<f64>) = own.iter().copied().unzip();
    let corr = { let (ma, mb) = (mean(&a), mean(&b)); own.iter().map(|x| (x.0 - ma) * (x.1 - mb)).sum::<f64>() / (a.iter().map(|x| (x - ma).powi(2)).sum::<f64>() * b.iter().map(|x| (x - mb).powi(2)).sum::<f64>()).sqrt() };
    println!("  with the day-trading program on the NQ and the ES (correlation {corr:+.2}), 2019 to 8 July 2026, daily results");
    report["with_day_trading"] = json!({"correlation": corr, "nights": say("the nights alone, same days", &b), "day_trading": say("the program alone", &a), "together": say("one unit of each", &together)});

    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?).with_context(|| out.display().to_string())?;
    println!("\nwritten: {}   ({} days a year in the Sharpe ratios)", out.display(), YEAR);
    Ok(())
}
