//! `q22 even-betas` (Addendum AO): are the phases of the funding book those of the altcoin market? The book of Addendum AJ and the same
//! book with equal betas on both sides, judged with a t that allows for phases.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use chrono::{Datelike, NaiveDate};
use q22_research::crypto_trend::{self as ct, Day};
use q22_research::forward::t_stat;
use q22_research::phases::{correlation, newey_west_t, variance_ratio};
use q22_research::premia::{self as pm, CapRule, Perp, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::carry_book_cli::{load_perps, Style, FIRM, RISK};
use crate::premia_cli::{cut, d, f, tbill, Win, H};

pub const LAG: usize = 90;

fn quarter(d: NaiveDate) -> String {
    format!("{} Q{}", d.year(), (d.month() - 1) / 3 + 1)
}

/// Sums by quarter, of the quarters with more than 80 days.
fn quarters(x: &[(NaiveDate, f64)]) -> BTreeMap<String, f64> {
    let mut q: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    for (d, v) in x {
        let e = q.entry(quarter(*d)).or_default();
        *e = (e.0 + 1, e.1 + v);
    }
    q.into_iter().filter(|x| x.1 .0 > 80).map(|x| (x.0, x.1 .1)).collect()
}

/// Correlations by day and by quarter of a book with a series on the grid of days.
fn link(b: &[Day], m: &[f64]) -> (f64, f64) {
    let x: Vec<(NaiveDate, f64, f64)> = b.iter().map(|x| (x.date, x.net, m[ct::idx(x.date)])).filter(|x| x.2.is_finite()).collect();
    let (p, q) = (quarters(&x.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>()), quarters(&x.iter().map(|x| (x.0, x.2)).collect::<Vec<_>>()));
    (correlation(&x.iter().map(|x| (x.1, x.2)).collect::<Vec<_>>()), correlation(&p.iter().filter_map(|(k, v)| Some((*v, *q.get(k)?))).collect::<Vec<_>>()))
}

/// One of the four runs of Addendum AJ: its world, AJ's weights, and the days it is judged on.
pub struct Run {
    pub k: usize,
    pub w: World,
    pub members: Vec<Vec<usize>>,
    pub plain: Sleeve,
    pub start: NaiveDate,
    pub z: NaiveDate,
    pub label: String,
}

/// The four runs, one after the other.
pub fn each_run(dir: &Path, caps: &str, mut f: impl FnMut(&Run) -> Result<()>) -> Result<()> {
    let mut perps = load_perps(dir, caps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let zone = pm::load_zone(&dir.join("bybit_zone.csv"), &dir.join("bybit_daily.csv"), &perps)?;
    let n = perps[0].c.len();
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    let (etfs, tbill) = (pm::load_etfs(&dir.join("etf_daily.csv"), n)?, tbill(dir, n)?);
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        let z = if hole == 0 { d(2026, 11, 30) } else { d(2026, 7, 14) };
        let mut p: Vec<Perp> = std::mem::take(&mut perps);
        for (i, x) in p.iter_mut().enumerate() {
            x.venue = Some((0..n).map(|t| masks[hole][i][t] && !zone[i][t]).collect());
        }
        pm::allow(&mut p, rule);
        let w = Style { by_risk: true, until_median: false }.world(World::new(p, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), etfs.clone(), tbill.clone()));
        let members = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
        let plain = pm::cross_section(&w, &members, Score::Carry, None);
        let start = ct::date(plain.k.iter().position(|k| *k > 0.0).unwrap() + 1).max(d(2020, 7, 1));
        let label = format!("run {}: unknown market cap {}, hole in the upload {}", k + 1, if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        let r = Run { k, w, members, plain, start, z, label };
        f(&r)?;
        perps = r.w.perps;
    }
    Ok(())
}

pub fn nets(v: &[Day]) -> Vec<f64> {
    v.iter().map(|x| x.net).collect()
}

/// The same days without their average.
pub fn flat(v: &[Day]) -> Vec<Day> {
    let mean = nets(v).iter().sum::<f64>() / v.len() as f64;
    v.iter().map(|x| Day { net: x.net - mean, worst: x.worst - mean, ..*x }).collect()
}

/// What an evaluation is worth on resampled days.
pub fn ev(v: &[Day], block: usize) -> f64 {
    f(&ct::summary(&ct::bootstrap_blocks(v, &FIRM, H, 4000, 71, block), &FIRM), "ev")
}

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let (mut o, mut js, mut g) = (String::new(), serde_json::Map::new(), [true; 3]);
    writeln!(o, "Addendum AO — the funding book of Addendum AJ, and the same book with equal betas on both sides")?;
    each_run(dir, caps, |r| {
        let (k, w, members, plain, start, z) = (r.k, &r.w, &r.members, &r.plain, r.start, r.z);
        let m = pm::market(w, members);
        let n = m.len();
        let btc = w.perps.iter().find(|p| p.sym == "BTCUSDT").unwrap();
        let btc: Vec<f64> = (0..n).map(|t| if t > 0 { btc.c[t] / btc.c[t - 1] - 1.0 } else { f64::NAN }).collect();
        let even = pm::even_betas(w, members, plain);
        let wins: [Win; 4] = [("2021-07–2022", start, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z)];
        writeln!(o, "\n═══ {} ═══", r.label)?;
        let mut proof = [[0.0; 2]; 2];
        let mut both: Vec<Vec<Day>> = vec![];
        let mut rows = vec![];
        for (j, (name, s)) in [("AJ's book", plain), ("equal betas", &even)].into_iter().enumerate() {
            let b = pm::simulate(w, &[s], 1.0, &RISK, start, z).0;
            // what the two sides weigh, on average since 2023
            let (a, e) = (ct::idx(wins[1].1), ct::idx(z));
            let mut side = [[0.0; 2]; 2];
            for t in a..=e {
                for &(i, x) in &s.w[t] {
                    let q = (x < 0.0) as usize;
                    side[q][0] += x.abs() / (e - a + 1) as f64;
                    side[q][1] += x.abs() * pm::beta(&w.perps[i], &m, t) / (e - a + 1) as f64;
                }
            }
            writeln!(o, "\n{name}: of every $1.00, ${:.2} bought at a beta of {:.2}, ${:.2} sold at a beta of {:.2} (2023–26)", side[0][0], side[0][1] / side[0][0], side[1][0], side[1][1] / side[1][0])?;
            for (i, x) in wins.iter().enumerate() {
                let v = cut(&b, x);
                let (st, nw, vr) = (ct::stats(&v), newey_west_t(&nets(&v), LAG), variance_ratio(&nets(&v), LAG));
                let ((da, qa), (db, qb)) = (link(&v, &m), link(&v, &btc));
                if i < 2 {
                    proof[j][i] = nw;
                }
                writeln!(
                    o,
                    "   {:<13} net {:+6.1}% a year (funding {:+.1}, costs −{:.1}) | Sharpe {:+.2}, t {:+.2}, allowing for phases {nw:+.2} | variance ratio 90 d {vr:.2} | with altcoins {da:+.2} by day, {qa:+.2} by quarter; with BTC {db:+.2}, {qb:+.2}",
                    x.0, 100.0 * f(&st, "mean_year"), -100.0 * f(&st, "funding_year"), 100.0 * f(&st, "cost_year"), f(&st, "sharpe"), f(&st, "t")
                )?;
                if j == 1 && i == 1 {
                    g[0] &= vr <= 1.5;
                    g[1] &= nw >= 3.0;
                }
                if j == 1 && i == 0 {
                    g[1] &= f(&st, "mean_year") > 0.0;
                }
                rows.push(json!({"book": name, "window": x.0, "stats": st, "t_phases": nw, "variance_ratio": vr, "alts": [da, qa], "btc": [db, qb]}));
            }
            let v = cut(&b, &wins[1]);
            let flat = flat(&v);
            writeln!(o, "   an evaluation, 2023–2026: EV {:+.0} $ (blocks of 20 days), {:+.0} $ (90 days); the same book without its average {:+.0} $, {:+.0} $; deepest loss from a high {:.1}%", ev(&v, 20), ev(&v, 90), ev(&flat, 20), ev(&flat, 90), 100.0 * f(&ct::stats(&cut(&b, &("", start, z))), "mdd"))?;
            both.push(b);
        }
        g[2] &= proof[1][0] > proof[0][0] && proof[1][1] > proof[0][1];
        let q: Vec<BTreeMap<String, f64>> = both.iter().map(|b| quarters(&b.iter().map(|x| (x.date, x.net)).collect::<Vec<_>>())).collect();
        let mq = quarters(&both[0].iter().map(|x| (x.date, m[ct::idx(x.date)])).filter(|x| x.1.is_finite()).collect::<Vec<_>>());
        writeln!(o, "\n   by quarter, %:  {}", q[0].keys().map(|k| format!("{:>7}", k.replace("20", "").replace(' ', ""))).collect::<String>())?;
        for (name, x) in [("AJ's book", &q[0]), ("equal betas", &q[1]), ("altcoins", &mq)] {
            writeln!(o, "   {name:<14}  {}", q[0].keys().map(|k| format!("{:>+7.1}", 100.0 * x.get(k).copied().unwrap_or(f64::NAN))).collect::<String>())?;
        }
        let (u, v) = (nets(&both[0]), nets(&both[1]));
        writeln!(o, "   whole period: t {:+.2} → {:+.2}; allowing for phases {:+.2} → {:+.2}; the two books' days have a correlation of {:+.2}", t_stat(&u), t_stat(&v), newey_west_t(&u, LAG), newey_west_t(&v, LAG), correlation(&both[0].iter().zip(&both[1]).map(|(a, b)| (a.net, b.net)).collect::<Vec<_>>()))?;
        js.insert(format!("run{}", k + 1), json!({"rows": rows, "daily": both[0].iter().zip(&both[1]).map(|(a, b)| json!([a.date.to_string(), a.net, b.net])).collect::<Vec<Value>>()}));
        Ok(())
    })?;
    g[2] &= g[0];
    let say = |x: bool| if x { "PASS" } else { "FAIL" };
    writeln!(o, "\nGATES OF ADDENDUM AO (four runs): 1 the phases go away (variance ratio ≤ 1.5) {} | 2 the owner's bar, phases allowed for {} | 3 the hedged book replaces AJ's in the forward test {}", say(g[0]), say(g[1]), say(g[2]))?;
    js.insert("gates".into(), json!(g));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

/// `q22 follow` (Addendum AP): the book of Addendum AJ held only after its last month, or its last year, was good on paper.
pub fn follow(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    const L: [usize; 2] = [30, 365];
    let (mut o, mut js) = (String::new(), serde_json::Map::new());
    // for each L: the owner's bar, useful to the account, better than always held
    let mut g = [[true; 3]; 2];
    writeln!(o, "Addendum AP — the funding book of Addendum AJ, held only when its last results on paper add up to more than zero")?;
    each_run(dir, caps, |r| {
        writeln!(o, "\n═══ {} ═══", r.label)?;
        let play = |s: &Sleeve| pm::simulate(&r.w, &[s], 1.0, &RISK, r.start, r.z).0;
        let paper = play(&r.plain);
        let books: Vec<Vec<Day>> = L.iter().map(|&l| play(&pm::follow(&r.plain, &paper, l))).collect();
        let test: Win = ("2023–2026", d(2023, 1, 1), r.z);
        let worth = |b: &[Day]| {
            let v = cut(b, &test);
            [ev(&v, 20), ev(&v, 90), ev(&flat(&v), 20), ev(&flat(&v), 90)]
        };
        let base = worth(&paper);
        let mut rows = vec![];
        for (j, &l) in L.iter().enumerate() {
            let first = r.start + chrono::Duration::days(l as i64);
            let wins: [Win; 5] = [("before 2023", first, d(2022, 12, 31)), test, ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), r.z), ("all its days", first, r.z)];
            writeln!(o, "\nheld after {l} good days on paper; from {first}")?;
            for (i, x) in wins.iter().enumerate() {
                let (a, b) = (cut(&paper, x), cut(&books[j], x));
                let one = |v: &[Day]| {
                    let s = ct::stats(v);
                    (100.0 * f(&s, "mean_year"), f(&s, "sharpe"), f(&s, "t"), newey_west_t(&nets(v), LAG), variance_ratio(&nets(v), LAG), 100.0 * f(&s, "cost_year"), 100.0 * f(&s, "mdd"))
                };
                let (p, q) = (one(&a), one(&b));
                let on = 100.0 * b.iter().filter(|x| x.gross > 0.0).count() as f64 / b.len() as f64;
                writeln!(o, "   {:<12} net {:+6.1}% a year (always held {:+.1}), Sharpe {:+.2} ({:+.2}), t {:+.2} ({:+.2}), allowing for phases {:+.2} ({:+.2}), variance ratio 90 d {:.2} ({:.2}), costs {:.1}% ({:.1}), deepest loss {:.1}% ({:.1}) | in the market {on:.0}% of days", x.0, q.0, p.0, q.1, p.1, q.2, p.2, q.3, p.3, q.4, p.4, q.5, p.5, q.6, p.6)?;
                if i == 0 {
                    g[j][0] &= q.0 > 0.0;
                }
                if i == 1 {
                    g[j][0] &= q.3 >= 3.0;
                }
                if i < 2 {
                    g[j][2] &= q.3 > p.3;
                }
                rows.push(json!({"l": l, "window": x.0, "net": [q.0, p.0], "sharpe": [q.1, p.1], "t": [q.2, p.2], "t_phases": [q.3, p.3], "variance_ratio": [q.4, p.4], "days_in": on}));
            }
            let e = worth(&books[j]);
            let real = |b: &[Day]| f(&ct::summary(&ct::rolling(&cut(b, &test), &FIRM, H, 5), &FIRM), "ev");
            writeln!(o, "   an evaluation, 2023–2026: {:+.0} $ in blocks of 90 days, {:+.0} $ without the average: difference {:+.0} $ (always held {:+.0}, {:+.0}, {:+.0}) | blocks of 20 days {:+.0} $ ({:+.0}) | real history {:+.0} $ ({:+.0})", e[1], e[3], e[1] - e[3], base[1], base[3], base[1] - base[3], e[0], base[0], real(&books[j]), real(&paper))?;
            g[j][1] &= e[1] - e[3] > base[1] - base[3];
            rows.push(json!({"l": l, "ev": e, "ev_always": base}));
        }
        let q: Vec<BTreeMap<String, f64>> = [&paper, &books[0], &books[1]].iter().map(|b| quarters(&b.iter().map(|x| (x.date, x.net)).collect::<Vec<_>>())).collect();
        writeln!(o, "\n   by quarter, %:  {}", q[0].keys().map(|k| format!("{:>7}", k.replace("20", "").replace(' ', ""))).collect::<String>())?;
        for (name, x) in ["always held", "good month", "good year"].iter().zip(&q) {
            writeln!(o, "   {name:<14}  {}", q[0].keys().map(|k| format!("{:>+7.1}", 100.0 * x.get(k).copied().unwrap_or(f64::NAN))).collect::<String>())?;
        }
        js.insert(format!("run{}", r.k + 1), json!({"rows": rows, "daily": (0..paper.len()).map(|t| json!([paper[t].date.to_string(), paper[t].net, books[0][t].net, books[1][t].net])).collect::<Vec<Value>>()}));
        Ok(())
    })?;
    let say = |x: bool| if x { "PASS" } else { "FAIL" };
    writeln!(o)?;
    for (j, l) in L.iter().enumerate() {
        writeln!(o, "GATES OF ADDENDUM AP, {l} days (four runs): 1 the owner's bar, phases allowed for {} | 2 useful to the account {} | 3 second candidate of the forward test {}", say(g[j][0]), say(g[j][1]), say(g[j][1] && g[j][2]))?;
    }
    js.insert("gates".into(), json!(g));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
