//! Addendum BE: the book for FTMO's Instant account, US100 alone, held all day and followed when it leaves its usual noise. What it was worth
//! (`instant-study`), and the plan of the day with the count of the days that judge it (`instant-today`).

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use chrono_tz::Europe::Paris;
use q22_research::clock::{legs, weekdays, Series, Trade, STEP};
use q22_research::crypto_trend::{resample, Rng};
use q22_research::ftmo::Under;
use q22_research::nights::{sizes, usual, ALL_DAY};
use q22_research::trend_day::{result, seen, trades, Market, MARKETS, PAST};
use serde_json::{json, Value};

use crate::cheapest_cli::{between, story, worth, World, PERIODS, TO};
use crate::clock_cli::{accounts, say, t_of, POLICIES};
use crate::macro_cli::{deepest, mean, sharpe, TABLE};
use crate::nights_cli::{largest, walk};

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
/// The first day that judges the book.
const NEW: NaiveDate = date(2026, 12, 30);
/// US100's spread on FTMO's page at the two hours of HELD, points: 00:05 on 30 December 2026, in the first seconds, and 22:45 the evening before; its
/// price then (Addendum BE).
const SPREAD: [f64; 2] = [2.93, 2.03];
const PRICE: f64 = 27_750.0;
/// A purchase and a sale of HELD, as shares of the amount: half of the spread of that hour, and half as much again for slippage.
const SIDES: [f64; 2] = [0.75 * SPREAD[0] / PRICE, 0.75 * SPREAD[1] / PRICE];
/// In and out, slippage included, as shares of the amount: HELD, and FOLLOWED with the spread of a morning (Addendum BD).
const COST: [f64; 2] = [SIDES[0] + SIDES[1], 1.10e-4];
/// The purchase of the night waits while the spread alone is above this share of the price (Addendum BE).
const DEAR: f64 = 1.10e-4;
/// How much one lot of US100.cash is worth, in dollars a point (https://ftmo.com/en/symbols/).
const LOT: f64 = 1.0;
/// How long the purchase of the night may wait for a usual spread, seconds: so far waiting has cost nothing that can be told from luck (Addendum BE).
const WAIT: i64 = 600;

/// Bought at 18:05 the evening before, sold at 16:45, New York.
fn held() -> Trade {
    Trade { name: "US100 held all day", pair: 0, ..ALL_DAY[1] }
}
fn market() -> Market {
    Market { pair: 0, ..MARKETS[1] }
}

/// Results of both trades of a day before costs, as shares of the amount, and what they cost.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Day {
    d: NaiveDate,
    r: [Option<f64>; 2],
    cost: [f64; 2],
}

/// Amount of each trade for a day of one unit of risk, known before the day: one unit each, their sum brought back to one unit by its own past.
/// The last one is for the day after the last.
fn amounts(v: &[Day]) -> Vec<Option<[f64; 2]>> {
    let of = |i: usize| sizes(&v.iter().map(|x| vec![x.r[i]]).chain([vec![None]]).collect::<Vec<_>>(), &[0]);
    let mut sums: Vec<f64> = vec![];
    of(0).iter().zip(&of(1)).enumerate().map(|(t, (a, b))| {
        let w = [a.as_ref()?[0], b.as_ref()?[0]];
        let u = usual(sums.iter().rev().map(|x| Some(*x))).filter(|_| sums.len() >= 60);
        if let Some(x) = v.get(t) {
            sums.push(w.iter().zip(&x.r).map(|(w, r)| w * r.unwrap_or(0.0)).sum());
        }
        u.map(|u| w.map(|w| w / u))
    }).collect()
}

/// After costs, in units of risk. `lag`: the sizes are that many days old.
fn net(v: &[Day], lag: usize) -> Vec<(NaiveDate, f64)> {
    let w = amounts(v);
    v.iter().enumerate().filter_map(|(t, x)| Some((x.d, w[t.checked_sub(lag)?]?.iter().enumerate().map(|(i, w)| w * (x.r[i].unwrap_or(0.0) - x.cost[i])).sum()))).collect()
}

