//! `q22 crypto-arb` — Addendum Y report.

use std::path::Path;

use anyhow::Result;
use q22_research::crypto_arb as ca;
use serde_json::{json, Value};

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(f64::NAN)
}

struct Spec {
    name: &'static str,
    a: (ca::Ex, &'static str),
    b: (ca::Ex, &'static str),
    /// traded with Bitfinex: also judged on the zero-fee era
    zero_fee: bool,
}

const PAIRS: [Spec; 5] = [
    Spec { name: "Y-USDT  Binance/OKX BTC", a: (ca::Ex::Binance, "binance_btcusdt"), b: (ca::Ex::Okx, "okx_btcusdt"), zero_fee: false },
    Spec { name: "Y-USDT-ETH Binance/OKX ETH", a: (ca::Ex::Binance, "binance_ethusdt"), b: (ca::Ex::Okx, "okx_ethusdt"), zero_fee: false },
    Spec { name: "Y-ZERO  Bitfinex/Binance BTC", a: (ca::Ex::Bitfinex, "bitfinex_btcusdt"), b: (ca::Ex::Binance, "binance_btcusdt"), zero_fee: true },
    Spec { name: "Y-USD1  Bitfinex/Bitstamp BTC", a: (ca::Ex::Bitfinex, "bitfinex_btcusd"), b: (ca::Ex::Bitstamp, "bitstamp_btcusd"), zero_fee: true },
    Spec { name: "Y-USD2  Coinbase/Bitstamp BTC", a: (ca::Ex::Coinbase, "coinbase_btcusd"), b: (ca::Ex::Bitstamp, "bitstamp_btcusd"), zero_fee: false },
];

const MANAGE: [(ca::Manage, &str); 3] = [(ca::Manage::None, "M0 no stop"), (ca::Manage::Stop, "M1 stop 1R"), (ca::Manage::BreakEven, "M2 stop 1R + break-even")];

fn passes(a: &Value, b: &Value) -> bool {
    [a, b].iter().all(|v| f(v, "n") >= 30.0 && f(v, "net_bp") > 0.0 && f(v, "t") >= 3.0)
}

fn cell(v: &Value) -> String {
    if v["n"].as_u64().unwrap_or(0) == 0 {
        return format!("{:>6} {:>7} {:>6} {:>4}", 0, "-", "-", "-");
    }
    format!("{:>6} {:>+7.1} {:>6.1} {:>3.0}%", v["n"], f(v, "net_bp"), f(v, "t"), 100.0 * f(v, "win"))
}

fn pair_report(dir: &Path, s: &Spec) -> Result<(String, Value)> {
    use std::fmt::Write;
    let (sa, sb) = (ca::load(&dir.join(format!("{}.csv", s.a.1)))?, ca::load(&dir.join(format!("{}.csv", s.b.1)))?);
    let j = ca::join(s.a.0, &sa, s.b.0, &sb);
    drop((sa, sb));
    let mut o = String::new();
    let end = ca::unix(2026, 12, 27);
    let (is, oos) = ((ca::unix(2019, 1, 1), ca::unix(2023, 1, 1)), (ca::unix(2023, 1, 1), end));
    let hist = (ca::unix(2017, 1, 1), ca::unix(2019, 1, 1));
    let mid = ca::unix(2026, 6, 20);
    let (z1, z2) = ((ca::ZERO_FEE, mid), (mid, end));
    writeln!(o, "\n━━ {} — {} joint minutes; costs today: one way {:.0} bp, round trip {:.0} bp", s.name, j.ts.len(), j.cost_one_way(end), j.cost_round_trip(end))?;
    let years = ca::by_year(&j);
    writeln!(o, "   year  minutes  median|gap|  99th pct   > one-way cost  > round-trip cost  break-even total fee")?;
    for y in &years {
        writeln!(o, "   {}  {:>7}  {:>8.1} bp {:>7.1} bp  {:>12.3}%  {:>15.4}%  {:>10.0} bp", y["year"], y["minutes"], f(y, "median_bp"), f(y, "p99_bp"), 100.0 * f(y, "above_one_way"), 100.0 * f(y, "above_round_trip"), f(y, "break_even_cost_bp"))?;
    }
    let mut rows = vec![];
    let mut line = |o: &mut String, name: String, tr: &[ca::Trade]| -> Result<bool> {
        let (i, u) = (ca::stats(tr, is.0, is.1), ca::stats(tr, oos.0, oos.1));
        let h = ca::stats(tr, hist.0, hist.1);
        let (a, b) = (ca::stats(tr, z1.0, z1.1), ca::stats(tr, z2.0, z2.1));
        let pass = passes(&i, &u);
        let zpass = s.zero_fee && passes(&a, &b);
        write!(o, "   {name:<38} | {} | {} |", cell(&i), cell(&u))?;
        if s.zero_fee {
            write!(o, " {} | {} |", cell(&a), cell(&b))?;
        }
        writeln!(o, " {}{}", if pass { "PASS" } else { "fail" }, if s.zero_fee { if zpass { " / zero-fee PASS" } else { " / zero-fee fail" } } else { "" })?;
        rows.push(json!({"variant": name, "is": i, "oos": u, "hist_2017_18": h, "zero_h1": a, "zero_h2": b, "pass": pass, "zero_pass": zpass}));
        Ok(pass || zpass)
    };
    write!(o, "   {:<38} | {:^26} | {:^26} |", "n, net bp per trade, t, win rate", "2019–2022", "2023–2026")?;
    writeln!(o, "{}", if s.zero_fee { format!(" {:^26} | {:^26} |", "0-fee H1 (→2026-06-19)", "0-fee H2") } else { String::new() })?;
    let mut follow = vec![];
    for m in [1.0, 1.5, 2.0] {
        if line(&mut o, format!("one-way, entry > {m}× costs"), &ca::one_way(&j, m, 1, 0))? {
            follow.push((m, None));
        }
    }
    for m in [1.0, 1.5, 2.0] {
        for (h, hn) in MANAGE {
            if line(&mut o, format!("round trip > {m}×, {hn}"), &ca::round_trip(&j, m, 1, h))? {
                follow.push((m, Some(h)));
            }
        }
    }
    // history (cannot pass)
    if j.ts[0] < hist.1 {
        let h = |tr: Vec<ca::Trade>| cell(&ca::stats(&tr, hist.0, hist.1));
        writeln!(o, "   2017–18 history: one-way > 1× {} · round trip > 1× {}", h(ca::one_way(&j, 1.0, 1, 0)), h(ca::round_trip(&j, 1.0, 1, ca::Manage::None)))?;
    }
    // D-Y3 (after reading 2020): OKX froze withdrawals 2020-10-16 → 11-26; those "gains" were trapped
    let mut unfrozen = vec![];
    if s.b.0 == ca::Ex::Okx {
        let keep = |tr: Vec<ca::Trade>| -> Vec<ca::Trade> { tr.into_iter().filter(|t| t.ts < ca::unix(2020, 10, 16) || t.ts >= ca::unix(2020, 11, 27)).collect() };
        for (n, tr) in [("one-way > 1×", ca::one_way(&j, 1.0, 1, 0)), ("one-way > 1.5×", ca::one_way(&j, 1.5, 1, 0)), ("round trip > 1.5×, no stop", ca::round_trip(&j, 1.5, 1, ca::Manage::None))] {
            let (all, ok) = (ca::stats(&tr, is.0, is.1), ca::stats(&keep(tr.clone()), is.0, is.1));
            writeln!(o, "   D-Y3 2019–2022 {n:<28} with the OKX withdrawal freeze {} | without it {}", cell(&all), cell(&ok))?;
            unfrozen.push(json!({"variant": n, "with": all, "without": ok}));
        }
    }
    // registered follow-up of anything that passes: one more minute of delay, one trade per hour
    let mut checks = vec![];
    for (m, h) in &follow {
        let run = |delay: usize, cool: i64| match h {
            None => ca::one_way(&j, *m, delay, cool),
            Some(h) => ca::round_trip(&j, *m, delay, *h),
        };
        for (wn, w) in if s.zero_fee { vec![("0-fee H1", z1), ("0-fee H2", z2)] } else { vec![("2019–2022", is), ("2023–2026", oos)] } {
            let (base, late) = (ca::stats(&run(1, 60), w.0, w.1), ca::stats(&run(2, 60), w.0, w.1));
            let months = (w.1 - w.0) as f64 / (30.44 * 86_400.0);
            let usd = |v: &Value| 10_000.0 * f(v, "net_bp") / 1e4 * f(v, "n") / months;
            writeln!(o, "   CHECK {} > {m}× · {wn}: at most 1 trade/hour {} = ${:.0}/month per $10k a side (thinner side trades ${:.0} in that minute) · +1 min delay {} = ${:.0}/month",
                if h.is_some() { "round trip" } else { "one-way" }, cell(&base), usd(&base), f(&base, "median_usd_minute"), cell(&late), usd(&late))?;
            checks.push(json!({"m": m, "mode": format!("{h:?}"), "window": wn, "base": base, "late": late, "usd_month": usd(&base), "usd_month_late": usd(&late)}));
        }
    }
    // D-Y1 (diagnostic added after the first pair was read): what it would have paid, per year
    let mut money = vec![];
    for m in [1.0, 1.5] {
        writeln!(o, "   D-Y1 money, one-way > {m}× costs, max 1 trade/hour, $10k a side capped by the minute's volume on the thinner exchange:")?;
        for y in 2017..=2026 {
            let (a, b) = (ca::unix(y, 1, 1), ca::unix(y + 1, 1, 1).min(end));
            let tr: Vec<ca::Trade> = ca::one_way(&j, m, 1, 60).into_iter().filter(|t| t.ts >= a && t.ts < b).collect();
            if tr.is_empty() {
                continue;
            }
            let usd = |t: &ca::Trade| t.usd.min(10_000.0) * t.net / 1e4;
            let mut days = std::collections::BTreeMap::new();
            for t in &tr {
                *days.entry(t.ts.div_euclid(86_400)).or_insert(0.0) += usd(t);
            }
            let total: f64 = days.values().sum();
            let mut d: Vec<f64> = days.values().copied().collect();
            d.sort_by(|x, y| y.partial_cmp(x).unwrap());
            let best3: f64 = d.iter().take(3).sum();
            let mut size: Vec<f64> = tr.iter().map(|t| t.usd.min(10_000.0)).collect();
            size.sort_by(|x, y| x.partial_cmp(y).unwrap());
            writeln!(o, "      {y}: {:>5} trades on {:>3} days, median size ${:>6.0}, total ${:>+8.0} for the year, of which the best 3 days ${:>+8.0}", tr.len(), d.len(), size[size.len() / 2], total, best3)?;
            money.push(json!({"m": m, "year": y, "trades": tr.len(), "days": d.len(), "median_size": size[size.len() / 2], "usd": total, "best3": best3}));
        }
    }
    // part 2: break-even stop in isolation (zero costs, same entries)
    let all = ca::manage_zero_cost(&j, 10.0);
    let mut be = vec![];
    for (wn, w) in [("2019–2022", is), ("2023–2026", oos)] {
        let r: Vec<[f64; 3]> = all.iter().filter(|x| x.0 >= w.0 && x.0 < w.1).map(|x| x.1).collect();
        if r.len() < 30 {
            writeln!(o, "   break-even alone (0 fees, gap > 10 bp) {wn}: only {} trades", r.len())?;
            continue;
        }
        let c = ca::compare(&r, 0.0);
        be_lines(&mut o, &format!("break-even alone, 0 fees, gap > 10 bp, {wn}, {} trades", r.len()), &["no stop", "stop 1R", "stop 1R + break-even at +0.5R"], &c, "bp")?;
        be.push(json!({"window": wn, "rows": c}));
    }
    Ok((o, json!({"pair": s.name, "joint_minutes": j.ts.len(), "years": years, "variants": rows, "checks": checks, "without_okx_freeze": unfrozen, "money": money, "break_even": be})))
}

fn be_lines(o: &mut String, title: &str, names: &[&str; 3], c: &[Value], unit: &str) -> Result<()> {
    use std::fmt::Write;
    writeln!(o, "   {title}:")?;
    for (n, v) in names.iter().zip(c) {
        writeln!(o, "      {n:<32} win {:>5.1}%  scratch {:>5.1}%  avg win {:>+7.2}  avg loss {:>+7.2}  net {:>+6.2} {unit}  vs first {:>+6.2} (t {:>5.1})", 100.0 * f(v, "win"), 100.0 * f(v, "scratch"), f(v, "avg_win"), f(v, "avg_loss"), f(v, "net"), f(v, "diff"), f(v, "t_diff"))?;
    }
    Ok(())
}

/// `q22 break-even` — Addendum Y part 2 on real NQ trades.
pub fn break_even_nq(p: &q22_research::pair::Pair, out: &Path) -> Result<()> {
    let d = |y, m, dd| chrono::NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let all = q22_research::smtx::break_even_test(p, q22_research::pair::NQ);
    let mut o = String::new();
    let mut js = vec![];
    for (wn, a, b) in [("2010–2018", d(2010, 6, 7), d(2018, 12, 31)), ("2019–2026", d(2019, 1, 2), d(2026, 7, 9))] {
        let r: Vec<[f64; 3]> = all.iter().filter(|x| x.0 >= a && x.0 <= b).map(|x| x.1).collect();
        for (cn, cost) in [("before costs", 0.0), ("after the 1.0-point cost", 1.0)] {
            let c = ca::compare(&r, cost);
            be_lines(&mut o, &format!("NQ, 15m SMT reversal, 2R target, {wn}, {} trades, {cn}", r.len()), &["no break-even", "break-even after +1R", "break-even after +0.5R"], &c, "pts")?;
            js.push(json!({"window": wn, "costs": cost, "rows": c}));
        }
    }
    // part 3: one trade a day through the LucidFlex 50K rules
    use q22_research::prop as pr;
    use std::fmt::Write;
    let days = q22_research::smtx::break_even_daily(p, 300.0);
    writeln!(o, "   LucidFlex 50K, one such trade a day, $300 risk, 2R target, $127 fee:")?;
    for (k, name) in ["no break-even", "break-even after +1R", "break-even after +0.5R"].iter().enumerate() {
        let book: Vec<pr::Session> = days.iter().map(|(dt, v)| pr::Session { date: Some(*dt), on: v[k].0, on_mae: v[k].1, rth: 0.0 }).collect();
        let usd: std::collections::BTreeMap<_, _> = days.iter().map(|(dt, v)| (*dt, v[k].0)).collect();
        for (wn, a, b) in [("2010–2018", d(2010, 6, 7), d(2019, 1, 1)), ("2019–2026", d(2019, 1, 2), d(2026, 7, 10))] {
            let e = pr::ev(&book, a, b, b, 5, 250, &pr::LUCID_FLEX_50K);
            let sh = pr::sharpe(&usd, a, b);
            writeln!(o, "      {name:<24} {wn}: pass {:>4.0}%  ≥1 payout {:>4.0}%  EV per evaluation {:>+5.0} $  | average day {:>+6.1} $, Sharpe {:>+5.2}  ({} attempts)", 100.0 * f(&e, "pass_rate"), 100.0 * f(&e, "any_payout"), f(&e, "ev_per_eval"), f(&sh, "mean_usd"), f(&sh, "sharpe"), e["attempts"])?;
            js.push(json!({"prop": name, "window": wn, "ev": e, "daily": sh}));
        }
    }
    print!("{o}");
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}

pub fn run(dir: &Path, out: &Path) -> Result<()> {
    let ready = |s: &&Spec| [s.a.1, s.b.1].iter().all(|x| dir.join(format!("{x}.csv")).exists());
    for s in PAIRS.iter().filter(|s| !ready(s)) {
        println!("(skipped, not downloaded yet: {})", s.name);
    }
    let res: Vec<Result<(String, Value)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = PAIRS.iter().filter(ready).map(|s| sc.spawn(move || pair_report(dir, s))).collect();
        hs.into_iter().map(|h| h.join().expect("pair thread")).collect()
    });
    let mut all = vec![];
    for r in res {
        let (txt, v) = r?;
        print!("{txt}");
        all.push(v);
    }
    let count = |k: &str| all.iter().flat_map(|p| p["variants"].as_array().unwrap()).filter(|v| v[k].as_bool() == Some(true)).count();
    println!("\nvariants passing 2019–22 and 2023–26: {} of 60 · passing both halves of the zero-fee era: {} of 24", count("pass"), count("zero_pass"));
    std::fs::write(out, serde_json::to_string(&all)?)?;
    println!("written {}", out.display());
    Ok(())
}

