//! Addendum BD: only the instruments where a trade costs FTMO's client at most half a percent of a usual day, held all day (Addendum BB) and
//! followed when they leave their usual noise (Addendum BC).

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::clock::{at, weekdays, City, Hour, Series, Trade, STEP};
use q22_research::ftmo::{bootstrap, less, rolling, Contract, Policy, Session};
use q22_research::nights::{sizes, ALL_DAY};
use q22_research::payer_days::{gain, Position};
use q22_research::trend_day::{self, late, positions, result, trades, Market, MARKETS, PAST};
use serde_json::{json, Value};

use crate::clock_cli::{accounts, say, t_of, yes, HORIZON, POLICIES};
use crate::macro_cli::{mean, TABLE, YEAR};
use crate::nights_cli::{largest, together, walk, Book, Costs, Prices, LISTED};

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
pub const FROM: NaiveDate = date(2010, 6, 7);
pub const TO: NaiveDate = date(2026, 11, 30);
const ALL: NaiveDate = date(2020, 1, 1);
pub const PERIODS: [(&str, NaiveDate, NaiveDate); 4] = [("2010-2026", FROM, TO), ("2010-2018", FROM, date(2018, 12, 31)), ("2019 to May 2024", date(2019, 1, 1), date(2024, 5, 31)), ("since June 2024", date(2024, 6, 1), TO)];

/// The first three are chosen by cost; the fourth is only described.
const CODES: [&str; 4] = ["US100.cash", "US30.cash", "GER40.cash", "US500.cash"];
const THREE: [usize; 3] = [0, 1, 2];
const US30: usize = 1;

pub type Days = Vec<(NaiveDate, Vec<Position>)>;
type Followed = Vec<Option<Vec<trend_day::Trade>>>;

pub struct World {
    pub s: Vec<Series>,
    pub days: Vec<NaiveDate>,
    pub c: Costs,
    pub hold: [Trade; 4],
    pub trend: [Market; 4],
    pub followed: Vec<Followed>,
    /// What US100 held costs going in and coming out, where FTMO's own page has been read at these hours (Addendum BE); none: the estimate of `c`
    pub read: Option<[f64; 2]>,
    /// Addendum BB's six held all day
    six: Days,
    six_s: Vec<Series>,
}

impl World {
    pub fn load(data: &Path, minutes: &Path, table: &Path) -> Result<World> {
        let (p, dow) = std::thread::scope(|t| {
            let a = t.spawn(|| Prices::load(data, minutes));
            let b = t.spawn(|| Series::load(&data.join("US30_cfd.csv")));
            anyhow::Ok((a.join().unwrap()?, b.join().unwrap()?))
        })?;
        let six = Book::new(&p.s, &ALL_DAY, FROM, TO, 0).held(Some(&Costs::new(table, &LISTED, &p.s)?.of(&ALL_DAY, 1.0)));
        let s = vec![p.s[1].clone(), dow, p.s[2].clone(), p.s[0].clone()];
        let changes = [p.changes[1].clone(), vec![], vec![], p.changes[0].clone()];
        // the hours of Addenda BB and BC; the Dow has those of the other American indices
        let hold = [("US100 held all day", 1), ("US30 held all day", 1), ("GER40 held all day", 2), ("US500 held all day", 0)];
        let mut hold = [0, 1, 2, 3].map(|i| Trade { name: hold[i].0, pair: i, ..ALL_DAY[hold[i].1] });
        // from April 2020 to June 2023 Exness closed the Dow at 16:00 in New York and opened it at 18:30
        (hold[US30].from, hold[US30].to) = (Hour { eve: true, ..at(City::NewYork, 18, 35) }, ALL_DAY[2].to);
        let trend = [("US100", 1), ("US30", 1), ("GER40", 2), ("US500", 0)];
        let trend = [0, 1, 2, 3].map(|i| Market { name: trend[i].0, pair: i, ..MARKETS[trend[i].1] });
        let days = weekdays(FROM, TO);
        let followed = trend.iter().map(|m| trades(&s[m.pair], m, &days, PAST, 0, &changes[m.pair])).collect();
        Ok(World { c: Costs::new(table, &CODES, &s)?, s, days, hold, trend, followed, read: None, six, six_s: p.s })
    }