/// The days from `after` on that these prices cover to the evening.
fn days_of(s: &Series, after: NaiveDate, until: NaiveDate) -> Vec<Day> {
    let all = weekdays(after - chrono::Days::new(45), until);
    let l = legs(std::slice::from_ref(s), &[held()], &all, 0);
    let f = trades(s, &market(), &all, PAST, 0, &[]);
    let Some(last) = l.iter().rposition(|x| x[0].is_some()) else { return vec![] };
    (0..=last).filter(|&i| all[i] > after).map(|i| {
        let t = f[i].as_deref().unwrap_or_default();
        Day { d: all[i], r: [l[i][0].map(|x| x.r), result(t, false)], cost: [if l[i][0].is_some() { COST[0] } else { 0.0 }, COST[1] * t.len() as f64] }
    }).collect()
}

fn write(file: &Path, v: &[Day]) -> Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(file)?);
    writeln!(f, "date,held,held_cost,followed,followed_cost")?;
    let of = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:.8}"));
    for x in v {
        writeln!(f, "{},{},{:.8},{},{:.8}", x.d, of(x.r[0]), x.cost[0], of(x.r[1]), x.cost[1])?;
    }
    Ok(f.flush()?)
}
fn read(file: &Path) -> Result<Vec<Day>> {
    std::fs::read_to_string(file).with_context(|| file.display().to_string())?.lines().skip(1).map(|l| {
        let v: Vec<&str> = l.split(',').collect();
        anyhow::ensure!(v.len() == 5, "{l}");
        let n = |i: usize| if v[i].is_empty() { Ok(None) } else { v[i].parse::<f64>().map(Some) };
        Ok(Day { d: v[0].parse()?, r: [n(1)?, n(3)?], cost: [n(2)?.unwrap_or(0.0), n(4)?.unwrap_or(0.0)] })
    }).collect()
}

/// Sum of each calendar year, in % of an account whose usual year moves by 10%.
fn by_year(v: &[(NaiveDate, f64)]) -> Vec<(i32, f64)> {
    let mut y = std::collections::BTreeMap::new();
    for (d, x) in v {
        *y.entry(d.year()).or_insert(0.0) += x * TABLE;
    }
    y.into_iter().collect()
}

/// Addendum BE's bounds: weekdays at each look, and the t that proves the book.
fn looks() -> Vec<usize> {
    (2..=10).map(|h| (h as f64 * 130.5).round() as usize).collect()
}
fn bar(n: usize) -> f64 {
    1.85 * (1305.0 / n as f64).powf(0.25)
}

/// How often a book like this one gets each verdict when `kept` of its average is real. Its own days, in stretches of `block` on average.
fn verdicts(x: &[f64], kept: f64, block: usize) -> [f64; 3] {
    const PATHS: usize = 20_000;
    let off = (1.0 - kept) * mean(x);
    let (mut rng, mut n) = (Rng(22), [0usize; 3]);
    for _ in 0..PATHS {
        let day: Vec<f64> = resample(x.len(), 1305, block, &mut rng).into_iter().map(|i| x[i] - off).collect();
        let end = looks().into_iter().find_map(|n| match t_of(&day[..n]) {
            t if t >= bar(n) => Some(0),
            t if t <= -1.5 => Some(1),
            _ => None,
        });
        n[end.unwrap_or(2)] += 1;
    }
    n.map(|n| 100.0 * n as f64 / PATHS as f64)
}

