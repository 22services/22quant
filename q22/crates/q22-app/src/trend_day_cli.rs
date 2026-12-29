//! Addendum BC: the trend of the day on twelve markets, and what it adds in FTMO's accounts to the six instruments held all day.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::clock::{weekdays, Series, Side, STEP};
use q22_research::nights::{sizes, ALL_DAY};
use q22_research::payer_days::Position;
use q22_research::trend_day::{positions, result, trades, Trade, MARKETS, PAST};
use serde_json::{json, Value};

use crate::clock_cli::{accounts, prices, say, t_of, yes, Spreads, COMMISSION, DOLLAR_FIRST, POLICIES};
use crate::ftmo_costs::CONVERSION;
use crate::macro_cli::{mean, sharpe, TABLE, YEAR};
use crate::nights_cli::{largest, moved_by, together, walk, Costs, Prices, LISTED};

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const FROM: NaiveDate = date(2010, 6, 7);
const TO: NaiveDate = date(2026, 11, 30);
/// From here on every market has prices.
const ALL: NaiveDate = date(2020, 1, 1);
/// Last day before the summer in which everybody could read the paper.
const PAPER: NaiveDate = date(2024, 5, 31);

/// Shares, metals and oil, currencies.
const CLASS: [usize; 12] = [0, 0, 0, 0, 0, 1, 0, 1, 1, 2, 2, 2];
const CLASSES: [&str; 3] = ["shares", "metals and oil", "currencies"];
const UNSEEN: [usize; 10] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
/// A trade costs at most 1% of a usual day (Addendum AZ, part 1): those not yet seen, and with the two American indices.
const CHEAP: [usize; 4] = [2, 3, 4, 5];
const CHEAP_ALL: [usize; 6] = [0, 1, 2, 3, 4, 5];
const FOREX: [usize; 3] = [9, 10, 11];
/// Not priced in dollars.
const CONVERTED: [usize; 5] = [2, 3, 4, 6, 11];

type Days = Vec<(NaiveDate, Vec<Position>)>;

/// One side of a trade: a share of the amount, or for a currency a commission and a price.
#[derive(Clone, Copy, Default)]
struct Paid {
    share: f64,
    forex: Side,
}

struct World {
    s: Vec<Series>,
    dollar_first: Vec<bool>,
    days: Vec<NaiveDate>,
    /// what a side costs at each look of each market; spread and slippage once and twice as large
    paid: [Vec<Vec<Paid>>; 2],
    /// trades of each market on each day
    trades: Vec<Vec<Option<Vec<Trade>>>>,
    hold: Days,
    /// changes of contract of each market
    changes: Vec<Vec<(i64, f64)>>,
}

/// Trades of the twelve markets, worked out at the same time.
fn all(s: &[Series], changes: &[Vec<(i64, f64)>], days: &[NaiveDate], past: usize, shift: i64) -> Vec<Vec<Option<Vec<Trade>>>> {
    std::thread::scope(|t| {
        let h: Vec<_> = (0..4).map(|w| t.spawn(move || MARKETS.iter().skip(w).step_by(4).map(|m| trades(&s[m.pair], m, days, past, shift, &changes[m.pair])).collect::<Vec<_>>())).collect();
        let parts: Vec<Vec<_>> = h.into_iter().map(|h| h.join().unwrap()).collect();
        (0..MARKETS.len()).map(|i| parts[i % 4][i / 4].clone()).collect()
    })
}