/// `q22 carry` — Addendum Z report.
pub fn carry(dir: &Path, out: &Path) -> Result<()> {
    use chrono::NaiveDate;
    use q22_research::carry as cy;
    use std::collections::BTreeMap;
    let kv = |name: &str| -> Result<BTreeMap<i64, f64>> {
        Ok(std::fs::read_to_string(dir.join(name))?.lines().skip(1).filter_map(|l| { let (a, b) = l.split_once(',')?; Some((a.parse().ok()?, b.parse().ok()?)) }).collect())
    };
    let (funding, perp) = (kv("deribit_btc_funding_1h.csv")?, kv("deribit_btc_perp_1h.csv")?);
    let bill: BTreeMap<NaiveDate, f64> = std::fs::read_to_string(dir.join("tbill_13w.csv"))?.lines().skip(1).filter_map(|l| { let (a, b) = l.split_once(',')?; Some((a.parse().ok()?, b.parse::<f64>().ok()? / 100.0)) }).collect();
    let spot = ca::load(&dir.join("bitfinex_btcusd.csv"))?;
    let x = cy::Inputs { funding: &funding, perp: &perp, spot: &spot, bill: &bill };
    let d = |y, m, dd| NaiveDate::from_ymd_opt(y, m, dd).unwrap();
    let mut js = vec![];
    println!("Long BTC spot (Bitfinex) + short BTC-PERPETUAL (Deribit); % a year on capital, in excess of the 13-week T-bill");
    println!("{:<34} {:<11} | on    | funding  T-bill  costs | EXCESS   t     worst day  drawdown  switches", "rule", "window");
    for (w, name) in [(cy::When::Always, "Z0 always on"), (cy::When::AboveBill, "Z1 while funding > T-bill"), (cy::When::BreakEven, "Z2 break-even entry")] {
        let days = cy::run(&x, w);
        let mut pass = true;
        let mut wins: Vec<(String, NaiveDate, NaiveDate, bool)> = vec![("2019–2022".into(), d(2019, 5, 1), d(2022, 12, 31), true), ("2023–2026".into(), d(2023, 1, 1), d(2026, 12, 26), true), ("zero-fee era".into(), d(2025, 12, 17), d(2026, 12, 26), false)];
        wins.extend((2019..=2026).map(|y| (format!("  {y}"), d(y, 1, 1), d(y, 12, 31), false)));
        for (wn, a, b, gate) in wins {
            let v: Vec<cy::Day> = days.iter().filter(|x| x.date >= a && x.date <= b).copied().collect();
            let s = cy::stats(&v);
            if gate {
                pass &= f(&s, "excess_year") > 0.0 && f(&s, "t") >= 3.0;
            }
            println!("{name:<34} {wn:<11} | {:>4.0}% | {:>6.1}% {:>6.1}% {:>5.1}% | {:>+6.2}% {:>5.1} {:>8.2}% {:>8.2}% {:>6}", 100.0 * f(&s, "share_on"), 100.0 * f(&s, "funding_year"), 100.0 * f(&s, "bill_year"), 100.0 * f(&s, "cost_year"), 100.0 * f(&s, "excess_year"), f(&s, "t"), 100.0 * f(&s, "worst_day"), 100.0 * f(&s, "max_dd"), s["switches"]);
            js.push(json!({"rule": name, "window": wn.trim(), "stats": s}));
        }
        println!("{name}: gate {}", if pass { "PASS" } else { "fail" });
    }
    std::fs::write(out, serde_json::to_string(&js)?)?;
    println!("written {}", out.display());
    Ok(())
}