/// `q22 instant-study`: described only, nothing is chosen from it.
pub fn study(data: &Path, minutes: &Path, table: &Path, days: &Path, out: &Path) -> Result<()> {
    let mut w = World::load(data, minutes, table)?;
    w.read = Some(SIDES);
    let all = Some(1.0);
    let mut report = json!({});
    println!("US100 ALONE after FTMO's costs, June 2010 to November 2026 (Addendum BE; nothing is chosen from it)");
    let (l, f) = (legs(&w.s, &w.hold[..1], &w.days, 0), &w.followed[0]);
    let v: Vec<Day> = w.days.iter().zip(l.iter().zip(f)).map(|(d, (l, f))| {
        let t = f.as_deref().unwrap_or_default();
        Day { d: *d, r: [l[0].map(|x| x.r), result(t, false)], cost: [if l[0].is_some() { COST[0] } else { 0.0 }, COST[1] * t.len() as f64] }
    }).collect();
    write(days, &v)?;
    let v = read(days)?;
    let both = w.both(&[0], 0, all);
    println!("   a trade in and out costs {:.2} basis points held, {:.2} followed", 1e4 * COST[0], 1e4 * COST[1]);
    report["cost_bp"] = json!(COST.map(|c| 1e4 * c));
    // the file and the short code of the daily command give the book of Addendum BD at these costs
    let (a, b) = (worth(&both), net(&v, 0));
    anyhow::ensure!(a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 5e-3), "not the book of Addendum BD");
    let off = a.iter().zip(&b).map(|(a, b)| a.1 - b.1).sum::<f64>() / a.len() as f64;
    anyhow::ensure!(off.abs() < 1e-4, "the two programs do not take the same costs: {off}");
    println!("   the daily command's own sizes against the program of BD: {} days, largest difference {:.4} of a usual day", a.len(), a.iter().zip(&b).map(|(a, b)| (a.1 - b.1).abs()).fold(0.0, f64::max));
    for (name, from, to) in PERIODS {
        report["both"][name] = say(&format!("held and followed, {name}"), &between(&a, from, to));
    }
    let years = by_year(&a);
    println!("   by year, % at 10% volatility: {}", years.iter().map(|(y, r)| format!("{y} {r:+.1}")).collect::<Vec<_>>().join("  "));
    report["years"] = json!(years);
    let times = |k: f64| net(&v.iter().map(|x| Day { cost: x.cost.map(|c| k * c), ..*x }).collect::<Vec<_>>(), 0);
    report["before_costs"] = say("the same, before costs", &between(&times(0.0), a[0].0, TO));
    report["costs_twice"] = say("the same, costs twice as large", &between(&times(2.0), a[0].0, TO));
    let old = net(&v, 1);
    report["sizes_a_day_old"] = say("the same, sizes one day old", &between(&old, a[0].0, TO));

    println!("\nTHE ACCOUNTS, two years each, after costs and fee: the days in their order / quarters drawn at random");
    for (key, name, days) in [("both", "held and followed", both.clone()), ("followed", "followed only: an evening's work, no night order", w.followed(&[0], 0, all)), ("held", "held only", w.held(&[0], 0, all))] {
        println!("  {name}");
        for (part, from, to) in PERIODS {
            report["parts"][key][part] = say(part, &between(&worth(&days), from, to));
        }
        let s = walk(&w.s, &days, &[false; 4]);
        report["accounts"][key] = accounts(&s, &POLICIES);
        println!("   Instant with half of the average");
        report["story"][key] = story(&s, &POLICIES[0].0, &POLICIES[0].1, 0.5);
        let (d, m) = largest(&days, POLICIES[0].1.risk);
        println!("   largest sum of positions held at once in Instant: {m:.1} times the account, on {d}");
        report["largest_exposure"][key] = json!(m);
    }

    println!("\nHOW OFTEN the forward test says what, from the book's own days: drawn one by one / in stretches of a quarter");
    let x: Vec<f64> = a.iter().map(|x| x.1).collect();
    for (key, name, kept) in [("none", "no edge", 0.0), ("half", "half of what was measured", 0.5), ("whole", "all of it", 1.0)] {
        let (p, q) = (verdicts(&x, kept, 1), verdicts(&x, kept, 65));
        println!("   {name:<28} true Sharpe {:.2}:   proven {:.1} / {:.1}%   dead {:.1} / {:.1}%   open after five years {:.1} / {:.1}%", kept * sharpe(&x), p[0], q[0], p[1], q[1], p[2], q[2]);
        report["verdicts"][key] = json!({"sharpe": kept * sharpe(&x), "one_by_one": {"proven": p[0], "dead": p[1], "open": p[2]}, "in_stretches": {"proven": q[0], "dead": q[1], "open": q[2]}});
    }

    println!("\nA SECOND SOURCE: the same days and hours (held 00:35 to 21:55 in Paris), 2020 to November 2026");
    (w.hold[0].from, w.hold[0].to) = (w.hold[1].from, w.hold[1].to);
    for (key, name) in [("future", "the future"), ("cfd", "Exness's own CFD")] {
        if key == "cfd" {
            w.s[0] = Series::load(&data.join("USTEC_cfd_2020.csv"))?;
            w.followed[0] = trades(&w.s[0], &w.trend[0], &w.days, PAST, 0, &[]);
        }
        let from = date(2020, 7, 1);
        println!("  {name}");
        for (part, v) in [("held", w.held(&[0], 0, all)), ("followed", w.followed(&[0], 0, all)), ("both", w.both(&[0], 0, all))] {
            report["second_source"][key][part] = say(part, &between(&worth(&v), from, TO));
        }
        let v: Vec<_> = w.both(&[0], 0, all).into_iter().filter(|x| x.0 >= from).collect();
        report["second_source"][key]["accounts"] = accounts(&walk(&w.s, &v, &[false; 4]), &POLICIES[..1]);
    }
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?)?;
    println!("\nwritten: {} and {}", out.display(), days.display());
    Ok(())
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Instant,
    #[value(name = "1-step")]
    OneStep,
    #[value(name = "2-step")]
    TwoStep,
}

