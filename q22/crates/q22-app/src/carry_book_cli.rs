//! `q22 carry-book`: Addendum AD report. Cross-sectional carry on the perpetuals HyroTrader's contract allows,
//! judged on the coins Addendum AC never used, then on the account.

use std::fmt::Write;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use q22_research::contract_book::{Plan, PLAN};
use q22_research::crypto_trend::{self as ct, Attempt, Coin, Day, Firm, Rng, HYRO_2STEP_100K};
use q22_research::premia::{self as pm, CapRule, Perp, Score, Sleeve, World};
use serde_json::{json, Value};

use crate::premia_cli::{boot, corr, cut, d, f, line, sharpe, Win, H};

pub const FIRM: Firm = HYRO_2STEP_100K;
pub const RISK: Plan = Plan { sigma: 0.0075, cap: 1.9, ..PLAN };

/// What Addenda AF and AG change in the book.
#[derive(Clone, Copy)]
pub struct Style {
    pub by_risk: bool,
    pub until_median: bool,
}

impl Style {
    pub fn world(self, w: World) -> World {
        let w = if self.by_risk { w.by_risk() } else { w };
        if self.until_median { w.until_median() } else { w }
    }
    pub fn title(self) -> &'static str {
        match (self.by_risk, self.until_median) {
            (false, false) => "",
            (true, false) => "Addendum AF — weights in inverse proportion to volatility\n",
            (false, true) => "A coin is kept until its funding crosses the median, equal weights\n",
            (true, true) => "Addendum AG — weights in inverse proportion to volatility, a coin is kept until its funding crosses the median\n",
        }
    }
}

/// Funding received minus costs, the price moves left out: (% a year, t).
pub fn left_of_the_payment(v: &[Day]) -> (f64, f64) {
    let s = ct::stats(&v.iter().map(|x| Day { net: -x.fund - x.cost, ..*x }).collect::<Vec<_>>());
    (100.0 * f(&s, "mean_year"), f(&s, "t"))
}

fn gross(v: &[Day]) -> Vec<Day> {
    v.iter().map(|x| Day { net: x.net + x.cost, ..*x }).collect()
}

pub struct Data {
    pub wins: [Win; 5],
    pub years: [Win; 7],
    pub a0: NaiveDate,
    pub z: NaiveDate,
    /// risk, stop and trading costs of the account
    pub plan: Plan,
}

pub struct Tested {
    pub book: Vec<Day>,
    /// the strategies of the book, at equal risk
    pub sleeves: Vec<Sleeve>,
    stops: u32,
    random: Vec<Vec<Day>>,
    pub from: NaiveDate,
}

impl Tested {
    fn again(&self, w: &World, plan: &Plan, from: NaiveDate, to: NaiveDate) -> Vec<Day> {
        pm::simulate(w, &self.sleeves.iter().collect::<Vec<_>>(), self.sleeves.len() as f64, plan, from, to).0
    }
}

