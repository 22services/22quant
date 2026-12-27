//! `q22 coin-pairs` (Addendum AQ): arbitrage inside one account. Two coins that move together, one bought and one sold when a gap opens,
//! with and without break-even.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use q22_research::coin_pairs::{book, form, trade, Cfg, Hours, Pair, Rule, Trade, Why};
use q22_research::crypto_trend::{self as ct, Day, Rng};
use q22_research::phases::{correlation, newey_west_t};
use q22_research::premia::{self as pm, World};
use serde_json::{json, Value};

use crate::betas_cli::{ev, flat, nets, LAG};
use crate::carry_book_cli::RISK;
use crate::premia_cli::{cut, d, f, Win};

const COST: f64 = 0.001;
const DRAWS: u64 = 100;
const MAIN: Cfg = Cfg { cost: COST, late: 1, break_even: false };

/// `f` on every item, on all the processor's cores, results in order.
fn spread<T: Sync, R: Send>(x: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get());
    let size = x.len().div_ceil(n).max(1);
    std::thread::scope(|s| {
        let v: Vec<_> = x.chunks(size).map(|c| s.spawn(|| c.iter().map(&f).collect::<Vec<R>>())).collect();
        v.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn average(x: impl Iterator<Item = f64>) -> f64 {
    let (n, s) = x.fold((0u32, 0.0), |a, x| (a.0 + 1, a.1 + x));
    s / n as f64
}

/// The trades of the weeks that start inside the window.
fn during(v: &[Trade], w: &Win) -> Vec<Trade> {
    v.iter().filter(|x| (w.1..=w.2).contains(&ct::date(x.sunday + 1))).copied().collect()
}

fn describe(v: &[Trade]) -> Value {
    let net: Vec<f64> = v.iter().map(|x| 100.0 * x.net()).collect();
    let part = |k: Why| 100.0 * v.iter().filter(|x| x.why == k).count() as f64 / v.len() as f64;
    json!({
        "trades": v.len(), "win": 100.0 * net.iter().filter(|x| **x > 0.0).count() as f64 / v.len() as f64,
        "average_win": average(net.iter().copied().filter(|x| *x > 0.0)), "average_loss": average(net.iter().copied().filter(|x| *x <= 0.0)),
        "average": average(net.iter().copied()), "price": 100.0 * average(v.iter().map(|x| x.price)), "funding": 100.0 * average(v.iter().map(|x| x.fund)), "cost": 100.0 * average(v.iter().map(|x| x.cost)),
        "hours": average(v.iter().map(|x| (x.close - x.open) as f64)),
        "closed": part(Why::Closed), "break_even": part(Why::BreakEven), "week": part(Why::Week), "gone": part(Why::Gone),
        // the cost of $1 traded at which the average trade makes nothing
        "bearable_cost": 100.0 * average(v.iter().map(|x| x.price + x.fund)) / average(v.iter().map(|x| x.cost)) * COST,
    })
}

pub fn run(dir: &Path, caps: &str, out: &Path) -> Result<()> {
    let (w, s, _) = crate::forward_cli::book(dir, caps)?;
    let w: &World = &w;
    let n = w.perps[0].c.len();
    let z = d(2026, 11, 30).min(ct::date(n - 1));
    let start = ct::date(s.k.iter().position(|k| *k > 0.0).unwrap() + 1);
    let funding = pm::simulate(w, &[&s], 1.0, &RISK, start, z).0;
    let h = Hours::new(w, ct::idx(d(2021, 5, 31)), ct::idx(z));
    let members = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
    // the Sundays whose close starts a week that ends inside the data
    let sundays: Vec<usize> = (ct::idx(d(2021, 7, 4))..).step_by(7).take_while(|t| t + 7 <= ct::idx(z)).collect();
    let who = |t: usize| -> Vec<usize> { members[t].iter().copied().filter(|&i| w.perps[i].allowed[t] && w.perps[i].c[t].is_finite()).collect() };
    let wins: [Win; 4] = [("2021-07–2022", d(2021, 7, 1), d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z)];
    let test = &wins[1];

    let (mut o, mut js) = (String::new(), serde_json::Map::new());
    writeln!(o, "Addendum AQ — two coins of the same account, {} weeks from {} to {z}; results in % of the pair's size (both sides)", sundays.len(), ct::date(sundays[0] + 1))?;
    writeln!(o, "contracts that could be paired, on average: {:.0}", average(sundays.iter().map(|&t| who(t).len() as f64)))?;
    let mut gates: Vec<(String, bool, bool)> = vec![];
    let mut better = vec![];
    for (rule, title) in [(Rule::Cointegration, "COINTEGRATION"), (Rule::Distance, "DISTANCE")] {
        let weeks: Vec<(usize, Vec<Pair>)> = spread(&sundays, |&t| (t, form(&h, &who(t), h.end(t), rule, None)));
        writeln!(o, "\n═══ {title}: {:.1} pairs a week on average ═══", average(weeks.iter().map(|x| x.1.len() as f64)))?;
        let mut averages = vec![];
        for break_even in [false, true] {
            let name = format!("{}{}", title.to_lowercase(), if break_even { ", break-even" } else { "" });
            let b = book(&h, w, &weeks, &Cfg { break_even, ..MAIN });
            let days: Vec<Day> = b.days(RISK.sigma, RISK.cap);
            let mut rows = vec![];
            writeln!(o, "\n{name}")?;
            let (mut bar, mut beside) = (true, true);
            for (i, x) in wins.iter().enumerate() {
                let v = describe(&during(&b.trades, x));
                let c = cut(&days, x);
                let st = ct::stats(&c);
                let nw = newey_west_t(&nets(&c), LAG);
                let g = |k: &str| f(&v, k);
                // half of the risk in each book, on their common days
                let pairs: Vec<(f64, f64)> = c.iter().filter_map(|y| Some((y.net, funding.iter().find(|q| q.date == y.date)?.net))).collect();
                let (alone, both) = (newey_west_t(&pairs.iter().map(|p| p.1).collect::<Vec<_>>(), LAG), newey_west_t(&pairs.iter().map(|p| 0.5 * (p.0 + p.1)).collect::<Vec<_>>(), LAG));
                writeln!(o, "   {:<13} {:>5} trades, {:.0}% win (+{:.2} / {:.2}), average {:+.3}% = price {:+.3} funding {:+.3} costs −{:.3} | {:.0} hours | closed {:.0}%, break-even {:.0}%, end of week {:.0}%, gone {:.0}%", x.0, g("trades"), g("win"), g("average_win"), g("average_loss"), g("average"), g("price"), g("funding"), g("cost"), g("hours"), g("closed"), g("break_even"), g("week"), g("gone"))?;
                writeln!(o, "                 book: {:+.1}% a year, Sharpe {:+.2}, t {:+.2}, allowing for phases {nw:+.2} | {:.2}× the balance | with the funding book: correlation {:+.2}, t {alone:+.2} alone, {both:+.2} with half of the risk here", 100.0 * f(&st, "mean_year"), f(&st, "sharpe"), f(&st, "t"), f(&st, "gross"), correlation(&pairs))?;
                if i == 0 {
                    bar &= f(&st, "mean_year") > 0.0;
                }
                if i == 1 {
                    bar &= nw >= 3.0;
                }
                if i < 2 {
                    beside &= both > alone;
                    averages.push(g("average"));
                }
                rows.push(json!({"window": x.0, "trades": v, "book": st, "t_phases": nw, "alone": alone, "both": both}));
            }
            let v = cut(&days, test);
            let e = [ev(&v, 20), ev(&v, 90), ev(&flat(&v), 90)];
            writeln!(o, "   an evaluation, 2023–2026: {:+.0} $ (blocks of 20 days), {:+.0} $ (90 days); the same book without its average {:+.0} $ | days with a fall of 3% or more: {}", e[0], e[1], e[2], v.iter().filter(|x| x.drop >= RISK.stop).count())?;
            // liquid pairs against the others (the lower of the two volumes), 2023–2026
            let t = during(&b.trades, test);
            let volume = |x: &Trade| w.perps[x.a].qv30[x.sunday].min(w.perps[x.b].qv30[x.sunday]);
            let mut q: Vec<f64> = t.iter().map(volume).collect();
            q.sort_by(f64::total_cmp);
            let m = q[q.len() / 2];
            let half = |liquid: bool| average(t.iter().filter(|x| (volume(x) >= m) == liquid).map(|x| 100.0 * x.price));
            let bearable = [&wins[0], test].map(|x| f(&describe(&during(&b.trades, x)), "bearable_cost"));
            writeln!(o, "   cost of $1 traded at which the average trade makes nothing: {:.3}% in 2021–22, {:.3}% in 2023–26 | price, 2023–26: {:+.3}% on pairs that trade more than {:.0} M$ a day, {:+.3}% on the others", bearable[0], bearable[1], half(true), m / 1e6, half(false))?;
            // carried out at once
            let now = book(&h, w, &weeks, &Cfg { break_even, late: 0, ..MAIN });
            let a = [&wins[0], test].map(|x| describe(&during(&now.trades, x)));
            writeln!(o, "   carried out at once instead of an hour later: average trade {:+.3}% in 2021–22, {:+.3}% in 2023–26 (price {:+.3}%, {:+.3}%)", f(&a[0], "average"), f(&a[1], "average"), f(&a[0], "price"), f(&a[1], "price"))?;
            js.insert(name.clone(), json!({"rows": rows, "ev": e, "at_once": a, "liquid": [half(true), half(false)], "daily": days.iter().map(|x| json!([x.date.to_string(), x.net])).collect::<Vec<_>>(),
                "trades": b.trades.iter().map(|x| json!([w.perps[x.a].sym, w.perps[x.b].sym, ct::date(x.sunday).to_string(), x.open, x.close, x.price, x.fund, x.cost, format!("{:?}", x.why)])).collect::<Vec<_>>()}));
            gates.push((name, bar, beside));
        }
        better.push([averages[2] > averages[0], averages[3] > averages[1]]);
        // the same rule on pairs drawn at random
        let draws: Vec<u64> = (1..=DRAWS).collect();
        let r: Vec<[[f64; 2]; 2]> = spread(&draws, |&k| {
            let mut rng = Rng(k.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let v: Vec<Trade> = sundays.iter().flat_map(|&t| form(&h, &who(t), h.end(t), rule, Some(&mut rng)).iter().flat_map(|q| trade(&h, w, q, t, &MAIN, &mut |_, _, _, _, _| {})).collect::<Vec<_>>()).collect();
            [&wins[0], test].map(|x| { let y = during(&v, x); [average(y.iter().map(|x| 100.0 * x.price)), average(y.iter().map(|x| 100.0 * x.net()))] })
        });
        for (i, x) in [&wins[0], test].iter().enumerate() {
            let c = |j: usize| { let mut v: Vec<f64> = r.iter().map(|y| y[i][j]).collect(); v.sort_by(f64::total_cmp); (average(v.iter().copied()), v[DRAWS as usize / 20], v[DRAWS as usize * 19 / 20]) };
            let (p, q) = (c(0), c(1));
            writeln!(o, "{}pairs drawn at random (without break-even), {}: average trade {:+.3}% after costs (90% of draws {:+.3} to {:+.3}), price {:+.3}% ({:+.3} to {:+.3})", if i == 0 { "\n" } else { "" }, x.0, q.0, q.1, q.2, p.0, p.1, p.2)?;
            js.insert(format!("{} at random, {}", title.to_lowercase(), x.0), json!({"net": [q.0, q.1, q.2], "price": [p.0, p.1, p.2]}));
        }
    }
    let say = |x: bool| if x { "PASS" } else { "FAIL" };
    writeln!(o)?;
    for (name, a, b) in &gates {
        writeln!(o, "GATES OF ADDENDUM AQ, {name}: 1 the owner's bar {} | 2 beside the funding book {}", say(*a), say(*b))?;
    }
    let yes = |x: bool| if x { "yes" } else { "no" };
    writeln!(o, "DOES BREAK-EVEN IMPROVE THE AVERAGE TRADE? cointegration: 2021–22 {}, 2023–26 {} | distance: 2021–22 {}, 2023–26 {}", yes(better[0][0]), yes(better[0][1]), yes(better[1][0]), yes(better[1][1]))?;
    js.insert("gates".into(), json!(gates));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