/// What the owner says of the account; prices are those of the platform.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct Account {
    /// Which of FTMO's accounts it is
    #[arg(long, value_enum, default_value_t = Kind::Instant)]
    pub account: Kind,
    /// What the account started with, $
    #[arg(long, default_value_t = 100_000.0)]
    pub first: f64,
    /// Balance at the last midnight, $
    #[arg(long)]
    pub balance: Option<f64>,
    /// Highest balance the account has ever had, $: Instant after any closed trade; 1-Step at midnight, since the last payout
    #[arg(long)]
    pub highest: Option<f64>,
    /// Best day since the last payout, $
    #[arg(long)]
    pub best: Option<f64>,
    /// US100's price at 15:30 in Paris
    #[arg(long)]
    pub open: Option<f64>,
    /// US100's price at 22:00 in Paris on the last trading day
    #[arg(long)]
    pub close: Option<f64>,
}

/// Usual distance from the open at each look but the last, from the last full sessions before `d`; the last of them and its close.
fn noise(s: &Series, d: NaiveDate) -> Option<(Vec<f64>, NaiveDate, f64)> {
    let past: Vec<(NaiveDate, Vec<f64>)> = weekdays(d - chrono::Days::new(3 * PAST as u64), d.pred_opt()?).into_iter().rev().filter_map(|d| Some((d, seen(s, &market(), d, 0)?.p))).take(PAST).collect();
    let (last, p) = past.first().filter(|x| past.len() == PAST && (d - x.0).num_days() <= 7)?;
    Some(((0..p.len() - 1).map(|k| past.iter().map(|x| (x.1[k] / x.1[0] - 1.0).abs()).sum::<f64>() / PAST as f64).collect(), *last, *p.last()?))
}

/// The day whose session is not over yet.
fn next_day(now: DateTime<Utc>) -> NaiveDate {
    let d = now.date_naive();
    weekdays(d, d + chrono::Days::new(4)).into_iter().find(|d| held().to.on(*d) > now.timestamp()).unwrap()
}