    /// One unit of risk held all day in some of the instruments. `late`: seconds; `worse`: spread and slippage that many times, none for no costs.
    pub fn held(&self, which: &[usize], late: i64, worse: Option<f64>) -> Days {
        let table: Vec<Trade> = which.iter().map(|&i| self.hold[i]).collect();
        let sides = worse.map(|w| {
            let mut v = self.c.of(&table, w);
            if let Some(way) = self.read {
                v.iter_mut().zip(which).filter(|x| *x.1 == 0).for_each(|x| x.0.way = way.map(|c| w * c));
            }
            v
        });
        Book::new(&self.s, &table, FROM, TO, late).held(sides.as_deref())
    }

    /// One unit of risk in the trend of the day of some of the instruments.
    pub fn followed(&self, which: &[usize], by: i64, worse: Option<f64>) -> Days {
        let v: Vec<Followed> = which.iter().map(|&i| if by == 0 { self.followed[i].clone() } else { late(&self.followed[i], &self.s[i], by) }).collect();
        let side: Vec<Vec<f64>> = which.iter().map(|&i| self.trend[i].looks(TO).iter().map(|h| worse.map_or(0.0, |w| self.c.side(i, *h, w))).collect()).collect();
        let r: Vec<Vec<Option<f64>>> = (0..self.days.len()).map(|d| v.iter().map(|v| v[d].as_ref().and_then(|t| result(t, false))).collect()).collect();
        sizes(&r, &vec![0; which.len()]).into_iter().enumerate().filter_map(|(d, size)| {
            let size = size?;
            Some((self.days[d], (0..which.len()).filter(|j| size[*j] != 0.0).flat_map(|j| {
                let kept = if worse.is_some() { self.c.kept[which[j]] } else { 0.0 };
                positions(v[j][d].as_deref().unwrap_or_default(), which[j], size[j], |t| [side[j][t.k[0]], side[j][t.k[1]] + kept * gain(t.p[0], t.p[1], false).abs()])
            }).collect()))
        }).collect()
    }

    pub fn both(&self, which: &[usize], late: i64, worse: Option<f64>) -> Days {
        together(&[&self.held(which, late, worse), &self.followed(which, late, worse)], &[false; 4])
    }
}

pub fn worth(v: &Days) -> Vec<(NaiveDate, f64)> {
    v.iter().map(|(d, p)| (*d, p.iter().map(|x| x.gross(false) - x.costs()).sum())).collect()
}
pub fn between(v: &[(NaiveDate, f64)], from: NaiveDate, to: NaiveDate) -> Vec<f64> {
    v.iter().filter(|x| (from..=to).contains(&x.0)).map(|x| x.1).collect()
}

/// `q22 cheapest --check`: days with prices and the costs. No result is shown.
fn check(w: &World) -> Value {
    println!("DATA. Weekdays on which each instrument could be held / followed, by year");
    let mut cover = json!({});
    let l = q22_research::clock::legs(&w.s, &w.hold, &w.days, 0);
    for y in 2010..=2026 {
        let on: Vec<usize> = (0..w.days.len()).filter(|&d| w.days[d].year() == y).collect();
        let n: Vec<(usize, usize)> = (0..4).map(|i| (on.iter().filter(|&&d| l[d][i].is_some()).count(), on.iter().filter(|&&d| w.followed[i][d].is_some()).count())).collect();
        println!("   {y}: {}", n.iter().zip(&w.trend).map(|(n, m)| format!("{} {:>3} / {:>3}", m.name, n.0, n.1)).collect::<Vec<_>>().join("    "));
        cover[y.to_string()] = json!(n);
    }
    println!("\nCOSTS at FTMO, basis points in and out, conversion not included");
    let mut costs = vec![];
    for (i, m) in w.trend.iter().enumerate() {
        let held = 1e4 * w.c.of(&w.hold, 1.0)[i].way.iter().sum::<f64>();
        let v: Vec<f64> = w.followed[i].iter().flatten().flatten().map(|t| 1e4 * t.k.map(|k| w.c.side(i, m.looks(TO)[k], 1.0)).iter().sum::<f64>()).collect();
        println!("   {:<6} held {held:.2}   followed {:.2}   {}", m.name, mean(&v), if w.c.kept[i] > 0.0 { "and 0.7% of each result" } else { "" });
        costs.push(json!({"instrument": m.name, "held_bp": held, "followed_bp": mean(&v)}));
    }
    json!({"days": cover, "costs": costs})
}