/// What `evaluate` judges: one book on its skill, one on the account.
pub struct What {
    pub skill: (&'static str, Vec<Score>),
    /// the skill is judged on the coins Addendum AC never held (AD to AG)
    pub new_coins: bool,
    pub account: (&'static str, Vec<Score>),
}

impl What {
    pub fn carry() -> What {
        What { skill: ("NEW (coins no test has used)", vec![Score::Carry]), new_coins: true, account: ("ALL (every allowed coin)", vec![Score::Carry]) }
    }
}

impl Data {
    /// The periods of the addendum, up to `z`.
    pub fn new(z: NaiveDate) -> Data {
        let a0 = d(2020, 7, 1);
        Data {
            a0,
            z,
            plan: RISK,
            wins: [("2020-07–2022", a0, d(2022, 12, 31)), ("2023–2026", d(2023, 1, 1), z), ("2023–2024", d(2023, 1, 1), d(2024, 12, 31)), ("2025–2026", d(2025, 1, 1), z), ("after 2023-08-01", d(2023, 8, 1), z)],
            years: [("2020", a0, d(2020, 12, 31)), ("2021", d(2021, 1, 1), d(2021, 12, 31)), ("2022", d(2022, 1, 1), d(2022, 12, 31)), ("2023", d(2023, 1, 1), d(2023, 12, 31)), ("2024", d(2024, 1, 1), d(2024, 12, 31)), ("2025", d(2025, 1, 1), d(2025, 12, 31)), ("2026", d(2026, 1, 1), z)],
        }
    }

    /// The strategies `scores` at equal risk in one account, from the first day all of them are sized, and random books:
    /// the same machine, each strategy given the scores of other coins.
    pub fn book(&self, w: &World, members: &[Vec<usize>], scores: &[Score], books: usize, seed: u64) -> Tested {
        let run = |s: &[Sleeve], from| pm::simulate(w, &s.iter().collect::<Vec<_>>(), s.len() as f64, &self.plan, from, self.z);
        let sleeves: Vec<Sleeve> = scores.iter().map(|&s| pm::cross_section(w, members, s, None)).collect();
        let from = ct::date(sleeves.iter().map(|s| s.k.iter().position(|k| *k > 0.0).unwrap_or(0) + 1).max().unwrap()).max(self.a0);
        let (book, stops) = run(&sleeves, from);
        let random = std::thread::scope(|s| {
            let h: Vec<_> = (0..4u64)
                .map(|k| {
                    s.spawn(move || {
                        let mut rng = Rng(seed + 104_729 * (k + 1));
                        (0..books / 4).map(|_| run(&scores.iter().map(|&s| pm::cross_section(w, members, s, Some(&pm::swaps(members, &mut rng)))).collect::<Vec<_>>(), from).0).collect::<Vec<_>>()
                    })
                })
                .collect();
            h.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        Tested { book, sleeves, stops, random, from }
    }

    /// Net Sharpe in 2023–2026 of the book ALL when a coin leaves as soon as it is out of the 30% (Addendum AF).
    pub fn without_memory(&self, w: &mut World) -> f64 {
        let leave = std::mem::replace(&mut w.leave, pm::ENTER);
        let m = pm::daily_members(&pm::allowed_universe(&w.perps).0, w.members.len());
        let b = pm::simulate(w, &[&pm::cross_section(w, &m, Score::Carry, None)], 1.0, &self.plan, self.a0, self.z).0;
        w.leave = leave;
        sharpe(&cut(&b, &self.wins[1]))
    }

    fn table(&self, o: &mut String, w: &World, name: &str, t: &Tested, tj: &mut Vec<Value>) -> Result<()> {
        writeln!(o, "\n{name}, from {} — stopped on {} days of {}", t.from, t.stops, t.book.len())?;
        for x in self.wins.iter().chain(&self.years).filter(|x| x.2 > t.from) {
            let s = ct::stats(&cut(&t.book, x));
            let g = sharpe(&gross(&cut(&t.book, x)));
            writeln!(o, "   {:<17} net {:>+6.1}%  daily volatility {:.2}%  Sharpe {:>+5.2}  t {:>+5.2}  (before costs {g:>+5.2})  max drawdown {:>4.1}%  worst open {:>+5.1}% | positions {:>3.0}%, funding {:>+5.1}%, costs {:>4.1}%", x.0, 100.0 * f(&s, "mean_year"), 100.0 * f(&s, "vol_year") / 365f64.sqrt(), f(&s, "sharpe"), f(&s, "t"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"), 100.0 * f(&s, "gross"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"))?;
            tj.push(json!({"universe": name, "window": x.0, "stats": s, "sharpe_gross": g}));
        }
        let s = ct::stats(&t.book);
        writeln!(o, "   whole history     Sharpe {:+.2}, t {:+.2}; average {:.0} positions, largest sum {:.2}×", f(&s, "sharpe"), f(&s, "t"), t.book.iter().map(|x| x.coins as f64).sum::<f64>() / t.book.len() as f64, t.book.iter().map(|x| x.gross).fold(0.0, f64::max))?;
        for s in &t.sleeves {
            writeln!(o, "   raw book (50% long, 50% short), % a year: {}", self.years.iter().filter(|x| x.2 > t.from).map(|y| {
                let p = pm::parts(w, s, ct::idx(y.1.max(t.from))..=ct::idx(y.2));
                format!("{} funding {:+.1} price {:+.1} costs −{:.1}; ", y.0, 36500.0 * p[0], 36500.0 * p[1], 36500.0 * p[2] * self.plan.cost)
            }).collect::<String>())?;
        }
        for x in self.wins.iter().filter(|x| x.2 > t.from) {
            let v = cut(&t.book, x);
            let (left, tl) = left_of_the_payment(&v);
            let p = ct::stats(&v.iter().map(|x| Day { net: x.net + x.fund + x.cost, ..*x }).collect::<Vec<_>>());
            let s = ct::stats(&v);
            writeln!(o, "   where it comes from, {:<17} funding {:>+5.1}% a year − costs {:>4.1}% = left of the payment {left:>+5.1}% (t {tl:+.1}); price moves {:>+5.1}% (t {:+.1})", x.0, -100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"), 100.0 * f(&p, "mean_year"), f(&p, "t"))?;
            tj.push(json!({"universe": name, "window": x.0, "left_of_the_payment": [left, tl], "price_moves": [100.0 * f(&p, "mean_year"), f(&p, "t")]}));
        }
        for x in self.wins.iter().filter(|x| x.2 > t.from) {
            let g = against(t, x);
            writeln!(o, "   against {} random books, {:<17} after costs {:>+5.2}, better than {:>5.1}% (mean {:+.2}, 95%: {:+.2}) | before costs {:>+5.2}, better than {:>5.1}% (mean {:+.2}, 95%: {:+.2})", t.random.len(), x.0, g[0].0, 100.0 * g[0].1, g[0].2, g[0].3, g[1].0, 100.0 * g[1].1, g[1].2, g[1].3)?;
            tj.push(json!({"universe": name, "window": x.0, "random_net": g[0], "random_gross": g[1]}));
        }
        Ok(())
    }

    /// The four gates of the addendum on one version of the low-cap rule: (report, gates, account's book, skill's book).
    pub fn evaluate(&self, o: &mut String, w: &World, what: &What, label: &str, books: usize, seed: u64) -> Result<(Value, [bool; 4], Tested, Tested)> {
        let n = w.members.len();
        let (u_all, u_new) = pm::allowed_universe(&w.perps);
        let (all, new) = (pm::daily_members(&u_all, n), pm::daily_members(&u_new, n));
        writeln!(o, "\n════ {label} ════\n\nCOINS (average a day)")?;
        let mut uj = vec![];
        for y in &self.years {
            let t: Vec<usize> = (ct::idx(y.1)..=ct::idx(y.2)).collect();
            let m = |g: &dyn Fn(usize) -> usize| t.iter().map(|&t| g(t)).sum::<usize>() as f64 / t.len() as f64;
            let ok = |v: &[usize], t: usize| v.iter().filter(|&&i| w.perps[i].c[t].is_finite() && w.perps[i].allowed[t]).count();
            let (a, b, c) = (m(&|t| ok(&all[t], t)), m(&|t| ok(&new[t], t)), m(&|t| w.members[t].len() - ok(&w.members[t], t)));
            writeln!(o, "   {}: {a:>5.1} allowed, {b:>5.1} of them NEW; {c:>4.1} of Addendum AC's 50 are not allowed", y.0)?;
            uj.push(json!({"year": y.0, "allowed": a, "new": b, "ac_not_allowed": c}));
        }
        let t_new = self.book(w, if what.new_coins { &new } else { &all }, &what.skill.1, books, seed);
        let t_all = self.book(w, &all, &what.account.1, books, seed + 0x1_0000);
        let mut tj = vec![];
        self.table(o, w, what.skill.0, &t_new, &mut tj)?;
        self.table(o, w, what.account.0, &t_all, &mut tj)?;
        let test = &self.wins[1];
        let old = pm::simulate(w, &[&pm::cross_section(w, if what.new_coins { &w.members } else { &all }, Score::Carry, None)], 1.0, &self.plan, self.a0, self.z).0;
        let name = |x: &'static str| x.split(' ').next().unwrap();
        writeln!(o, "\n   correlation 2023–2026: {0} with {1} {2:+.2}, {0} with {3} {4:+.2}", name(what.skill.0), name(what.account.0), corr(&cut(&t_new.book, test), &cut(&t_all.book, test)), if what.new_coins { "the 50 coins of Addendum AC" } else { "the funding book alone" }, corr(&cut(&t_new.book, test), &cut(&old, test)))?;

        writeln!(o, "\nTHE ACCOUNT, book {}, HyroTrader Two-Step $100K, {} $", name(what.account.0), FIRM.fee)?;
        let mut res = vec![];
        let mut put = |o: &mut String, label: String, s: Value| -> Result<f64> {
            writeln!(o, "   {label:<56} {}", line(&s))?;
            let e = f(&s, "ev");
            res.push(json!({"case": label, "summary": s}));
            Ok(e)
        };
        let main = &t_all.book;
        let oos = cut(main, test);
        let real_ev = put(o, "(a) real history, a start every 5 days, 2023–2026".into(), ct::summary(&ct::rolling(&oos, &FIRM, H, 5), &FIRM))?;
        let mut evs = vec![];
        for x in &self.wins {
            evs.push(put(o, format!("(b) bootstrap, {}", x.0), boot(&cut(main, x), &FIRM, 51))?);
        }
        put(o, format!("    bootstrap of the whole history, from {}", t_all.from), boot(main, &FIRM, 51))?;
        for x in &self.years[3..] {
            put(o, format!("    bootstrap of {} alone", x.0), boot(&cut(main, x), &FIRM, 51))?;
        }
        let u = ct::ev_uncertainty(&oos, &FIRM, H, 300, 400, 53);
        let q = |p: f64| u[((u.len() - 1) as f64 * p) as usize];
        let corrected = 2.0 * evs[1] - u.iter().sum::<f64>() / u.len() as f64;
        writeln!(o, "   (c) 2023–2026: EV 90% range {:+.0} … {:+.0} $; EV > 0 in {:.0}% of resampled histories; bias-corrected EV {corrected:+.0} $", q(0.05), q(0.95), 100.0 * u.iter().filter(|x| **x > 0.0).count() as f64 / u.len() as f64)?;
        let v: Vec<Attempt> = t_all.random.iter().flat_map(|b| ct::rolling(&cut(b, test), &FIRM, H, 50)).collect();
        let none_ev = put(o, format!("no-edge books, {} attempts in 2023–2026", v.len()), ct::summary(&v, &FIRM))?;

        writeln!(o, "\nPRUDENCE, bootstrap on 2023–2026")?;
        let go = |plan: &Plan, firm: &Firm| boot(&cut(&t_all.again(w, plan, self.a0.max(t_all.from), self.z), test), firm, 54);
        let double = Plan { cost: 2.0 * self.plan.cost, stop_cost: 2.0 * self.plan.stop_cost, ..self.plan };
        let pr = [
            put(o, "costs doubled".into(), go(&double, &Firm { cost: 0.002, ..FIRM }))?,
            put(o, "the 10% floor trails the best balance".into(), go(&self.plan, &Firm { trailing: true, ..FIRM }))?,
            put(o, "daily limit measured from the day's high".into(), go(&self.plan, &Firm { daily_from_high: true, ..FIRM }))?,
        ];
        put(o, "all three together".into(), go(&double, &Firm { cost: 0.002, trailing: true, daily_from_high: true, ..FIRM }))?;
        put(o, "only one payout is ever received".into(), go(&self.plan, &Firm { one_payout: true, ..FIRM }))?;
        for c in [0.5, 0.0] {
            put(o, format!("the firm credits {:.0}% of the funding due", 100.0 * c), go(&Plan { credit: c, ..self.plan }, &FIRM))?;
        }
        put(o, "One-Step $100K, 749 $ (10%, 8% floor, 4% daily)".into(), go(&self.plan, &Firm { fee: 749.0, stages: 1, target: [0.10, 0.0], max_loss: 0.08, daily: 0.04, min_days: 3, ..FIRM }))?;

        let g = against(&t_new, test);
        let gates = [
            g[0].1 > 0.95 && g[1].1 > 0.95 && against(&t_new, &self.wins[2])[0].0 > 0.0 && against(&t_new, &self.wins[3])[0].0 > 0.0,
            real_ev > 0.0 && evs[2] > 0.0 && evs[3] > 0.0 && evs[4] > 0.0,
            pr.iter().all(|e| *e > 0.0),
            corrected > none_ev,
        ];
        let ok = |b: bool| if b { "PASS" } else { "FAIL" };
        writeln!(o, "\nGATES ({label}): 1 skill on new coins {} | 2 goal {} | 3 prudence {} | 4 not just the contract {} ({corrected:+.0} against {none_ev:+.0} $)", ok(gates[0]), ok(gates[1]), ok(gates[2]), ok(gates[3]))?;
        let r8 = |x: f64| (x * 1e8).round() / 1e8;
        let other = |day: NaiveDate| (day - t_new.from).num_days().try_into().ok().and_then(|k: usize| t_new.book.get(k));
        let daily: Vec<Value> = t_all.book.iter().map(|x| json!([x.date, r8(x.net), r8(x.worst), other(x.date).map(|y| r8(y.net))])).collect();
        Ok((json!({"universe": uj, "tests": tj, "stops": [t_all.stops, t_new.stops], "account": res, "bias_corrected": corrected, "no_edge": none_ev, "gates": gates, "daily": daily}), gates, t_all, t_new))
    }
}

/// net and gross Sharpe against the random books: (book, share beaten, their mean, their 95%)
pub fn against(t: &Tested, x: &Win) -> [(f64, f64, f64, f64); 2] {
    [false, true].map(|g| {
        let s = |v: &[Day]| sharpe(&if g { gross(&cut(v, x)) } else { cut(v, x) });
        let mut v: Vec<f64> = t.random.iter().map(|b| s(b)).collect();
        v.sort_by(|a, b| a.total_cmp(b));
        let b = s(&t.book);
        (b, v.iter().filter(|y| **y < b).count() as f64 / v.len() as f64, v.iter().sum::<f64>() / v.len() as f64, v[v.len() * 95 / 100])
    })
}

/// Binance's perpetuals with market caps, funding and hours.
pub fn load_perps(dir: &Path, caps: &str) -> Result<Vec<Perp>> {
    let mut p = pm::load(&dir.join("perp_daily.csv"), &dir.join("binance_daily.csv"))?;
    pm::load_caps(&dir.join(caps), &mut p)?;
    for x in ["", "_wide"] {
        pm::load_funding(&dir.join(format!("perp_funding{x}.csv")), &mut p)?;
        pm::load_hours(&dir.join(format!("perp_1h{x}.csv")), &mut p)?;
    }
    // the current month, when it was asked for (`q22 fetch-forward --now`)
    let now = dir.join(crate::perp_fetch::NOW);
    if now.exists() {
        pm::load_funding(&now, &mut p)?;
    }
    Ok(p)
}

pub fn run(dir: &Path, caps: &str, style: Style, out: &Path) -> Result<()> {
    let (a0, z) = (d(2020, 7, 1), d(2026, 11, 30));
    let dt = Data::new(z);
    let perps = load_perps(dir, caps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let get = |b: &str| -> &Coin { coins.iter().find(|c| c.base == b).unwrap() };
    let n = perps[0].c.len();
    let world = |mut perps: Vec<Perp>, rule: Option<CapRule>| -> World {
        if let Some(r) = rule {
            pm::allow(&mut perps, r);
        }
        style.world(World::new(perps, &[get("BTC"), get("ETH")], vec![], vec![0.0; n]))
    };
    let mut o = String::new();
    let mut js = serde_json::Map::new();
    o += style.title();
    writeln!(o, "Addendum AD — cross-sectional carry on the coins the contract allows, σ* {:.2}% a day, costs {:.0} bp, market caps from {caps}", 100.0 * RISK.sigma, 1e4 * RISK.cost)?;

    let mut w = world(perps, Some(CapRule::Known));
    let (a, ga, t_all, _) = dt.evaluate(&mut o, &w, &What::carry(), "BASE: a coin without a known market cap is forbidden", 1000, 0x0AD1_0000)?;
    js.insert("base".into(), a);
    let test = &dt.wins[1];
    let mut memory = vec![];
    if style.until_median {
        memory.push([sharpe(&cut(&t_all.book, test)), dt.without_memory(&mut w)]);
    }

    // fragility
    let (u_all, u_new) = pm::allowed_universe(&w.perps);
    let (all, new) = (pm::daily_members(&u_all, n), pm::daily_members(&u_new, n));
    writeln!(o, "\nFRAGILITY (base)")?;
    let show = |o: &mut String, name: &str, v: &[Day]| -> Result<Value> {
        let e = f(&boot(&cut(v, test), &FIRM, 51), "ev");
        writeln!(o, "   {name:<58} net Sharpe {}| EV 2023–2026 {e:+.0} $", dt.wins.iter().map(|x| format!("{} {:+.2}  ", x.0, sharpe(&cut(v, x)))).collect::<String>())?;
        Ok(json!({"case": name, "ev": e, "sharpe": dt.wins.iter().map(|x| json!([x.0, sharpe(&cut(v, x))])).collect::<Vec<_>>()}))
    };
    let mut fj = vec![show(&mut o, "ALL, as registered", &t_all.book)?];
    for (name, m, from) in [("(a) ALL, every trade one day late", &all, a0), ("(a) NEW, every trade one day late", &new, d(2021, 4, 15))] {
        fj.push(show(&mut o, name, &pm::simulate(&w, &[&pm::cross_section_late(&w, m, Score::Carry, None, 1)], 1.0, &RISK, from, z).0)?);
    }
    let days = ct::idx(test.1)..=ct::idx(test.2);
    let by = pm::by_contract(&w, &t_all.sleeves[0], RISK.sigma, days.clone());
    let mut order: Vec<usize> = (0..by.len()).collect();
    order.sort_by(|a, b| by[*b].total_cmp(&by[*a]));
    let total: f64 = by.iter().sum();
    let name = |v: &[usize]| v.iter().map(|&i| format!("{} {:+.1}%", w.perps[i].base, 100.0 * by[i])).collect::<Vec<_>>().join(", ");
    writeln!(o, "   best coins 2023–2026: {} (of {:+.0}% in all, before costs)", name(&order[..10]), 100.0 * total)?;
    writeln!(o, "   worst coins: {}", name(&order.iter().rev().take(10).copied().collect::<Vec<_>>()))?;
    let mut wd = (0.0f64, NaiveDate::default(), String::new(), 0.0);
    for t in days {
        for &(i, x) in &t_all.sleeves[0].w[t - 1] {
            let p = &w.perps[i];
            if p.c[t].is_finite() {
                let r = x * t_all.sleeves[0].k[t - 1] * RISK.sigma * (p.c[t] / p.c[t - 1] - 1.0);
                if r < wd.0 {
                    wd = (r, ct::date(t), p.base.clone(), p.c[t] / p.c[t - 1] - 1.0);
                }
            }
        }
    }
    let oos = cut(&t_all.book, test);
    let low = oos.iter().min_by(|a, b| a.worst.total_cmp(&b.worst)).unwrap();
    writeln!(o, "   (c) worst open loss of a day {:+.2}% ({}), against a limit of −5%; worst single coin {:+.2}% ({} {:+.0}% on {})", 100.0 * low.worst, low.date, 100.0 * wd.0, wd.2, 100.0 * wd.3, wd.1)?;
    let best: Vec<usize> = order[..10].to_vec();
    let mut perps = w.perps;
    let kept: Vec<Vec<bool>> = best.iter().map(|&i| std::mem::replace(&mut perps[i].allowed, vec![false; n])).collect();
    let w = world(perps, None);
    let m = pm::daily_members(&pm::allowed_universe(&w.perps).0, n);
    fj.push(show(&mut o, "(b) ALL, without its ten best coins", &pm::simulate(&w, &[&pm::cross_section(&w, &m, Score::Carry, None)], 1.0, &RISK, a0, z).0)?);
    js.insert("fragility".into(), json!(fj));
    let mut perps = w.perps;
    for (i, k) in best.into_iter().zip(kept) {
        perps[i].allowed = k;
    }

    let mut w = world(perps, Some(CapRule::KnownOrUnknown));
    let (b, gb, t_other, _) = dt.evaluate(&mut o, &w, &What::carry(), "OTHER BOUND: a coin without a known market cap is allowed", 1000, 0x0AD5_0000)?;
    js.insert("other_bound".into(), b);
    if style.until_median {
        memory.push([sharpe(&cut(&t_other.book, test)), dt.without_memory(&mut w)]);
    }
    let w = world(w.perps, Some(CapRule::Ignore));
    let (u_all, u_new) = pm::allowed_universe(&w.perps);
    writeln!(o, "\nMARKET CAPS IGNORED (small and dead coins included; the contract forbids it)")?;
    let mut sj = vec![];
    for (name, u) in [("NEW", &u_new), ("ALL", &u_all)] {
        let t = dt.book(&w, &pm::daily_members(u, n), &[Score::Carry], 200, 0x0AD9_0000);
        let g = against(&t, test);
        sj.push(show(&mut o, name, &t.book)?);
        writeln!(o, "      2023–2026 better than {:.0}% of random books after costs, {:.0}% before", 100.0 * g[0].1, 100.0 * g[1].1)?;
    }
    js.insert("caps_ignored".into(), json!(sj));
    let both: Vec<bool> = (0..4).map(|k| ga[k] && gb[k]).collect();
    writeln!(o, "\nFINAL (a gate must hold under both bounds): {}", both.iter().enumerate().map(|(k, b)| format!("gate {} {}  ", k + 1, if *b { "PASS" } else { "FAIL" })).collect::<String>())?;
    js.insert("gates".into(), json!(both));
    if style.until_median {
        writeln!(o, "AGAINST THE SAME BOOK WITHOUT MEMORY (Addendum AG, gate 3), net Sharpe 2023–2026: {}", memory.iter().map(|m| format!("{:+.2} against {:+.2} {}  ", m[0], m[1], if m[0] > m[1] { "PASS" } else { "FAIL" })).collect::<String>())?;
        js.insert("against_af".into(), json!(memory));
    }

    // the observation on gold
    writeln!(o, "\nOBSERVATION: the same gold twice, in one account (less than a year, no gate)")?;
    let id: Vec<usize> = pm::GOLD.iter().filter_map(|s| w.perps.iter().position(|p| p.sym == *s)).collect();
    let g0 = d(2025, 12, 20);
    for &i in &id {
        let v: Vec<f64> = (ct::idx(g0)..n).filter(|&t| w.perps[i].fund[t].is_finite()).map(|t| w.perps[i].fund[t]).collect();
        writeln!(o, "   {:<9} funding paid by longs {:>+6.1}% a year over {} days, median volume {:>6.0} M$ a day", w.perps[i].sym, 36500.0 * v.iter().sum::<f64>() / v.len() as f64, v.len(), w.perps[i].qv30[n - 1] / 1e6)?;
    }
    let pair = pm::same_asset(&w, &id, 0.95);
    let first = ct::date(pair.w.iter().enumerate().position(|(t, x)| t >= ct::idx(g0) && !x.is_empty()).unwrap_or(ct::idx(g0)) + 1);
    let (gold, gs) = pm::simulate(&w, &[&pair], 1.0, &Plan { sigma: 1.0, ..RISK }, first, z);
    let s = ct::stats(&gold);
    writeln!(o, "   long the cheapest, short the dearest, 0.95× each, {first} → {z}: net {:+.1}% a year (funding {:+.1}%, costs −{:.1}%, price {:+.1}%), volatility {:.1}% a year, Sharpe {:+.2}, max drawdown {:.1}%, worst open {:+.2}%, {gs} stops", 100.0 * f(&s, "mean_year"), -100.0 * f(&s, "funding_year"), 100.0 * f(&s, "cost_year"), 100.0 * (f(&s, "mean_year") + f(&s, "funding_year") + f(&s, "cost_year")), 100.0 * f(&s, "vol_year"), f(&s, "sharpe"), 100.0 * f(&s, "mdd"), 100.0 * f(&s, "worst_open"))?;
    js.insert("gold".into(), s);
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