fn plan(v: &[Day], s: &Series, d: NaiveDate, a: &Account) -> Result<Value> {
    let (c, p) = &POLICIES[a.account as usize];
    let hour = |t: i64| Paris.timestamp_opt(t, 0).unwrap().format("%H:%M").to_string();
    let balance = a.balance.unwrap_or(a.first);
    let highest = a.highest.unwrap_or(balance).max(balance).max(a.first);
    let limit = if c.under == Under::FirstBalance { a.first } else { highest } - c.floor * a.first;
    anyhow::ensure!(balance > limit, "{balance:.0} $ is under the limit of {limit:.0} $: this account is lost");
    let room = (balance - limit) / a.first;
    let k = (room / p.full_at).min(1.0);
    let w = amounts(v).pop().flatten().context("not enough days")?;
    let last = v.last().unwrap().d;
    let (noise, session, close) = noise(s, d).context("no fourteen sessions before this day: prices are missing")?;
    let price = a.open.or(a.close).unwrap_or(close);
    let lots = w.map(|w| (100.0 * k * p.risk * w * a.first / (price * LOT)).floor() / 100.0);
    println!("{}, US100.cash, {}. Hours of Paris. Prices to {last} (Exness's USTEC).", c.name.trim_end_matches(", $100K"), d.format("%A %-d %B %Y"));
    if weekdays(last, d).len() > 3 {
        println!("   CAREFUL: these prices are old, the sizes and the lines with them.");
    }
    println!("   account {balance:.0} $, started with {:.0} $, highest {highest:.0} $: it is lost at {limit:.0} $, {:.1}% away; risk {:.0}% of full, a usual day about {:.0} $", a.first, 100.0 * room, 100.0 * k, k * p.risk * a.first);
    if a.balance.is_none() || a.highest.is_none() {
        println!("   Give --balance and --highest once the account has traded: with less than {:.0}% of room the sizes shrink.", 100.0 * p.full_at);
    }
    println!("\n1. HELD       buy {:.2} lots at {}, sell them at {}", lots[0], hour(held().from.on(d)), hour(held().to.on(d)));
    let (dear, by) = (DEAR * price, hour(held().from.on(d) + WAIT));
    println!("              FTMO's US100 opens at that minute. A spread above {dear:.1} points: wait until it is back under that, and buy at {by} at the latest");
    let ts = market().moments(d);
    println!("2. FOLLOWED   {:.2} lots. Look at these minutes only; out at {} whatever happens", lots[1], hour(*ts.last().unwrap()));
    println!("              over the first line and over the average price since {}: be bought   under the second and under the average: be sold   otherwise: be out", hour(ts[0]));
    println!("              the average: on the 5-minute chart, a simple moving average of the closes over the number of candles given below");
    let open = a.open.unwrap_or(close);
    let (up, down) = (open.max(a.close.unwrap_or(close)), open.min(a.close.unwrap_or(close)));
    if a.open.is_none() || a.close.is_none() {
        println!("              lines are ROUGH until you give FTMO's own prices: --open (at {}) and --close (22:00 of {session}; Exness showed {close:.0})", hour(ts[0]));
    }
    let mut lines = vec![];
    for (t, x) in ts.iter().zip(&noise).skip(1) {
        let candles = (t - ts[0]) / STEP;
        println!("              {}   bought over {:>8.1}   sold under {:>8.1}   ({:.2}% away)   average of {candles} candles", hour(*t), up * (1.0 + x), down * (1.0 - x), 100.0 * x);
        lines.push(json!({"at": hour(*t), "away": x, "bought_over": up * (1.0 + x), "sold_under": down * (1.0 - x), "candles": candles}));
    }
    println!("\n3. PROTECT    close everything and stop for the day if the account falls to {:.0} $ (FTMO's own limit of the day: {:.0} $)", balance - p.stop * a.first, balance - c.daily * a.first);
    let points = |lots: f64| if lots > 0.0 { p.stop * a.first / (lots * LOT) } else { f64::INFINITY };
    println!("              as an order, not in your head: that is {:.0} points against 1. alone, {:.0} against 1. and 2. on the same side", points(lots[0]), points(lots[0] + lots[1]));
    println!("              everything is closed before 22:50 every day, Friday included; news at a look (often 16:00, the Fed at 20:00): wait until three minutes after it");
    let profit = balance - a.first;
    if !c.steps.is_empty() {
        println!("   TARGET     {} of profit, then the account that pays", c.steps.iter().map(|x| format!("{:.0}%", 100.0 * x)).collect::<Vec<_>>().join(", then "));
    }
    match a.best {
        Some(b) if b > 0.0 => println!("4. PAYOUT     profit {profit:.0} $, best day {b:.0} $: FTMO pays from {:.0} $ of profit on, 14 days after the first trade{}", (b / c.best).max(p.pay_min * a.first), if profit >= (b / c.best).max(p.pay_min * a.first) { ". ASK FOR IT" } else { "" }),
        _ => println!("4. PAYOUT     14 days after the first trade, from {:.0} $ of profit, when the best day (--best) is at most {:.0}% of it. {}", p.pay_min * a.first, 100.0 * c.best, if c.again { "The limit starts again after it" } else { "Ask as soon as it is allowed: the limit never comes back" }),
    }
    if c.under == Under::HighestClose && highest >= a.first * (1.0 + 0.8 * c.floor) {
        println!("   CAREFUL: once the balance has been at {:.0} $, a payout would put the account under its limit. Take the profit before.", a.first * (1.0 + c.floor));
    }
    let x: Vec<f64> = net(v, 0).iter().filter(|x| x.0 >= NEW).map(|x| x.1).collect();
    println!("\nFORWARD TEST (Addendum BE), days from {NEW} on; looks every half-year from 2027-12-31 to 2031-12-31");
    if x.len() < 5 {
        println!("   {} new days: nothing to say yet", x.len());
    } else {
        let (t, n) = (t_of(&x), x.len());
        println!("   {n} new days, {:+.1}% of the account at full risk, deepest {:.1}%, Sharpe {:+.2}, t {t:+.2} (proven at {:.2}, dead at -1.50): {}", 100.0 * p.risk * x.iter().sum::<f64>(), 100.0 * p.risk * deepest(&x), sharpe(&x), bar(n.max(261)), if n < 261 { "too early for a verdict" } else if t >= bar(n) { "PROVEN" } else if t <= -1.5 { "DEAD" } else { "OPEN" });
    }
    println!("   PLAUSIBLE, NOT PROVEN. Plan with half of what was measured.");
    Ok(json!({"day": d, "prices_to": last, "lots": lots, "wait_above": dear, "buy_by": by, "share_of_account": w.map(|w| k * p.risk * w), "lines": lines, "limit": limit, "stop_of_the_day": balance - p.stop * a.first}))
}