/// How an account goes with a share of the average taken off: months to the first payout, payouts, what is left after the fee in two years.
pub fn story(v: &[Session], c: &Contract, p: &Policy, off: f64) -> Value {
    let d = less(v, off * v.iter().map(|x| x.net).sum::<f64>() / v.len() as f64);
    let mut out = json!({});
    for (how, o) in [("in_order", rolling(&d, HORIZON, 5, c, p)), ("at_random", bootstrap(&d, HORIZON, 65, 20_000, 3, c, p))] {
        let n = o.len() as f64;
        let by = |days: u32| 100.0 * o.iter().filter(|x| x.first_pay.is_some_and(|f| f <= days)).count() as f64 / n;
        let mut left: Vec<f64> = o.iter().map(|x| x.paid - c.fee).collect();
        left.sort_by(f64::total_cmp);
        let q = |x: f64| left[((n - 1.0) * x) as usize];
        let payouts = o.iter().map(|x| x.payouts as f64).sum::<f64>() / n;
        let stops = o.iter().map(|x| x.stops as f64).sum::<f64>() / n;
        println!("   {:<10} first payout within 1 / 3 / 6 / 12 / 24 months: {:.0} / {:.0} / {:.0} / {:.0} / {:.0}%   payouts {payouts:.1}   fee earned back {:.0}%   one account in ten under {:+.0} $, one in four under {:+.0}, middle {:+.0}, one in four over {:+.0}, one in ten over {:+.0}   days closed at the stop {stops:.1}", how.replace('_', " "), by(22), by(65), by(130), by(260), by(522), 100.0 * left.iter().filter(|x| **x >= 0.0).count() as f64 / n, q(0.1), q(0.25), q(0.5), q(0.75), q(0.9));
        out[how] = json!({"first_payout_within_days": {"22": by(22), "65": by(65), "130": by(130), "260": by(260), "522": by(522)}, "payouts": payouts, "stops": stops, "fee_back": left.iter().filter(|x| **x >= 0.0).count() as f64 / n, "quantiles": {"10": q(0.1), "25": q(0.25), "50": q(0.5), "75": q(0.75), "90": q(0.9)}});
    }
    out
}