impl World {
    fn load(data: &Path, minutes: &Path, table: &Path) -> Result<World> {
        let (first, cfd, fx) = std::thread::scope(|t| {
            let a = t.spawn(|| Prices::load(data, minutes));
            let b = ["AUS200", "XAGUSD", "USOIL"].map(|x| t.spawn(move || Series::load(&data.join(format!("{x}_cfd.csv")))));
            let c = t.spawn(|| prices(data, 3, false));
            anyhow::Ok((a.join().unwrap()?, b.into_iter().map(|h| h.join().unwrap()).collect::<Result<Vec<_>>>()?, c.join().unwrap()?))
        })?;
        let (mut s, mut changes) = (first.s, first.changes);
        // the six held all day, as Addendum BB left them
        let c = Costs::new(table, &LISTED, &s)?;
        let hold = crate::nights_cli::Book::new(&s, &ALL_DAY, FROM, TO, 0).held(Some(&c.of(&ALL_DAY, 1.0)));
        s.extend(cfd);
        let names: Vec<&str> = LISTED.into_iter().chain(["AUS200.cash", "XAGUSD", "USOIL.cash"]).collect();
        let c = Costs::new(table, &names, &s)?;
        let sp = Spreads(&fx);
        let of = |worse: f64| -> Vec<Vec<Paid>> {
            MARKETS.iter().map(|m| m.looks(TO).into_iter().map(|h| match m.pair.checked_sub(names.len()) {
                None => Paid { share: c.side(m.pair, h, worse), ..Default::default() },
                Some(p) => Paid { forex: Side { commission: COMMISSION, price: sp.price(p, h, worse) }, ..Default::default() },
            }).collect()).collect()
        };
        let paid = [of(1.0), of(2.0)];
        s.extend(fx);
        anyhow::ensure!(MARKETS.iter().enumerate().all(|(i, m)| m.pair == i) && s.len() == MARKETS.len(), "a market for each series");
        let days = weekdays(FROM, TO);
        changes.resize(s.len(), vec![]);
        let trades = all(&s, &changes, &days, PAST, 0);
        let dollar_first = (0..s.len()).map(|i| i >= names.len() && DOLLAR_FIRST[i - names.len()]).collect();
        Ok(World { s, dollar_first, days, paid, trades, hold, changes })
    }

    /// In and out; the conversion is taken with the way out.
    fn cost(&self, m: usize, t: &Trade, twice: bool) -> [f64; 2] {
        let p = &self.paid[twice as usize][m];
        let f = self.dollar_first[m];
        let mut c = [0, 1].map(|i| { let x = p[t.k[i]]; x.share + x.forex.of(t.p[i], f) });
        if CONVERTED.contains(&m) {
            c[1] += CONVERSION * q22_research::payer_days::gain(t.p[0], t.p[1], f).abs();
        }
        c
    }

