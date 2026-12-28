//! `q22 macro` (Addendum AU): the multi-market book, its sources one by one, and what an evaluation of it is worth.

use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, NaiveDate};
use q22_research::crypto_trend::Rng;
use q22_research::evaluation::{bootstrap, imagined, low_of, rolling, summary, uniform, Contract, Outcome, Policy, Summary, Unit, BRIGHT_100K};
use q22_research::macro_book::{blend, load_px, load_wide, run, Costs, Day, Economy, Financing, Plan, Risk, World, AS_REGISTERED, COSTS, MARKETS, N};
use q22_research::phases::{correlation, newey_west_t};
use serde_json::{json, Value};

pub const FIRM: Contract = BRIGHT_100K;
/// Two years of weekdays, the horizon of every evaluation.
const HORIZON: usize = 522;
/// Weekdays drawn in a row by the bootstrap, on average: a quarter.
const BLOCK: usize = 65;
/// Chosen by `q22 macro-policy` on imagined books, before any market was looked at.
pub const POLICY: Policy = Policy { risk: 0.0075, full_at: 0.04, stop: 0.03, keep: 0.0, pay_min: 0.005 };
pub const YEAR: f64 = 260.0;
/// First month with gold.
pub const START: NaiveDate = NaiveDate::from_ymd_opt(1976, 7, 1).unwrap();

/// `q22 macro-policy`: which risk suits this contract, by arithmetic on imagined books of a known Sharpe — no market data.
pub fn policy() -> Result<()> {
    println!("{}: fee {:.0} $, an evaluation followed for two years, imagined books (Student days, 5 degrees of freedom)", FIRM.name, FIRM.fee);
    for sharpe in [0.0, 0.3, 0.6, 0.9] {
        let days = imagined(200_000, sharpe, 11);
        println!("\nSharpe {sharpe:.1}\n   risk/day  full risk at   keep   funded   paid at least once   lost   weekdays to 1st payout      EV");
        for risk in [0.003, 0.0045, 0.006, 0.0075, 0.009, 0.012] {
            for full_at in [0.0, 0.04, 0.08] {
                for keep in [0.0, 0.03] {
                    let p = Policy { risk, full_at, stop: 0.024f64.max(4.0 * risk).min(0.03), keep, pay_min: 0.005 };
                    let s = summary(&bootstrap(&days, HORIZON, 20, 20_000, 5, &FIRM, &p), &FIRM);
                    println!("   {:>6.2}%  {:>10}  {:>4.0}%  {:>6.0}%  {:>18.0}%  {:>5.0}%  {:>23.0}  {:>+7.0} $ ± {:.0}", 100.0 * risk, if full_at > 0.0 { format!("{:.0}% left", 100.0 * full_at) } else { "always".into() }, 100.0 * keep, 100.0 * s.funded, 100.0 * s.any_payout, 100.0 * s.failed, s.to_payout, s.ev, s.error);
                }
            }
        }
    }
    Ok(())
}

pub fn load(data: &Path) -> Result<World> {
    let px = load_px(&data.join("px.csv"))?;
    let last = *px["SPX"].keys().next_back().context("no S&P 500")?;
    Ok(World::new(&px, &load_wide(&data.join("fx.csv"))?, &load_px(&data.join("metals_hist.csv"))?, Economy::load(data)?, last))
}

/// Positions of the book made of the sources `of` (paid, price, economic).
pub fn wanted(w: &World, plan: &Plan, of: [bool; 3]) -> Vec<Option<Risk>> {
    (0..w.ends.len()).map(|e| {
        let s = w.sources(e, plan);
        let parts: Vec<Option<Risk>> = (0..3).filter(|&k| of[k]).map(|k| s[k]).collect();
        blend(&parts, &w.corr[e])
    }).collect()
}

pub fn path(w: &World, plan: &Plan, of: [bool; 3], c: &Costs) -> Vec<Day> {
    run(w, &wanted(w, plan, of), c, |_, _, _, _| {})
}