pub fn run(data: &Path, minutes: &Path, table: &Path, only_check: bool, out: &Path) -> Result<()> {
    let w = &World::load(data, minutes, table)?;
    let mut report = json!({"check": check(w)});
    if only_check {
        return Ok(());
    }

    println!("\nGATE 1. US30, never looked at by the hour: held and followed, one unit of each, 2020 to November 2026");
    for (key, name, v) in [("held_gross", "held, before costs", w.held(&[US30], 0, None)), ("held", "held, after costs", w.held(&[US30], 0, Some(1.0))), ("followed_gross", "followed, before costs", w.followed(&[US30], 0, None)), ("followed", "followed, after costs", w.followed(&[US30], 0, Some(1.0)))] {
        report["gate1"][key] = say(name, &between(&worth(&v), ALL, TO));
    }
    let x = between(&worth(&w.both(&[US30], 0, Some(1.0))), ALL, TO);
    report["gate1"]["both"] = say("both, after costs", &x);
    let gate1 = t_of(&x) >= 1.65;
    println!("  gate 1 (t at least 1.65): {}", yes(gate1));

    println!("\nGATE 2. US100, US30 and GER40, held and followed, after costs");
    let book = w.both(&THREE, 0, Some(1.0));
    let net = worth(&book);
    for (name, a, z) in PERIODS {
        report["gate2"][name] = say(name, &between(&net, a, z));
    }
    report["gate2"]["gross"] = say("before costs", &between(&worth(&w.both(&THREE, 0, None)), FROM, TO));
    report["gate2"]["costs_twice"] = say("spread and slippage twice as large", &between(&worth(&w.both(&THREE, 0, Some(2.0))), FROM, TO));
    let gate2 = t_of(&between(&net, FROM, TO)) >= 3.0 && PERIODS.iter().all(|(_, a, z)| mean(&between(&net, *a, *z)) > 0.0);
    println!("  gate 2 (t at least 3, every period above zero): {}", yes(gate2));

    println!("\nGATE 3. Every order five minutes late");
    let slow = between(&worth(&w.both(&THREE, STEP, Some(1.0))), FROM, TO);
    report["gate3"] = say("five minutes late, after costs", &slow);
    let gate3 = t_of(&slow) >= 2.5;
    println!("  gate 3 (t at least 2.5): {}", yes(gate3));

    println!("\nGATE 4. THE ACCOUNTS, two years each, after costs and fee. In the order of the days (one started every week) / on quarters drawn at random");
    let same: std::collections::BTreeSet<NaiveDate> = book.iter().map(|x| x.0).collect();
    let six: Days = w.six.iter().filter(|x| same.contains(&x.0)).cloned().collect();
    println!("  the six of Addendum BB held all day, same {} days", six.len());
    say("  the six", &worth(&six).iter().map(|x| x.1).collect::<Vec<_>>());
    report["accounts"]["six"] = accounts(&walk(&w.six_s, &six, &[false; 6]), &POLICIES[..1]);
    println!("  the three cheapest, held and followed");
    let days = walk(&w.s, &book, &[false; 4]);
    report["accounts"]["three"] = accounts(&days, &POLICIES);
    let ev = |book: &str, how: &str| report["accounts"][book][POLICIES[0].0.name]["half of it"][how]["ev"].as_f64().unwrap_or(f64::NAN);
    let gate4 = ["in_order", "at_random"].iter().all(|how| ev("three", how) > 0.0 && ev("three", how) > ev("six", how));
    println!("  gate 4 (Instant with half of the average: above zero and better than the six; both ways of drawing the days): {}", yes(gate4));
    let (d, m) = largest(&book, POLICIES[0].1.risk);
    println!("   largest sum of positions held at once in Instant: {m:.1} times the account, on {d}");
    report["largest_exposure"] = json!({"day": d.to_string(), "times_the_account": m});
    report["gates"] = json!({"us30": gate1, "book": gate2, "five_minutes_late": gate3, "instant": gate4});

    println!("\nDESCRIBED ONLY");
    println!("  how Instant usually goes with half of the average");
    report["story"]["half"] = story(&days, &POLICIES[0].0, &POLICIES[0].1, 0.5);
    println!("  with the whole average");
    report["story"]["whole"] = story(&days, &POLICIES[0].0, &POLICIES[0].1, 0.0);
    println!("  with none of it");
    report["story"]["none"] = story(&days, &POLICIES[0].0, &POLICIES[0].1, 1.0);
    for (key, name, which) in [("three", "the three", THREE.to_vec()), ("us100", "US100 alone", vec![0]), ("with_us500", "US500 in the place of US30", vec![0, 3, 2])] {
        println!("  {name}, after costs");
        let (h, f, b) = (worth(&w.held(&which, 0, Some(1.0))), worth(&w.followed(&which, 0, Some(1.0))), w.both(&which, 0, Some(1.0)));
        let v = worth(&b);
        for (p, a, z) in PERIODS {
            report["parts"][key]["held"][p] = say(&format!("held, {p}"), &between(&h, a, z));
            report["parts"][key]["followed"][p] = say(&format!("followed, {p}"), &between(&f, a, z));
            report["parts"][key]["both"][p] = say(&format!("both, {p}"), &between(&v, a, z));
        }
        println!("   both, by year: {}", (2010..=2026).map(|y| {
            let x = between(&v, date(y, 1, 1), date(y, 12, 31));
            report["years"][key][y.to_string()] = json!(x.iter().sum::<f64>() * TABLE);
            format!("{y} {:+.1}%", x.iter().sum::<f64>() * TABLE)
        }).collect::<Vec<_>>().join("  "));
        if key != "three" {
            report["accounts"][key] = accounts(&walk(&w.s, &b, &[false; 4]), &POLICIES[..1]);
        }
    }

    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&report)?).with_context(|| out.display().to_string())?;
    println!("\nwritten: {}   ({} days a year in the Sharpe ratios)", out.display(), YEAR);
    Ok(())
}