    fn worth(&self, v: &Days) -> Vec<(NaiveDate, f64)> {
        v.iter().map(|(d, p)| (*d, p.iter().map(|x| x.gross(self.dollar_first[x.pair]) - x.costs()).sum())).collect()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pay {
    Nothing,
    Ftmo,
    Twice,
}

/// One unit of risk a day in the trend of some markets.
fn book(w: &World, of: &[Vec<Option<Vec<Trade>>>], markets: &[usize], pay: Pay) -> Days {
    let r: Vec<Vec<Option<f64>>> = (0..w.days.len()).map(|d| markets.iter().map(|&m| of[m][d].as_ref().and_then(|v| result(v, w.dollar_first[m]))).collect()).collect();
    let class: Vec<usize> = markets.iter().map(|&m| CLASS[m]).collect();
    sizes(&r, &class).into_iter().enumerate().filter_map(|(d, size)| {
        let size = size?;
        Some((w.days[d], markets.iter().zip(size).filter(|x| x.1 != 0.0).flat_map(|(&m, a)| {
            positions(of[m][d].as_deref().unwrap_or_default(), m, a, |t| if pay == Pay::Nothing { [0.0; 2] } else { w.cost(m, t, pay == Pay::Twice) })
        }).collect()))
    }).collect()
}

fn cut<T: Clone>(v: &[(NaiveDate, T)], from: NaiveDate, to: NaiveDate) -> Vec<(NaiveDate, T)> {
    v.iter().filter(|x| (from..=to).contains(&x.0)).cloned().collect()
}
fn between(v: &[(NaiveDate, f64)], from: NaiveDate, to: NaiveDate) -> Vec<f64> {
    v.iter().filter(|x| (from..=to).contains(&x.0)).map(|x| x.1).collect()
}

/// `q22 trend-day --check`: days with a full session, the same day seen in two sources, and the costs. No result is shown.
fn check(w: &World, second: &Series) -> Value {
    println!("DATA. Weekdays with a price at every look, by year:");
    println!("        {}", MARKETS.map(|m| format!("{:>7}", m.name)).join(""));
    let mut cover = json!({});
    // a day counts when the rule could decide: the fourteen before it are known too
    for y in 2010..=2026 {
        let n: Vec<usize> = w.trades.iter().map(|t| w.days.iter().zip(t).filter(|x| x.0.year() == y && x.1.is_some()).count()).collect();
        println!("   {y} {}", n.iter().map(|n| format!("{n:>7}")).collect::<String>());
        cover[y.to_string()] = json!(n);
    }
    let days = weekdays(date(2020, 1, 1), date(2026, 7, 9));
    let of = |s: &Series, c: &[(i64, f64)]| trades(s, &MARKETS[0], &days, PAST, 0, c);
    let (a, b) = (of(&w.s[0], &w.changes[0]), of(second, &[]));
    let both: Vec<_> = a.iter().zip(&b).filter_map(|(a, b)| Some((a.as_ref()?, b.as_ref()?))).collect();
    let same = both.iter().filter(|(a, b)| a.iter().map(|t| (t.side, t.k)).eq(b.iter().map(|t| (t.side, t.k)))).count();
    println!("\nTWO SOURCES. The S&P 500 of the futures and of Exness, 2020 to 9 July 2026: the same decisions all day long on {same} of {} days ({:.0}%)", both.len(), 100.0 * same as f64 / both.len() as f64);
    println!("\nCOSTS at FTMO. Basis points of a trade in and out, average over the looks at which the rule traded since 2020; trades a day; a usual day of the rule there, before costs");
    let from = w.days.partition_point(|d| *d < ALL);
    let mut costs = vec![];
    for (m, k) in MARKETS.iter().enumerate() {
        let v: Vec<&Trade> = w.trades[m][from..].iter().flatten().flatten().collect();
        let days = w.trades[m][from..].iter().flatten().count();
        let c = mean(&v.iter().map(|t| 1e4 * w.cost(m, t, false).iter().sum::<f64>()).collect::<Vec<_>>());
        let r: Vec<f64> = w.trades[m][from..].iter().flatten().filter_map(|v| result(v, w.dollar_first[m])).collect();
        let usual = 1e4 * (r.iter().map(|x| x * x).sum::<f64>() / r.len() as f64).sqrt();
        println!("   {:<7} {:<15} {c:>6.2} bp   {:.2} trades a day   usual day {usual:>4.0} bp   one day's trades cost {:.1}% of it", k.name, CLASSES[CLASS[m]], v.len() as f64 / days as f64, 100.0 * c * v.len() as f64 / days as f64 / usual);
        costs.push(json!({"market": k.name, "trade_bp": c, "trades_a_day": v.len() as f64 / days as f64, "usual_day_bp": usual}));
    }
    json!({"days": cover, "same_decisions": [same, both.len()], "costs": costs})
}

/// A market by itself: basis points a trade, and each day's sum (days without a trade are nothing).
fn market(w: &World, of: &[Vec<Option<Vec<Trade>>>], m: usize, from: NaiveDate, to: NaiveDate, side: Option<f64>) -> Option<Value> {
    let (mut g, mut c, mut day, mut net) = (vec![], vec![], vec![], vec![]);
    for (_, v) in w.days.iter().zip(&of[m]).filter(|x| (from..=to).contains(x.0)) {
        let Some(v) = v else { continue };
        let (mut a, mut b) = (0.0, 0.0);
        for t in v.iter().filter(|t| side.is_none_or(|s| s == t.side)) {
            let (r, k) = (1e4 * t.side * q22_research::payer_days::gain(t.p[0], t.p[1], w.dollar_first[m]), 1e4 * w.cost(m, t, false).iter().sum::<f64>());
            g.push(r);
            c.push(k);
            a += r;
            b += r - k;
        }
        day.push(a);
        net.push(b);
    }
    if g.is_empty() {
        return None;
    }
    println!("   {:<7} {:<7} {:>5} days {:>5} trades  {:>+6.2} bp each   Sharpe {:>+5.2} (t {:>+5.2})   cost {:>5.2}   after {:>+6.2} bp   Sharpe {:>+5.2} (t {:>+5.2})", MARKETS[m].name, side.map_or("", |s| if s > 0.0 { "bought" } else { "sold" }), day.len(), g.len(), mean(&g), sharpe(&day), t_of(&day), mean(&c), mean(&g) - mean(&c), sharpe(&net), t_of(&net));
    Some(json!({"market": MARKETS[m].name, "days": day.len(), "trades": g.len(), "gross_bp": mean(&g), "sharpe_gross": sharpe(&day), "t_gross": t_of(&day), "cost_bp": mean(&c), "net_bp": mean(&g) - mean(&c), "sharpe_net": sharpe(&net), "t_net": t_of(&net)}))
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (mean(a), mean(b));
    a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum::<f64>() / (a.iter().map(|x| (x - ma).powi(2)).sum::<f64>() * b.iter().map(|x| (x - mb).powi(2)).sum::<f64>()).sqrt()
}

pub fn run(data: &Path, minutes: &Path, table: &Path, calendars: &Path, only_check: bool, out: &Path) -> Result<()> {
    let w = &World::load(data, minutes, table)?;
    let mut report = json!({"check": check(w, &Series::load(&data.join("US500_cfd.csv"))?)});
    if only_check {
        return Ok(());
    }
    let of = &w.trades;

    println!("\nGATE 1. The ten markets where this rule had never been tried, one book, 2020 to November 2026, before costs");
    let gross = w.worth(&book(w, of, &UNSEEN, Pay::Nothing));
    report["gate1"]["all"] = say("ten markets", &between(&gross, ALL, TO));
    for (c, name) in CLASSES.iter().enumerate() {
        let k: Vec<usize> = UNSEEN.into_iter().filter(|m| CLASS[*m] == c).collect();
        report["gate1"][name] = say(&format!("  {name} alone"), &between(&w.worth(&book(w, of, &k, Pay::Nothing)), ALL, TO));
    }
    let gate1 = t_of(&between(&gross, ALL, TO)) >= 1.65;
    println!("  gate 1 (t at least 1.65): {}", yes(gate1));

    println!("\nGATE 2. The same after FTMO's costs");
    let mut judge = |key: &str, markets: &[usize], bar: f64| {
        let net = w.worth(&book(w, of, markets, Pay::Ftmo));
        for (name, a, z) in [("2020-2026", ALL, TO), ("before the paper", ALL, PAPER), ("since June 2024", date(2024, 6, 1), TO)] {
            report[key][name] = say(&format!("after costs, {name}"), &between(&net, a, z));
        }
        report[key]["costs_twice"] = say("spread and slippage twice as large", &between(&w.worth(&book(w, of, markets, Pay::Twice)), ALL, TO));
        t_of(&between(&net, ALL, TO)) >= bar && mean(&between(&net, ALL, PAPER)) > 0.0 && mean(&between(&net, date(2024, 6, 1), TO)) > 0.0
    };
    let gate2 = judge("gate2", &UNSEEN, 2.0);
    println!("  gate 2 (t at least 2, both periods above zero): {}", yes(gate2));
    let second = !gate2 && {
        println!("\nSECOND TRY. Only the markets where a trade costs at most 1% of a usual day: GER40, UK100, JP225, gold");
        let ok = judge("second_try", &CHEAP, 2.3);
        println!("  second try (t at least 2.3, both periods above zero): {}", yes(ok));
        ok
    };

    println!("\nFOREX, the three pairs as one book");
    let fx = [Pay::Nothing, Pay::Ftmo].map(|p| w.worth(&book(w, of, &FOREX, p)));
    for (name, a, z) in [("2012-2026", FROM, TO), ("2012-2019", FROM, date(2019, 12, 31)), ("2020-2026", ALL, TO)] {
        report["forex"]["gross"][name] = say(&format!("before costs, {name}"), &between(&fx[0], a, z));
        report["forex"]["net"][name] = say(&format!("after costs, {name}"), &between(&fx[1], a, z));
    }
    let forex = t_of(&between(&fx[1], FROM, TO)) >= 2.0;
    println!("  forex good on this account (t at least 2 after costs): {}", yes(forex));

    let markets: Vec<usize> = if gate2 { (0..MARKETS.len()).collect() } else { CHEAP_ALL.to_vec() };
    println!("\nGATE 3. With the six instruments held all day, 2020 to November 2026, after costs. The trend: {}", markets.iter().map(|m| MARKETS[*m].name).collect::<Vec<_>>().join(", "));
    let trend = book(w, of, &markets, Pay::Ftmo);
    let mix = cut(&together(&[&w.hold, &trend], &w.dollar_first), ALL, TO);
    let same: std::collections::BTreeSet<NaiveDate> = mix.iter().map(|x| x.0).collect();
    let on = |v: &Days| -> Days { v.iter().filter(|x| same.contains(&x.0)).cloned().collect() };
    let (hold, alone) = (on(&w.hold), on(&trend));
    let [a, b, c] = [&hold, &alone, &mix].map(|v| w.worth(v).iter().map(|x| x.1).collect::<Vec<_>>());
    report["gate3"] = json!({"hold": say("held all day", &a), "trend": say("the trend", &b), "both": say("one unit of each", &c), "correlation": correlation(&a, &b), "days": a.len()});
    println!("   correlation {:+.2}", correlation(&a, &b));
    let gate3 = sharpe(&c) > sharpe(&a);
    println!("  gate 3 (better than held all day alone): {}", yes(gate3));

    println!("\nGATE 4. THE ACCOUNTS, two years each, after costs and fee. In the order of the days (one started every week) / on quarters drawn at random");
    println!("  held all day, alone");
    report["accounts"]["hold"] = accounts(&walk(&w.s, &hold, &w.dollar_first), &POLICIES);
    println!("  held all day and the trend");
    report["accounts"]["both"] = accounts(&walk(&w.s, &mix, &w.dollar_first), &POLICIES);
    let ev = |book: &str, how: &str| report["accounts"][book][POLICIES[0].0.name]["half of it"][how]["ev"].as_f64().unwrap_or(f64::NAN);
    let gate4 = ["in_order", "at_random"].iter().all(|how| ev("both", how) > 0.0 && ev("both", how) > ev("hold", how));
    println!("  gate 4 (Instant with half of the average: above zero and better than held all day alone; both ways of drawing the days): {}", yes(gate4));
    let (d, m) = largest(&mix, POLICIES[0].1.risk);
    println!("   largest sum of positions held at once in Instant: {m:.1} times the account, on {d}");
    report["largest_exposure"] = json!({"day": d.to_string(), "times_the_account": m});
    report["gates"] = json!({"never_tried": gate1, "after_costs": gate2, "second_try": second, "forex": forex, "adds": gate3, "instant": gate4});

    println!("\nDESCRIBED ONLY");
    for (name, a, z) in [("all years", FROM, TO), ("2020 to May 2024", ALL, PAPER), ("since June 2024", date(2024, 6, 1), TO)] {
        println!("  each market, {name}");
        report["markets"][name] = (0..MARKETS.len()).filter_map(|m| market(w, of, m, a, z, None)).collect();
    }
    println!("  bought and sold, since 2020");
    report["sides"] = (0..MARKETS.len()).flat_map(|m| [1.0, -1.0].map(|s| (m, s))).filter_map(|(m, s)| market(w, of, m, ALL, TO, Some(s)).map(|mut v| { v["side"] = json!(s); v })).collect();
    for (name, m) in [("ten markets", UNSEEN.to_vec()), ("all twelve", (0..12).collect()), ("the six cheapest", CHEAP_ALL.to_vec())] {
        let [g, n] = [Pay::Nothing, Pay::Ftmo].map(|p| w.worth(&book(w, of, &m, p)));
        println!("  {name}, by year before / after costs: {}", (2010..=2026).filter_map(|y| {
            let [g, n] = [&g, &n].map(|v| between(v, date(y, 1, 1), date(y, 12, 31)));
            if g.is_empty() {
                return None;
            }
            report["years"][name][y.to_string()] = json!({"gross": g.iter().sum::<f64>() * TABLE, "net": n.iter().sum::<f64>() * TABLE, "days": g.len()});
            Some(format!("{y} {:+.0}/{:+.0}%", g.iter().sum::<f64>() * TABLE, n.iter().sum::<f64>() * TABLE))
        }).collect::<Vec<_>>().join("  "));
    }
    println!("  another memory of the noise, ten markets since 2020, before / after costs");
    for past in [5, 10, 20, 30, 60, 90] {
        let v = all(&w.s, &w.changes, &w.days, past, 0);
        let [g, n] = [Pay::Nothing, Pay::Ftmo].map(|p| between(&w.worth(&book(w, &v, &UNSEEN, p)), ALL, TO));
        println!("   {past:>2} sessions: Sharpe {:+.2} / {:+.2}", sharpe(&g), sharpe(&n));
        report["memory"][past.to_string()] = json!({"gross": sharpe(&g), "net": sharpe(&n)});
    }
    println!("  the timetable moved, ten markets since 2020, before costs (0 = the home hours)");
    let line: Vec<String> = (-8..=8).map(|h| {
        let g = between(&w.worth(&book(w, &if h == 0 { of.clone() } else { all(&w.s, &w.changes, &w.days, PAST, h * 6 * STEP) }, &UNSEEN, Pay::Nothing)), ALL, TO);
        report["clock"][(30 * h).to_string()] = json!({"sharpe": sharpe(&g), "days": g.len()});
        format!("{:+.1} h {:+.2}", h as f64 / 2.0, sharpe(&g))
    }).collect();
    println!("   {}", line.join("   "));

    println!("  with the forex of Addendum BA");
    let (seven, fx_days) = crate::payer_days_cli::seven(data, calendars)?;
    let s: Vec<Series> = w.s.iter().cloned().chain(seven).collect();
    let f: Vec<bool> = w.dollar_first.iter().copied().chain(DOLLAR_FIRST).collect();
    let fx_days = moved_by(&fx_days, w.s.len());
    for (key, books) in [("hold_and_forex", vec![&w.hold, &fx_days]), ("all_three", vec![&w.hold, &trend, &fx_days])] {
        let v = cut(&together(&books.iter().map(|b| b.as_slice()).collect::<Vec<_>>(), &f), ALL, TO);
        let x = walk(&s, &v, &f);
        report["with_forex"][key] = json!({"book": say(if key == "all_three" { "held all day, trend and forex" } else { "held all day and forex" }, &x.iter().map(|d| d.net).collect::<Vec<_>>()), "accounts": accounts(&x, &POLICIES[..1])});
    }

    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?).with_context(|| out.display().to_string())?;
    println!("\nwritten: {}   ({} days a year in the Sharpe ratios)", out.display(), YEAR);
    Ok(())
}