pub fn net(v: &[Day]) -> Vec<f64> {
    v.iter().map(|d| d.net).collect()
}
pub fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len().max(1) as f64
}
pub fn sharpe(x: &[f64]) -> f64 {
    let m = mean(x);
    m / (x.iter().map(|r| (r - m).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt() * YEAR.sqrt()
}
pub fn deepest(x: &[f64]) -> f64 {
    let (mut s, mut top, mut worst) = (0.0f64, 0.0f64, 0.0f64);
    for r in x {
        s += r;
        top = top.max(s);
        worst = worst.max(top - s);
    }
    worst
}
pub fn between(v: &[Day], a: i32, b: i32) -> Vec<Day> {
    v.iter().copied().filter(|d| (a..=b).contains(&d.date.year())).collect()
}

/// A unit of risk is worth 10% of volatility a year in the tables of the book.
pub const TABLE: f64 = 10.0 / 16.124_515_496_597_1;

/// Returns, in % a year at 10% of volatility.
pub fn stats(v: &[Day]) -> Value {
    let x = net(v);
    let n = v.len().max(1) as f64;
    let sum = |f: &dyn Fn(&Day) -> f64| v.iter().map(f).sum::<f64>() / n * YEAR * TABLE;
    json!({"from": v.first().map(|d| d.date), "to": v.last().map(|d| d.date), "days": v.len(), "a_year": mean(&x) * YEAR * TABLE, "sharpe": sharpe(&x), "t": newey_west_t(&x, 0), "t_phases": newey_west_t(&x, 90),
        "vol": (x.iter().map(|r| r * r).sum::<f64>() / n * YEAR).sqrt() * TABLE, "deepest": deepest(&x) * TABLE, "costs": sum(&|d| d.cost), "carry": sum(&|d| d.carry), "gross_per_1pct_a_day": v.iter().map(|d| d.gross).sum::<f64>() / n / 100.0})
}

/// The days of an account. The lowest point of each is that of a random walk between two closes, as wide as the last ten days were.
/// `less`: taken off every day. `seed`: of the lowest points.
fn units(v: &[Day], less: f64, seed: u64) -> Vec<Unit> {
    let mut rng = Rng(seed);
    (0..v.len()).map(|i| {
        let from = i.saturating_sub(9);
        let wide = (v[from..=i].iter().map(|d| d.net * d.net).sum::<f64>() / (i + 1 - from) as f64).sqrt().max(1.0);
        let net = v[i].net - less;
        Unit { net, low: wide * low_of(net / wide, uniform(&mut rng)), turn: v[i].turn }
    }).collect()
}

pub fn put(s: &Summary) -> Value {
    json!({"evaluations": s.n, "phase1": s.pass1, "funded": s.funded, "paid_once": s.any_payout, "lost": s.failed, "paid": s.paid, "ev": s.ev, "weekdays_to_funded": s.to_funded, "weekdays_to_payout": s.to_payout, "payouts": s.payouts, "error": s.error})
}
pub fn show(name: &str, s: &Summary) {
    println!("   {name:<44} {:>5.0}% {:>7.0}% {:>7.0}% {:>8.0} {:>+9.0} $", 100.0 * s.funded, 100.0 * s.any_payout, 100.0 * s.failed, s.to_payout, s.ev);
}

/// An evaluation of these days: as they came (one started every week), and on quarters drawn at random.
pub fn account(v: &[Day], less: f64, c: &Contract, p: &Policy) -> (Summary, Summary) {
    let u = units(v, less, 77);
    let r: Vec<Outcome> = rolling(&u, HORIZON, 5, c, p);
    (summary(&r, c), summary(&bootstrap(&u, HORIZON, BLOCK, 20_000, 3, c, p), c))
}

/// The same over many draws of every day's lowest point. One draw is enough with the stop for the day; without it, a single
/// unlucky day decides (Addendum AY).
pub fn account_often(v: &[Day], less: f64, c: &Contract, p: &Policy) -> (Summary, Summary) {
    let (mut a, mut b) = (vec![], vec![]);
    for s in 0..50u64 {
        let u = units(v, less, (77 + s).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        a.extend(rolling(&u, HORIZON, 5, c, p));
        b.extend(bootstrap(&u, HORIZON, BLOCK, 4_000, 3 + s, c, p));
    }
    (summary(&a, c), summary(&b, c))
}

const NAMES: [(&str, [bool; 3]); 7] = [("all three", [true; 3]), ("paid (shares, gold)", [true, false, false]), ("price trends", [false, true, false]), ("economic trends", [false, false, true]), ("price + economic", [false, true, true]), ("paid + price", [true, true, false]), ("paid + economic", [true, false, true])];
const DECADES: [(i32, i32); 7] = [(1976, 1979), (1980, 1989), (1990, 1999), (2000, 2009), (2010, 2019), (2020, 2026), (2017, 2026)];

pub fn book(data: &Path, out: &Path) -> Result<()> {
    let w = load(data)?;
    let mut report = json!({});
    let all: Vec<(&str, Vec<Day>)> = NAMES.iter().map(|(n, of)| (*n, path(&w, &AS_REGISTERED, *of, &COSTS))).collect();
    // every book on the days they all have
    let first = all.iter().map(|x| x.1[0].date).max().context("no day")?.max(START);
    let all: Vec<(&str, Vec<Day>)> = all.into_iter().map(|(n, v)| (n, v.into_iter().filter(|d| d.date >= first).collect())).collect();
    let main = &all[0].1;
    println!("Addendum AU: {} markets, {} to {}, after costs, sized for 10% of volatility a year\n", MARKETS.iter().filter(|m| m.class != q22_research::macro_book::Class::Coin).count(), first, main[main.len() - 1].date);
    println!("   {:<22} {:>8} {:>7} {:>6} {:>9} {:>9} {:>7} {:>7}   Sharpe by period: {}", "", "% a year", "Sharpe", "t", "t phases", "deepest", "costs", "vol", DECADES.map(|d| format!("{}-{:02}", d.0, d.1 % 100)).join("  "));
    for (n, v) in &all {
        let s = stats(v);
        let d = DECADES.map(|(a, b)| sharpe(&net(&between(v, a, b))));
        println!("   {n:<22} {:>+8.2} {:>7.2} {:>6.2} {:>9.2} {:>8.1}% {:>7.2} {:>6.1}%                     {}", s["a_year"].as_f64().unwrap(), s["sharpe"].as_f64().unwrap(), s["t"].as_f64().unwrap(), s["t_phases"].as_f64().unwrap(), s["deepest"].as_f64().unwrap(), s["costs"].as_f64().unwrap(), s["vol"].as_f64().unwrap(), d.map(|x| format!("{x:>+7.2}")).join("  "));
        report["books"][*n] = json!({"stats": s, "periods": DECADES.iter().zip(d).map(|(p, x)| json!([p.0, p.1, x])).collect::<Vec<_>>()});
    }
    let pair = |a: usize, b: usize| correlation(&all[a].1.iter().zip(&all[b].1).map(|(x, y)| (x.net, y.net)).collect::<Vec<_>>());
    println!("\n   daily correlations: paid/price {:+.2}, paid/economic {:+.2}, price/economic {:+.2}", pair(1, 2), pair(1, 3), pair(2, 3));
    report["correlations"] = json!([pair(1, 2), pair(1, 3), pair(2, 3)]);

    // years
    let years: Vec<(i32, [f64; 4])> = (first.year()..=main[main.len() - 1].date.year()).map(|y| (y, [0, 1, 2, 3].map(|k| net(&between(&all[k].1, y, y)).iter().sum::<f64>() * TABLE))).collect();
    let bad: Vec<String> = years.iter().filter(|y| y.1[0] < 0.0).map(|y| format!("{} ({:+.1}%)", y.0, y.1[0])).collect();
    println!("   years below zero: {} of {}: {}", bad.len(), years.len(), bad.join(", "));
    report["years"] = json!(years.iter().map(|y| json!([y.0, y.1])).collect::<Vec<_>>());
    let mut worst: Vec<&Day> = main.iter().collect();
    worst.sort_by(|a, b| a.net.total_cmp(&b.net));
    println!("   worst days, in usual days: {}", worst[..8].iter().map(|d| format!("{} {:+.1}", d.date, d.net)).collect::<Vec<_>>().join(", "));
    report["worst_days"] = json!(worst[..20].iter().map(|d| json!([d.date, d.net])).collect::<Vec<_>>());

    // costs and financing
    println!("\n   {:<44} {:>8} {:>7} {:>9}   2010-26 Sharpe", "costs and financing", "% a year", "Sharpe", "t phases");
    let variants: [(&str, Costs); 6] = [
        ("no costs", Costs { times: 0.0, financing: Financing::Free }),
        ("costs x3", Costs { times: 3.0, financing: Financing::Free }),
        ("fair financing (as a future)", Costs { times: 1.0, financing: Financing::Fair }),
        ("fair financing + 1% a year for the dealer", Costs { times: 1.0, financing: Financing::Dealer(0.01) }),
        ("fair financing + 3% a year for the dealer", Costs { times: 1.0, financing: Financing::Dealer(0.03) }),
        ("bitcoin and ether added (price trends)", COSTS),
    ];
    let mut others = vec![];
    for (n, c) in &variants {
        let plan = Plan { coins: n.starts_with("bitcoin"), shift: 0 };
        let v: Vec<Day> = path(&w, &plan, [true; 3], c).into_iter().filter(|d| d.date >= first).collect();
        let (s, late) = (stats(&v), sharpe(&net(&between(&v, 2010, 2026))));
        println!("   {n:<44} {:>+8.2} {:>7.2} {:>9.2} {:>+10.2}", s["a_year"].as_f64().unwrap(), s["sharpe"].as_f64().unwrap(), s["t_phases"].as_f64().unwrap(), late);
        report["variants"][*n] = json!({"stats": s, "sharpe_2010_2026": late});
        others.push((*n, v));
    }

    // placebo: the same questions, answered with the news of another time, for every shift of at least two years
    let real = sharpe(&net(&all[4].1));
    let n = w.ends.len();
    let shifts: Vec<usize> = (24..n - 24).collect();
    let mut fake: Vec<f64> = std::thread::scope(|s| {
        let h: Vec<_> = shifts.chunks(shifts.len().div_ceil(4)).map(|c| {
            let w = &w;
            s.spawn(move || c.iter().map(|&shift| sharpe(&net(&path(w, &Plan { coins: false, shift }, [false, true, true], &COSTS).into_iter().filter(|d| d.date >= first).collect::<Vec<_>>()))).collect::<Vec<_>>())
        }).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let p = (1 + fake.iter().filter(|x| **x >= real).count()) as f64 / (1 + fake.len()) as f64;
    fake.sort_by(f64::total_cmp);
    let q = |a: f64| fake[(a * (fake.len() - 1) as f64) as usize];
    println!("\n   placebo, price + economic trends with the news of another time ({} shifts): Sharpe {:+.2} (5% {:+.2}, 95% {:+.2}, best {:+.2}); the real one {real:+.2}; p = {p:.4}", fake.len(), q(0.5), q(0.05), q(0.95), q(1.0));
    report["placebo"] = json!({"n": fake.len(), "median": q(0.5), "p05": q(0.05), "p95": q(0.95), "best": q(1.0), "real": real, "p": p});

    // probabilities: how often a market rose in the month after, by the size and side of its position
    let want = wanted(&w, &AS_REGISTERED, [true; 3]);
    let mut seen: Vec<(i32, f64, f64)> = vec![];
    for e in 0..w.ends.len() - 1 {
        if let Some(a) = want[e].as_ref().filter(|_| w.days[w.ends[e].1] >= START) {
            let open = w.open(e, &AS_REGISTERED);
            let (x, y) = (w.ends[e].1 + 1, (w.ends[e + 1].1 + 1).min(w.days.len() - 1));
            for i in (0..N).filter(|&i| open[i]) {
                seen.push((w.days[x].year(), a[i], (w.px[i][y] / w.px[i][x] - 1.0) / (w.vol[i][w.ends[e].1] * ((y - x) as f64).sqrt())));
            }
        }
    }
    let mut cut: Vec<f64> = seen.iter().filter(|x| x.0 <= 2016).map(|x| x.1).collect();
    cut.sort_by(f64::total_cmp);
    let cut: Vec<f64> = (1..5).map(|k| cut[k * cut.len() / 5]).collect();
    println!("\n   probability that a market is higher a month later, by its position (fifths of 1976-2016)\n   {:<18} {:>9} {:>9} {:>9}   {:>9} {:>9} {:>9}", "position", "to 2016", "rose", "average", "from 2017", "rose", "average");
    report["probability"] = json!([null, null, null, null, null]);
    for k in 0..5 {
        let of = |late: bool| -> (usize, f64, f64) {
            let v: Vec<f64> = seen.iter().filter(|x| (x.0 > 2016) == late && cut.iter().filter(|c| x.1 >= **c).count() == k).map(|x| x.2).collect();
            (v.len(), v.iter().filter(|x| **x > 0.0).count() as f64 / v.len().max(1) as f64, mean(&v))
        };
        let (a, b) = (of(false), of(true));
        println!("   {:<18} {:>9} {:>8.1}% {:>+9.3}   {:>9} {:>8.1}% {:>+9.3}", ["most short", "short", "small", "long", "most long"][k], a.0, 100.0 * a.1, a.2, b.0, 100.0 * b.1, b.2);
        report["probability"][k] = json!({"to": if k < 4 { json!(cut[k]) } else { json!(null) }, "to_2016": [a.0 as f64, a.1, a.2], "from_2017": [b.0 as f64, b.1, b.2]});
    }

    // the account
    println!("\n{}: fee {:.0} $, followed for two years; risk {:.2}% a day, less when under {:.0}% is left, out for the day at -{:.0}%", FIRM.name, FIRM.fee, 100.0 * POLICY.risk, 100.0 * POLICY.full_at, 100.0 * POLICY.stop);
    println!("   {:<44} {:>6} {:>8} {:>8} {:>8} {:>11}", "", "funded", "paid", "lost", "weekdays", "EV");
    let mut acc = |name: String, v: &[Day], less: f64, p: &Policy| {
        let (r, b) = account(v, less, &FIRM, p);
        show(&format!("{name}, days as they came"), &r);
        show(&format!("{name}, quarters at random"), &b);
        report["account"][name] = json!({"rolling": put(&r), "bootstrap": put(&b)});
    };
    let late = |v: &[Day]| between(v, 2010, 2026);
    acc("2010-26".into(), &late(main), 0.0, &POLICY);
    acc("2010-26 without its average".into(), &late(main), mean(&net(&late(main))), &POLICY);
    acc("2010-26, costs x3".into(), &late(&others[1].1), 0.0, &POLICY);
    acc("2010-26, dealer 3%".into(), &late(&others[4].1), 0.0, &POLICY);
    acc("2017-26".into(), &between(main, 2017, 2026), 0.0, &POLICY);
    acc("2020-26".into(), &between(main, 2020, 2026), 0.0, &POLICY);
    acc("all years".into(), main, 0.0, &POLICY);
    acc("all years without its average".into(), main, mean(&net(main)), &POLICY);
    for k in 1..4 {
        acc(format!("2010-26, {} alone", all[k].0), &late(&all[k].1), 0.0, &POLICY);
    }
    acc("2010-26, no brake".into(), &late(main), 0.0, &Policy { full_at: 0.0, ..POLICY });
    acc("2010-26, no stop".into(), &late(main), 0.0, &Policy { stop: 1.0, ..POLICY });
    acc("2010-26, risk 0.6%".into(), &late(main), 0.0, &Policy { risk: 0.006, ..POLICY });
    acc("2010-26, risk 0.9%".into(), &late(main), 0.0, &Policy { risk: 0.009, ..POLICY });

    report["days"] = json!(main.iter().enumerate().map(|(i, d)| json!([d.date, d.net, all[1].1[i].net, all[2].1[i].net, all[3].1[i].net, d.cost, d.gross, d.turn])).collect::<Vec<_>>());
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(out, serde_json::to_string(&report)?)?;
    println!("\n✓ {}", out.display());
    Ok(())
}

/// `q22 macro-data`: what the book has to work with, month by month — no return of any rule.
pub fn data(data: &Path) -> Result<()> {
    let w = load(data)?;
    println!("market   first day   first position   volatility a year (median)   biggest day");
    for (i, m) in MARKETS.iter().enumerate() {
        let from = w.px[i].iter().position(|x| x.is_finite()).map(|k| w.days[k]);
        let open = (0..w.ends.len()).find(|&e| w.open(e, &Plan { coins: true, shift: 0 })[i]).map(|e| w.days[w.ends[e].1]);
        let mut v: Vec<f64> = w.vol[i].iter().copied().filter(|x| x.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        let big = (1..w.days.len()).filter(|&t| w.ret[i][t].is_finite()).max_by(|&a, &b| w.ret[i][a].abs().total_cmp(&w.ret[i][b].abs())).unwrap_or(1);
        println!("{:<8} {}  {}       {:>5.1}%                      {} {:+.1}%", m.name, from.unwrap_or(NaiveDate::MIN), open.unwrap_or(NaiveDate::MIN), 100.0 * v[v.len() / 2] * YEAR.sqrt(), w.days[big], 100.0 * w.ret[i][big]);
    }
    println!("\nmarkets with an answer, by question");
    let years = [1973, 1976, 1980, 1985, 1990, 1995, 2000, 2010, 2020, 2026];
    let at: Vec<usize> = years.iter().map(|y| w.ends.iter().position(|x| x.0 / 12 == *y as usize && x.0 % 12 >= 10).unwrap_or(w.ends.len() - 1)).collect();
    println!("{:<40} {}", "", years.map(|y| format!("{y:>5}")).join(""));
    let last = &w.asked[w.asked.len() - 1];
    for q in last {
        let n: Vec<String> = at.iter().map(|&e| format!("{:>5}", w.asked[e].iter().find(|x| x.name == q.name && x.class == q.class).map_or(0, |x| x.answers.iter().filter(|a| w.open(e, &Plan { coins: true, shift: 0 })[a.0]).count()))).collect();
        println!("{:<40} {}", format!("{:?}: {}", q.class, q.name), n.join(""));
    }
    Ok(())
}

/// `q22 macro-why`: every question and every class alone, after the result of the registered test, for the five whys.
pub fn why(data: &Path) -> Result<()> {
    use q22_research::macro_book::{unit, Class, Source};
    let w = load(data)?;
    let show = |name: String, want: Vec<Option<Risk>>| {
        let v: Vec<Day> = run(&w, &want, &COSTS, |_, _, _, _| {}).into_iter().filter(|d| d.date >= START).collect();
        println!("{name:<52} {:>6.2} {:>6.2}   {}", sharpe(&net(&v)), newey_west_t(&net(&v), 90), DECADES.map(|(a, b)| format!("{:>+7.2}", sharpe(&net(&between(&v, a, b))))).join(" "));
    };
    println!("{:<52} {:>6} {:>6}   {}", "alone, after costs", "Sharpe", "t", DECADES.map(|d| format!("{}-{:02}", d.0, d.1 % 100)).join(" "));
    for s in [Source::Paid, Source::Price, Source::Economic] {
        for c in [Class::Shares, Class::Currency, Class::Commodity] {
            let names: Vec<(&str, bool)> = w.asked[w.asked.len() - 1].iter().filter(|q| q.source == s && q.class == c).map(|q| (q.name, q.ranked)).collect();
            let of = |keep: &dyn Fn(&str) -> bool| -> Vec<Option<Risk>> {
                (0..w.ends.len()).map(|e| {
                    let open = w.open(e, &AS_REGISTERED);
                    let parts: Vec<Option<Risk>> = w.asked[e].iter().filter(|q| q.source == s && q.class == c && keep(q.name)).map(|q| w.answer(q, e, &open)).collect();
                    blend(&parts, &w.corr[e])
                }).collect()
            };
            show(format!("{s:?} / {c:?}"), of(&|_| true));
            if names.len() > 1 {
                for (n, _) in &names {
                    show(format!("      {n}"), of(&|x| x == *n));
                }
            }
        }
    }
    println!("\none market held at constant risk");
    for i in 0..N - 2 {
        show(format!("      {}", MARKETS[i].name), (0..w.ends.len()).map(|e| {
            let mut a = [0.0; N];
            a[i] = w.open(e, &AS_REGISTERED)[i] as u8 as f64;
            unit(&a, &w.corr[e])
        }).collect());
    }
    Ok(())
}
