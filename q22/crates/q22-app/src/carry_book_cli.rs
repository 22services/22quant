//! `q22 carry-book`: Addendum AD report. Cross-sectional carry on the perpetuals HyroTrader's contract allows,
//! judged on the coins Addendum AC never used, then on the account.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use q22_research::contract_book::{Plan, PLAN};
use q22_research::crypto_trend::{self as ct, Attempt, Day, Firm, Rng, HYRO_2STEP_100K};
use q22_research::premia::{self as pm, Perp, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::premia_cli::{boot, corr, cut, d, f, line, sharpe, Win, H};

const BOOKS: usize = 1000;

fn gross(v: &[Day]) -> Vec<Day> {
    v.iter().map(|x| Day { net: x.net + x.cost, ..*x }).collect()
}

/// Everything AD needs; `cap_rule` = false is the survivorship check (market caps ignored).
fn load(dir: &Path, cap_rule: bool) -> Result<World> {
    let mut perps: Vec<Perp> = pm::load(&dir.join("perp_daily.csv"), &dir.join("binance_daily.csv"))?;
    pm::load_caps(&dir.join("marketcap.csv"), &mut perps)?;
    if !cap_rule {
        pm::volume_only(&mut perps);
    }
    for x in ["", "_wide"] {
        pm::load_funding(&dir.join(format!("perp_funding{x}.csv")), &mut perps)?;
        pm::load_hours(&dir.join(format!("perp_1h{x}.csv")), &mut perps)?;
    }
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let get = |b: &str| coins.iter().find(|c| c.base == b).unwrap();
    let n = perps[0].c.len();
    Ok(World::new(perps, &[get("BTC"), get("ETH")], vec![], vec![0.0; n]))
}

struct Tested {
    book: Vec<Day>,
    sleeve: Sleeve,
    stops: u32,
    random: Vec<Vec<Day>>,
    from: NaiveDate,
}

fn test(w: &World, members: &[Vec<usize>], plan: &Plan, a0: NaiveDate, z: NaiveDate, books: usize, seed: u64) -> Tested {
    let sleeve = pm::cross_section(w, members, Score::Carry, None);
    let from = ct::date(sleeve.k.iter().position(|k| *k > 0.0).unwrap_or(0) + 1).max(a0);
    let (book, stops) = pm::simulate(w, &[&sleeve], 1.0, plan, from, z);
    let random = std::thread::scope(|s| {
        let h: Vec<_> = (0..4u64)
            .map(|k| {
                s.spawn(move || {
                    let mut rng = Rng(seed + 104_729 * (k + 1));
                    (0..books / 4).map(|_| pm::simulate(w, &[&pm::cross_section(w, members, Score::Carry, Some(&pm::swaps(members, &mut rng)))], 1.0, plan, from, z).0).collect::<Vec<_>>()
                })
            })
            .collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    Tested { book, sleeve, stops, random, from }
}

/// net and gross Sharpe against the random books: (book, share beaten, their mean, their 95%)
fn against(t: &Tested, x: &Win) -> [(f64, f64, f64, f64); 2] {
    [false, true].map(|g| {
        let s = |v: &[Day]| sharpe(&if g { gross(&cut(v, x)) } else { cut(v, x) });
        let mut v: Vec<f64> = t.random.iter().map(|b| s(b)).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let b = s(&t.book);
        (b, v.iter().filter(|y| **y < b).count() as f64 / v.len() as f64, v.iter().sum::<f64>() / v.len() as f64, v[v.len() * 95 / 100])
    })
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let (a0, z) = (d(2020, 7, 1), d(2026, 11, 30));
    let world = load(dir, true)?;
    let w = &world;
    let n = w.members.len();
    let firm = HYRO_2STEP_100K;
    let plan = Plan { sigma: 0.0075, cap: 1.9, ..PLAN };
    let wins: [Win; 5] = [("2020-07–2022", a0, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z), ("after 2023-08-01", d(2023, 8, 1), z)];
    let years: [Win; 7] = [("2020", a0, d(2020, 12, 31)), ("2021", d(2021, 1, 1), d(2021, 12, 31)), ("2022", d(2022, 1, 1), d(2022, 12, 31)), ("2023", d(2023, 1, 1), d(2023, 12, 31)), ("2024", d(2024, 1, 1), d(2024, 12, 31)), ("2025", d(2025, 1, 1), d(2025, 12, 31)), ("2026", d(2026, 1, 1), z)];
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    writeln!(o, "Addendum AD — cross-sectional carry on the coins the contract allows, σ* {:.2}% a day, costs {:.0} bp", 100.0 * plan.sigma, 1e4 * plan.cost)?;
    let (u_all, u_new) = pm::allowed_universe(&w.perps);
    let (all, new) = (pm::daily_members(&u_all, n), pm::daily_members(&u_new, n));
    writeln!(o, "\nCOINS (average a day; allowed = market cap ≥ 100 M$ and volume ≥ 5 M$)")?;
    let mut uj = vec![];
    for y in &years {
        let t: Vec<usize> = (ct::idx(y.1)..=ct::idx(y.2)).collect();
        let m = |g: &dyn Fn(usize) -> usize| t.iter().map(|&t| g(t)).sum::<usize>() as f64 / t.len() as f64;
        let ok = |v: &[usize], t: usize| v.iter().filter(|&&i| w.perps[i].c[t].is_finite() && w.perps[i].allowed[t]).count();
        let (a, b, c, e) = (m(&|t| ok(&all[t], t)), m(&|t| ok(&new[t], t)), m(&|t| w.members[t].len()), m(&|t| w.members[t].len() - ok(&w.members[t], t)));
        writeln!(o, "   {}: {a:>5.1} allowed, {b:>5.1} of them NEW | of the {c:>4.1} coins of Addendum AC, {e:>4.1} are not allowed or have no known market cap", y.0)?;
        uj.push(json!({"year": y.0, "allowed": a, "new": b, "ac": c, "ac_not_allowed": e}));
    }

    let t_new = test(w, &new, &plan, a0, z, BOOKS, 0x0AD1_0000);
    let t_all = test(w, &all, &plan, a0, z, BOOKS, 0x0AD2_0000);
    let mut tj = vec![];
    for (name, t) in [("NEW (coins no test has used)", &t_new), ("ALL (every allowed coin)", &t_all)] {
        writeln!(o, "\n{name}, from {} — stopped on {} days of {}", t.from, t.stops, t.book.len())?;
        for x in wins.iter().chain(&years).filter(|x| x.2 > t.from) {
            let s = ct::stats(&cut(&t.book, x));
            writeln!(o, "   {:<17} net {:>+6.1}%  daily volatility {:.2}%  Sharpe {:>+5.2}  t {:>+5.2}  (before costs {:>+5.2})  max drawdown {:>4.1}%  worst open {:>+5.1}% | positions {:>3.0}%, funding {:>+5.1}%, costs {:>4.1}%", x.0, 100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year") / 365f64.sqrt(), f(&s, "sharpe"), f(&s, "t"), sharpe(&gross(&cut(&t.book, x))), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"), 100.0 * f(&s, "gross"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"))?;
            tj.push(json!({"universe": name, "window": x.0, "stats": s, "sharpe_gross": sharpe(&gross(&cut(&t.book, x)))}));
        }
        let s = ct::stats(&t.book);
        writeln!(o, "   whole history     Sharpe {:+.2}, t {:+.2}; average {:.0} positions, largest sum {:.2}×", f(&s, "sharpe"), f(&s, "t"), t.book.iter().map(|x| x.coins as f64).sum::<f64>() / t.book.len() as f64, t.book.iter().map(|x| x.gross).fold(0.0, f64::max))?;
        writeln!(o, "   raw book (50% long, 50% short), % a year: {}", years.iter().filter(|x| x.2 > t.from).map(|y| {
            let p = pm::parts(w, &t.sleeve, ct::idx(y.1.max(t.from))..=ct::idx(y.2));
            format!("{} funding {:+.1} price {:+.1} costs −{:.1}; ", y.0, 36500.0 * p[0], 36500.0 * p[1], 36500.0 * p[2] * plan.cost)
        }).collect::<String>())?;
        for x in wins.iter().filter(|x| x.2 > t.from) {
            let g = against(t, x);
            writeln!(o, "   against {} random books, {:<17} after costs {:>+5.2}, better than {:>5.1}% (mean {:+.2}, 95%: {:+.2}) | before costs {:>+5.2}, better than {:>5.1}% (mean {:+.2}, 95%: {:+.2})", t.random.len(), x.0, g[0].0, 100.0 * g[0].1, g[0].2, g[0].3, g[1].0, 100.0 * g[1].1, g[1].2, g[1].3)?;
            tj.push(json!({"universe": name, "window": x.0, "random_net": g[0], "random_gross": g[1]}));
        }
    }
    writeln!(o, "\n   correlation NEW with ALL, 2023–2026: {:+.2}", corr(&cut(&t_new.book, &wins[1]), &cut(&t_all.book, &wins[1])))?;
    let s3 = pm::cross_section(w, &w.members, Score::Carry, None);
    let old = pm::simulate(w, &[&s3], 1.0, &plan, a0, z).0;
    writeln!(o, "   correlation NEW with the 50 coins of Addendum AC, 2023–2026: {:+.2}", corr(&cut(&t_new.book, &wins[1]), &cut(&old, &wins[1])))?;

    writeln!(o, "\nTHE ACCOUNT, book ALL, HyroTrader Two-Step $100K, {} $", firm.fee)?;
    let main = &t_all.book;
    let mut res = vec![];
    let mut put = |o: &mut String, label: String, s: Value| -> Result<f64> {
        writeln!(o, "   {label:<56} {}", line(&s))?;
        let e = f(&s, "ev");
        res.push(json!({"case": label, "summary": s}));
        Ok(e)
    };
    let test23 = cut(main, &wins[1]);
    let real_ev = put(&mut o, "(a) real history, a start every 5 days, 2023–2026".into(), ct::summary(&ct::rolling(&test23, &firm, H, 5), &firm))?;
    let mut evs = vec![];
    for x in &wins {
        evs.push(put(&mut o, format!("(b) bootstrap, {}", x.0), boot(&cut(main, x), &firm, 51))?);
    }
    for x in &years[3..] {
        put(&mut o, format!("    bootstrap of {} alone", x.0), boot(&cut(main, x), &firm, 51))?;
    }
    let u = ct::ev_uncertainty(&test23, &firm, H, 300, 400, 53);
    let q = |p: f64| u[((u.len() - 1) as f64 * p) as usize];
    let corrected = 2.0 * evs[1] - u.iter().sum::<f64>() / u.len() as f64;
    writeln!(o, "   (c) 2023–2026: EV 90% range {:+.0} … {:+.0} $; EV > 0 in {:.0}% of resampled histories; bias-corrected EV {corrected:+.0} $", q(0.05), q(0.95), 100.0 * u.iter().filter(|x| **x > 0.0).count() as f64 / u.len() as f64)?;
    let v: Vec<Attempt> = t_all.random.iter().flat_map(|b| ct::rolling(&cut(b, &wins[1]), &firm, H, 50)).collect();
    let none_ev = put(&mut o, format!("no-edge books, {} attempts in 2023–2026", v.len()), ct::summary(&v, &firm))?;

    writeln!(o, "\nPRUDENCE, bootstrap on 2023–2026")?;
    let go = |plan: &Plan, firm: &Firm| boot(&cut(&pm::simulate(w, &[&t_all.sleeve], 1.0, plan, a0, z).0, &wins[1]), firm, 54);
    let double = Plan { cost: 2.0 * plan.cost, stop_cost: 2.0 * plan.stop_cost, ..plan };
    let pr = [
        put(&mut o, "costs doubled".into(), go(&double, &Firm { cost: 0.002, ..firm }))?,
        put(&mut o, "the 10% floor trails the best balance".into(), go(&plan, &Firm { trailing: true, ..firm }))?,
        put(&mut o, "daily limit measured from the day's high".into(), go(&plan, &Firm { daily_from_high: true, ..firm }))?,
    ];
    put(&mut o, "all three together".into(), go(&double, &Firm { cost: 0.002, trailing: true, daily_from_high: true, ..firm }))?;
    put(&mut o, "only one payout is ever received".into(), go(&plan, &Firm { one_payout: true, ..firm }))?;
    for c in [0.5, 0.0] {
        put(&mut o, format!("the firm credits {:.0}% of the funding due", 100.0 * c), go(&Plan { credit: c, ..plan }, &firm))?;
    }
    put(&mut o, "One-Step $100K, 749 $ (10%, 8% floor, 4% daily)".into(), go(&plan, &Firm { fee: 749.0, stages: 1, target: [0.10, 0.0], max_loss: 0.08, daily: 0.04, min_days: 3, ..firm }))?;

    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let g = against(&t_new, &wins[1]);
    let g1 = g[0].1 > 0.95 && g[1].1 > 0.95 && against(&t_new, &wins[2])[0].0 > 0.0 && against(&t_new, &wins[3])[0].0 > 0.0;
    let g2 = real_ev > 0.0 && evs[2] > 0.0 && evs[3] > 0.0 && evs[4] > 0.0;
    let g3 = pr.iter().all(|e| *e > 0.0);
    let g4 = corrected > none_ev;
    writeln!(o, "\nGATES: 1 skill on new coins {} | 2 goal {} | 3 prudence {} | 4 not just the contract {} ({corrected:+.0} against {none_ev:+.0} $)", ok(g1), ok(g2), ok(g3), ok(g4))?;
    let r8 = |x: f64| (x * 1e8).round() / 1e8;
    let off = t_all.book.len() - t_new.book.len();
    js.insert("universe".into(), json!(uj));
    js.insert("tests".into(), json!(tj));
    js.insert("stops".into(), json!([t_all.stops, t_new.stops]));
    js.insert("gates".into(), json!([g1, g2, g3, g4]));
    js.insert("daily".into(), json!(t_all.book.iter().enumerate().map(|(i, x)| json!([x.date, r8(x.net), r8(x.worst), i.checked_sub(off).map(|k| r8(t_new.book[k].net))])).collect::<Vec<_>>()));

    // the observation on gold
    writeln!(o, "\nOBSERVATION: the same gold twice, in one account (less than a year, no gate)")?;
    let id: Vec<usize> = pm::GOLD.iter().filter_map(|s| w.perps.iter().position(|p| p.sym == *s)).collect();
    let g0 = d(2025, 12, 20);
    for &i in &id {
        let v: Vec<f64> = (ct::idx(g0)..n).filter(|&t| w.perps[i].fund[t].is_finite()).map(|t| w.perps[i].fund[t]).collect();
        writeln!(o, "   {:<9} funding paid by longs {:>+6.1}% a year over {} days, median volume {:>6.0} M$ a day", w.perps[i].sym, 36500.0 * v.iter().sum::<f64>() / v.len() as f64, v.len(), w.perps[i].qv30[n - 1] / 1e6)?;
    }
    let pair = pm::same_asset(w, &id, 0.95);
    let one = Plan { sigma: 1.0, ..plan };
    let first = ct::date(pair.w.iter().enumerate().position(|(t, x)| t >= ct::idx(g0) && !x.is_empty()).unwrap_or(ct::idx(g0)) + 1);
    let (gold, gs) = pm::simulate(w, &[&pair], 1.0, &one, first, z);
    let s = ct::stats(&gold);
    writeln!(o, "   long the cheapest, short the dearest, 0.95× each, {first} → {z}: net {:+.1}% a year (funding {:+.1}%, costs −{:.1}%, price {:+.1}%), volatility {:.1}% a year, Sharpe {:+.2}, max drawdown {:.1}%, worst open {:+.2}%, {gs} stops", 100.0 * f(&s, "mean_year"), -100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"), 100.0 * (f(&s, "mean_year") + f(&s, "funding_year") + f(&s, "cost_year")), 100.0 * f(&s, "vol_year"), f(&s, "sharpe"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"))?;
    js.insert("gold".into(), s);
    js.insert("account".into(), json!(res));

    // survivorship: market caps ignored, so that dead coins without one come back
    drop(t_new);
    let mut perps = world.perps;
    pm::volume_only(&mut perps);
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let get = |b: &str| coins.iter().find(|c| c.base == b).unwrap();
    let w2 = World::new(perps, &[get("BTC"), get("ETH")], vec![], vec![0.0; n]);
    let (a2, n2) = pm::allowed_universe(&w2.perps);
    writeln!(o, "\nSURVIVORSHIP CHECK: every coin with 5 M$ of volume, market cap unknown or not")?;
    let mut sj = vec![];
    for (name, u) in [("NEW", &n2), ("ALL", &a2)] {
        let t = test(&w2, &pm::daily_members(u, n), &plan, a0, z, 200, 0x0AD3_0000);
        let g = against(&t, &wins[1]);
        writeln!(o, "   {name}: net Sharpe {}| 2023–2026 better than {:.0}% of random books after costs, {:.0}% before", wins.iter().map(|x| format!("{} {:+.2}  ", x.0, sharpe(&cut(&t.book, x)))).collect::<String>(), 100.0 * g[0].1, 100.0 * g[1].1)?;
        let e = f(&boot(&cut(&t.book, &wins[1]), &firm, 51), "ev");
        writeln!(o, "        EV bootstrap 2023–2026 {e:+.0} $")?;
        sj.push(json!({"universe": name, "sharpe": wins.iter().map(|x| json!([x.0, sharpe(&cut(&t.book, x))])).collect::<Vec<_>>(), "ev": e}));
    }
    js.insert("survivorship".into(), json!(sj));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