/// `q22 instant-today`: fetches the days that are missing and prints the plan.
pub async fn today(days: &Path, prices: &Path, a: &Account, at: Option<DateTime<Utc>>) -> Result<()> {
    let now = at.unwrap_or_else(Utc::now);
    let mut v = read(days)?;
    let last = v.last().context("no days")?.d;
    crate::clock_fetch::recent(prices, "USTEC", last - chrono::Days::new(25), now.date_naive()).await?;
    let s = Series::load(prices)?;
    let d = next_day(now);
    v.extend(days_of(&s, last, d.pred_opt().unwrap()));
    plan(&v, &s, d, a).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use q22_research::evaluation::normal;
    use q22_research::trend_day::follow;

    /// Prices every five minutes around the clock from 1 June 2027 on, 60 days.
    fn series() -> Series {
        let mut rng = Rng(5);
        let (mut s, mut p) = (Series::default(), 20_000.0);
        let start = date(2027, 6, 1).and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        for i in 0..60 * 288 {
            let q = p * (1.0 + 6e-4 * normal(&mut rng));
            s.t.push(start + i * STEP);
            s.v.push([p - 0.5, p + 0.5, p.min(q), p.max(q), q - 0.5, q + 0.5]);
            p = q;
        }
        s
    }

    #[test]
    fn the_plan_of_a_day_is_what_the_backtest_does() {
        let s = series();
        let all = weekdays(date(2027, 6, 1), date(2027, 7, 28));
        let done = trades(&s, &market(), &all, PAST, 0, &[]);
        let mut n = 0;
        for (d, t) in all.iter().zip(&done) {
            let Some(t) = t else { continue };
            // the lines known before the day, and the trades they make
            let (x, before, close) = noise(&s, *d).unwrap();
            assert!(before < *d);
            assert_eq!(&follow(&seen(&s, &market(), *d, 0).unwrap(), &x, close), t);
            n += t.len();
        }
        assert!(n > 10, "{n} trades");
        // days that are added later are the days of the whole series
        let days = days_of(&s, date(2027, 7, 14), date(2027, 7, 28));
        assert_eq!(days.len(), 10);
        for x in &days {
            let i = all.iter().position(|d| *d == x.d).unwrap();
            assert_eq!(x.r[1], result(done[i].as_deref().unwrap(), false));
            assert!((x.cost[1] - COST[1] * done[i].as_ref().unwrap().len() as f64).abs() < 1e-15 && x.cost[0] == COST[0] && x.r[0].is_some());
        }
    }

    #[test]
    fn the_average_can_be_read_on_a_five_minute_chart() {
        let s = series();
        let x = seen(&s, &market(), date(2027, 6, 30), 0).unwrap();
        for k in [1, 5, 12] {
            let end = s.t.partition_point(|t| *t < x.ts[k]);
            let n = ((x.ts[k] - x.ts[0]) / STEP) as usize;
            let own = s.v[end - n..end].iter().map(|v| (v[4] + v[5]) / 2.0).sum::<f64>() / n as f64;
            assert!((own - x.mean[k]).abs() < 1e-6);
        }
    }

    #[test]
    fn sizes_know_only_the_past() {
        let mut rng = Rng(9);
        let v: Vec<Day> = weekdays(date(2024, 1, 1), date(2025, 12, 31)).into_iter().enumerate().map(|(i, d)| Day { d, r: [Some(0.01 * normal(&mut rng)), (i % 3 > 0).then(|| 0.005 * normal(&mut rng))], cost: COST }).collect();
        let w = amounts(&v);
        assert_eq!(w.len(), v.len() + 1);
        assert!(w[100].is_none() && w[200].is_some());
        let mut other = v.clone();
        other[400].r = [Some(0.2), Some(-0.2)];
        let o = amounts(&other);
        assert_eq!(w[..=400], o[..=400]);
        assert!(o[401].unwrap()[0] < w[401].unwrap()[0]);
        // a usual day of about one unit
        let x: Vec<f64> = net(&v, 0).iter().map(|x| x.1).collect();
        let size = (x.iter().map(|x| x * x).sum::<f64>() / x.len() as f64).sqrt();
        assert!((0.85..1.2).contains(&size), "{size}");
    }

    #[test]
    fn lots_and_limits_of_an_account() {
        let s = series();
        let mut rng = Rng(3);
        let v: Vec<Day> = weekdays(date(2026, 1, 1), date(2027, 7, 27)).into_iter().map(|d| Day { d, r: [Some(0.012 * normal(&mut rng)), Some(0.008 * normal(&mut rng))], cost: COST }).collect();
        let d = date(2027, 7, 28);
        let of = |a: Account| plan(&v, &s, d, &Account { first: 50_000.0, open: Some(20_000.0), close: Some(20_100.0), ..a }).unwrap();
        let lots = |x: &Value| x["lots"][0].as_f64().unwrap();
        let full = of(Account::default());
        assert_eq!(full["limit"], 45_000.0);
        assert_eq!(full["stop_of_the_day"], 49_000.0);
        // the night's purchase waits for the spread the tests pay, ten minutes at most
        assert!((full["wait_above"].as_f64().unwrap() - 2.2).abs() < 1e-9);
        assert_eq!(full["buy_by"], "00:15");
        // half of the last 3% left: half the size; the limit hangs under the highest balance
        let half = of(Account { balance: Some(46_750.0), highest: Some(51_000.0), ..Default::default() });
        assert_eq!(half["limit"], 46_000.0);
        assert!((lots(&half) / lots(&full) - 0.5).abs() < 0.03, "{} {}", lots(&half), lots(&full));
        // the lines start from the higher and the lower of the open and the last close
        let l = &full["lines"][3];
        let x = l["away"].as_f64().unwrap();
        assert!((l["bought_over"].as_f64().unwrap() - 20_100.0 * (1.0 + x)).abs() < 1e-6 && (l["sold_under"].as_f64().unwrap() - 20_000.0 * (1.0 - x)).abs() < 1e-6);
        assert_eq!((full["lines"].as_array().unwrap().len(), full["lines"][0]["at"].as_str(), full["lines"][11]["at"].as_str()), (12, Some("16:00"), Some("21:30")));
        assert_eq!((full["lines"][0]["candles"].as_i64(), full["lines"][11]["candles"].as_i64()), (Some(6), Some(72)));
        // the 1-Step takes more risk under the same limit, the 2-Step's limit stays under the first balance
        let one = of(Account { account: Kind::OneStep, highest: Some(51_000.0), ..Default::default() });
        assert_eq!(one["limit"], 46_000.0);
        assert!((lots(&one) / lots(&full) - 1.625).abs() < 0.05);
        let two = of(Account { account: Kind::TwoStep, highest: Some(55_000.0), ..Default::default() });
        assert_eq!(two["limit"], 45_000.0);
        assert!(plan(&v, &s, d, &Account { first: 50_000.0, balance: Some(45_900.0), highest: Some(51_000.0), ..Default::default() }).is_err());
    }

    #[test]
    fn held_pays_the_spreads_of_its_own_hours() {
        // the register's rule: the mean of the two spreads and half of it again, 3.72 points
        assert!((COST[0] * PRICE - 1.5 * (2.93 + 2.03) / 2.0).abs() < 1e-9);
        assert_eq!(COST.map(|c| (1e6 * c).round()), [134.0, 110.0]);
        assert!(SIDES[0] > SIDES[1]);
    }

    #[test]
    fn the_day_that_is_not_over() {
        let t = |s: &str| next_day(s.parse().unwrap());
        assert_eq!(t("2026-12-29T12:00:00Z"), date(2026, 12, 29));
        assert_eq!(t("2026-12-29T21:50:00Z"), date(2026, 12, 30));
        assert_eq!(t("2027-01-01T22:00:00Z"), date(2027, 1, 4));
        assert_eq!(t("2027-01-03T12:00:00Z"), date(2027, 1, 4));
    }
}
