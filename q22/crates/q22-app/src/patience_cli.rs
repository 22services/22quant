//! `q22 patience`: Addendum AI. What the trades of the funding book really cost on Bybit, at once or by waiting,
//! then the book of Addendum AF charged with the measured cost.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::NaiveDate;
use futures::StreamExt;
use q22_research::contract_book::Plan;
use q22_research::crypto_trend::{self as ct, Rng};
use q22_research::patience::{self as pt, by_day, Fill, Print};
use q22_research::premia::{self as pm, CapRule, Perp, Score, World};
use serde_json::{json, Value};

use crate::bybit_fetch::{names, CALENDAR};
use crate::carry_book_cli::{load_perps, Data, What, RISK};
use crate::perp_fetch::Archive;
use crate::premia_cli::{cut, d, f};

/// the last millisecond needed: a market order after the hour of waiting, and its five minutes
const NEED: u32 = pt::END + pt::LOOK + 5_000;
const PERIODS: [(&str, (i32, u32, u32), (i32, u32, u32), usize); 2] = [("2021-07–2022", (2021, 7, 1), (2022, 12, 31), 2000), ("2023–2026", (2023, 1, 1), (2026, 11, 29), 4000)];

/// One order of the book: decided at the close of `day`, given at 00:01 the next day.
struct Order {
    period: usize,
    day: usize,
    coin: usize,
    size: f64,
    buy: bool,
    /// the contract's name on Bybit the next day, and the close in its unit
    at: Option<(String, f64)>,
    fills: Option<(Fill, Fill)>,
}

/// One of Bybit's daily files: `timestamp,symbol,side,size,price,…`, forwards, or backwards until the end of 2021.
struct Daily<'a> {
    lines: std::str::Lines<'a>,
    start: f64,
    backwards: bool,
    /// time of its last line
    end: u32,
}

impl<'a> Daily<'a> {
    fn new(text: &'a str, day: NaiveDate) -> Result<Daily<'a>> {
        let mut lines = text.lines();
        let head = lines.next().unwrap_or_default();
        if !head.starts_with("timestamp,symbol,side,size,price") {
            return Err(anyhow!("unknown columns: {head}"));
        }
        let mut x = Daily { lines, start: day.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() as f64, backwards: false, end: 0 };
        if let (Some(a), Some(b)) = (x.lines.clone().next(), x.lines.clone().next_back()) {
            x.end = x.print(b)?.ms;
            x.backwards = x.print(a)?.ms > x.end;
        }
        Ok(x)
    }
    fn print(&self, l: &str) -> Result<Print> {
        let mut r = l.splitn(6, ',');
        let (t, side, price) = (r.next(), r.nth(1), r.nth(1));
        let ms = (t.context("no time")?.parse::<f64>()? - self.start) * 1000.0;
        Ok(Print { ms: ms.round().max(0.0) as u32, price: price.context("no price")?.parse()?, buy: side == Some("Buy") })
    }
    /// The trades up to `NEED`, in time order.
    fn prints(&self) -> Result<Vec<Print>> {
        let go = |l: &mut dyn Iterator<Item = &'a str>| -> Result<Vec<Print>> {
            let mut v: Vec<Print> = vec![];
            for l in l {
                let x = self.print(l)?;
                if x.ms > NEED {
                    break;
                }
                if v.last().is_some_and(|y| y.ms > x.ms) {
                    return Err(anyhow!("trades out of order"));
                }
                v.push(x);
            }
            Ok(v)
        };
        if self.backwards { go(&mut self.lines.clone().rev()) } else { go(&mut self.lines.clone()) }
    }
}

/// The trades of the first 66 minutes of a day, from disk or from Bybit, reading no more of the file than needed.
async fn first_hour(a: &Archive, big: &tokio::sync::Semaphore, dir: &Path, name: &str, day: NaiveDate) -> Result<Vec<Print>> {
    let file = dir.join(format!("{name}_{day}.bin"));
    if let Ok(b) = std::fs::read(&file) {
        return Ok(b.chunks_exact(13).map(|c| Print { ms: u32::from_le_bytes(c[..4].try_into().unwrap()), price: f64::from_le_bytes(c[4..12].try_into().unwrap()), buy: c[12] == 1 }).collect());
    }
    let u = format!("{CALENDAR}{name}/{name}{day}.csv.gz");
    let mut z = flate2::write::MultiGzDecoder::new(Vec::new());
    let (mut from, mut chunk) = (0, 256 << 10);
    let v = loop {
        let b = a.range(&u, from, from + chunk - 1).await?;
        z.write_all(&b).with_context(|| u.clone())?;
        z.flush()?;
        let end = b.len() < chunk;
        let t = z.get_ref();
        let whole = t.iter().rposition(|c| *c == b'\n').map_or(0, |k| k + 1);
        let x = Daily::new(std::str::from_utf8(&t[..if end { t.len() } else { whole }])?, day).with_context(|| u.clone())?;
        if end || (!x.backwards && x.end > NEED) {
            break x.prints().with_context(|| u.clone())?;
        }
        if x.backwards {
            // the first hour is at the end of the file: all of it, two large files at a time
            let _two = big.acquire().await?;
            let mut z = flate2::write::MultiGzDecoder::new(Vec::new());
            z.write_all(&a.get(&u).await?).with_context(|| u.clone())?;
            let t = z.finish().with_context(|| u.clone())?;
            break Daily::new(std::str::from_utf8(&t)?, day)?.prints().with_context(|| u.clone())?;
        }
        from += chunk;
        chunk = (2 * chunk).min(8 << 20);
    };
    let mut b = Vec::with_capacity(13 * v.len());
    for x in &v {
        b.extend(x.ms.to_le_bytes());
        b.extend(x.price.to_le_bytes());
        b.push(x.buy as u8);
    }
    let part = file.with_extension("part");
    std::fs::write(&part, b)?;
    std::fs::rename(part, file)?;
    Ok(v)
}

/// Orders drawn with a chance proportional to their size.
fn draw(all: &[(usize, usize, f64, f64)], from: usize, to: usize, n: usize, period: usize, rng: &mut Rng) -> Vec<Order> {
    let v: Vec<_> = all.iter().filter(|x| (from..=to).contains(&x.0)).collect();
    let mut sum = 0.0;
    let c: Vec<f64> = v.iter().map(|x| { sum += (x.3 - x.2).abs(); sum }).collect();
    (0..n)
        .map(|_| {
            let u = (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * sum;
            let &&(day, coin, a, b) = &v[c.partition_point(|x| *x <= u).min(v.len() - 1)];
            Order { period, day, coin, size: (b - a).abs(), buy: b > a, at: None, fills: None }
        })
        .collect()
}

pub async fn run(dir: PathBuf, caps: String, out: PathBuf) -> Result<()> {
    let t0 = std::time::Instant::now();
    let z = d(2026, 11, 30);
    let mut perps = load_perps(&dir, &caps)?;
    let twins = pm::load_twins(&dir.join("bybit_daily.csv"), &perps)?;
    let coins = ct::load(&dir.join("binance_daily.csv"), d(2026, 12, 26))?;
    let n = perps[0].c.len();
    let world = |p: Vec<Perp>| World::new(p, &["BTC", "ETH"].map(|b| coins.iter().find(|c| c.base == b).unwrap()), vec![], vec![0.0; n]).by_risk();
    let masks = pm::on_bybit(&mut perps, &twins, &dir.join("bybit_1h.csv"))?;
    let set = |perps: &mut Vec<Perp>, hole: usize, rule: CapRule| {
        perps.iter_mut().zip(&masks[hole]).for_each(|(p, m)| p.venue = Some(m.clone()));
        pm::allow(perps, rule);
    };
    let mut o = String::new();
    let mut js = serde_json::Map::new();

    // 1. the orders of AF's book, and the sample
    set(&mut perps, 0, CapRule::Known);
    let w = world(perps);
    let s = pm::cross_section(&w, &pm::daily_members(&pm::allowed_universe(&w.perps).0, n), Score::Carry, None);
    let mut all = vec![];
    pm::simulate_with(&w, &[&s], 1.0, &RISK, d(2021, 7, 1), z, &mut |t, i, a, b| all.push((t, i, a, b)));
    let mut rng = Rng(0x0A1F_0001);
    let day = |x: (i32, u32, u32)| ct::idx(d(x.0, x.1, x.2));
    let mut orders: Vec<Order> = PERIODS.iter().enumerate().flat_map(|(k, p)| draw(&all, day(p.1), day(p.2), p.3, k, &mut rng)).collect();
    writeln!(o, "Addendum AI — what the trades of the funding book cost on Bybit, from the public record of every trade\n\nTHE SAMPLE: {} orders drawn in proportion to their size out of {}", orders.len(), all.len())?;

    // 2. their contracts on Bybit
    let at: HashMap<&str, usize> = w.perps.iter().enumerate().map(|(i, x)| (x.sym.as_str(), i)).collect();
    let mut called: HashMap<(usize, usize), String> = HashMap::new();
    for l in std::fs::read_to_string(dir.join("bybit_daily.csv"))?.lines().skip(1) {
        let r: Vec<&str> = l.splitn(4, ',').collect();
        if let Some(&i) = at.get(r[0]) {
            called.insert((i, ct::idx(r[1].parse()?)), r[2].to_string());
        }
    }
    let mut files: BTreeMap<(String, usize), Vec<usize>> = BTreeMap::new();
    for (k, x) in orders.iter_mut().enumerate() {
        let close = twins[x.coin].c[x.day];
        let unit = |b: &str| names(&w.perps[x.coin].sym).into_iter().find(|y| y.0 == b).map(|y| y.1);
        if let Some((b, m)) = called.get(&(x.coin, x.day + 1)).and_then(|b| Some((b.clone(), unit(b)?))).filter(|_| close.is_finite()) {
            files.entry((b.clone(), x.day + 1)).or_default().push(k);
            x.at = Some((b, close * m));
        }
    }

    // 3. their first hour
    let ticks = dir.join("ticks");
    std::fs::create_dir_all(&ticks)?;
    let a = Archive(reqwest::Client::builder().user_agent("q22-research/1.0").timeout(Duration::from_secs(120)).build()?);
    let (nf, big) = (files.len(), tokio::sync::Semaphore::new(2));
    let mut st = futures::stream::iter(files)
        .map(|((b, t), who)| {
            let (a, big, ticks) = (a.clone(), &big, &ticks);
            async move { (first_hour(&a, big, ticks, &b, ct::date(t)).await, b, t, who) }
        })
        .buffer_unordered(16);
    let (mut done, mut refused, mut seen, mut far) = (0, vec![], 0usize, 0);
    while let Some((r, b, t, who)) = st.next().await {
        done += 1;
        if done % 500 == 0 {
            println!("  {done} of {nf} files ({:.0} s)", t0.elapsed().as_secs_f64());
        }
        let p = match r {
            Ok(p) => p,
            Err(e) => {
                refused.push(format!("{b} {}: {e}", ct::date(t)));
                continue;
            }
        };
        seen += p.len();
        for k in who {
            let x = &mut orders[k];
            let close = x.at.as_ref().unwrap().1;
            far += p.first().is_some_and(|y| (y.price / close - 1.0).abs() > 0.05) as usize;
            x.fills = Some((pt::market(&p, x.buy, close, pt::START), pt::patient(&p, x.buy, close)));
        }
    }
    drop(st);
    println!("  {nf} files read, {seen} trades ({:.0} s)", t0.elapsed().as_secs_f64());
    writeln!(o, "   {nf} contract-days read, {seen} trades of other people in their first 66 minutes; files refused: {}{}; first trade more than 5% from the close: {far}", refused.len(), refused.first().map_or(String::new(), |x| format!(" (first: {x})")))?;

    // 4. the cost
    let q = |v: &mut Vec<f64>, p: f64| { v.sort_by(|a, b| a.total_cmp(b)); v[((v.len() - 1) as f64 * p) as usize] };
    let mut charged = [0.0; 2];
    let mut cj = vec![];
    let mut paired = 0.0;
    for (k, p) in PERIODS.iter().enumerate() {
        let of: Vec<&Order> = orders.iter().filter(|x| x.period == k).collect();
        let known: Vec<(&Order, f64, Fill, Fill)> = of.iter().filter_map(|x| x.fills.map(|(a, b)| (*x, x.at.as_ref().unwrap().1, a, b))).collect();
        writeln!(o, "\n{} — {} orders drawn, {} measured; size on a $100K account: median ${:.0}, 95% below ${:.0}", p.0, of.len(), known.len(), 1e5 * q(&mut of.iter().map(|x| x.size).collect(), 0.5), 1e5 * q(&mut of.iter().map(|x| x.size).collect(), 0.95))?;
        let mean = |g: &dyn Fn(&(&Order, f64, Fill, Fill)) -> Option<f64>| by_day(&known.iter().filter_map(|x| Some((x.0.day, g(x)?))).collect::<Vec<_>>());
        let (now, wait) = (|x: &(&Order, f64, Fill, Fill)| x.2.cost(x.0.buy, x.1), |x: &(&Order, f64, Fill, Fill)| x.3.cost(x.0.buy, x.1));
        let (mk, pa, df) = (mean(&|x| Some(now(x))), mean(&|x| Some(wait(x))), mean(&|x| Some(now(x) - wait(x))));
        charged[k] = pa.0 + 1.96 * pa.1;
        paired = df.0 / df.1;
        let fee = mean(&|x| Some(x.3.fee)).0;
        writeln!(o, "   MARKET   {:.4}% of the amount (± {:.4}): fee {:.4}%, price {:+.4}%", 100.0 * mk.0, 196.0 * mk.1, 100.0 * pt::FEE_TAKE, 100.0 * (mk.0 - pt::FEE_TAKE))?;
        writeln!(o, "   PATIENT  {:.4}% of the amount (± {:.4}): fee {:.4}%, price {:+.4}%   → charged {:.4}%", 100.0 * pa.0, 196.0 * pa.1, 100.0 * fee, 100.0 * (pa.0 - fee), 100.0 * charged[k])?;
        writeln!(o, "   saved by waiting {:.4}%, t {paired:+.1}", 100.0 * df.0)?;
        let filled: Vec<&(&Order, f64, Fill, Fill)> = known.iter().filter(|x| x.3.waited).collect();
        writeln!(o, "   filled while waiting {:.1}%, median {:.1} minutes, 95% within {:.0}; the others cost {:.3}%", 100.0 * filled.len() as f64 / known.len() as f64, q(&mut filled.iter().map(|x| (x.3.ms - pt::START) as f64 / 6e4).collect(), 0.5), q(&mut filled.iter().map(|x| (x.3.ms - pt::START) as f64 / 6e4).collect(), 0.95), 100.0 * mean(&|x| (!x.3.waited).then(|| wait(x))).0)?;
        let mut parts = vec![];
        let mut row = |o: &mut String, name: String, g: &dyn Fn(&(&Order, f64, Fill, Fill)) -> bool| -> Result<()> {
            let m = known.iter().filter(|x| g(x)).count();
            if m >= 50 {
                let (a, b) = (mean(&|x| g(x).then(|| now(x))), mean(&|x| g(x).then(|| wait(x))));
                writeln!(o, "      {name:<34} n {m:>4}  MARKET {:.3}% (± {:.3})  PATIENT {:.3}% (± {:.3})", 100.0 * a.0, 196.0 * a.1, 100.0 * b.0, 196.0 * b.1)?;
                parts.push(json!({"part": name, "n": m, "market": a, "patient": b}));
            }
            Ok(())
        };
        row(&mut o, "buying".into(), &|x| x.0.buy)?;
        row(&mut o, "selling".into(), &|x| !x.0.buy)?;
        for y in 2021..=2026 {
            row(&mut o, format!("{y}"), &|x| ct::date(x.0.day).format("%Y").to_string() == y.to_string())?;
        }
        let vol = |x: &Order| twins[x.coin].volume[x.day];
        for (name, a, b) in [("volume below $20M a day", 0.0, 2e7), ("volume $20M to $100M", 2e7, 1e8), ("volume above $100M", 1e8, f64::INFINITY)] {
            row(&mut o, name.into(), &|x| (a..b).contains(&vol(x.0)))?;
        }
        cj.push(json!({"period": p.0, "drawn": of.len(), "measured": known.len(), "market": mk, "patient": pa, "saved": df, "charged": charged[k], "fee": fee, "waited": filled.len(), "parts": parts}));
    }
    js.insert("costs".into(), json!(cj));
    let r = |x: f64| (x * 1e9).round() / 1e9;
    js.insert("orders".into(), json!(orders.iter().filter_map(|x| {
        let ((b, c), (m, p)) = (x.at.as_ref()?, x.fills?);
        Some(json!([b, ct::date(x.day), x.buy, r(x.size), c, r(m.cost(x.buy, *c)), r(p.cost(x.buy, *c)), p.waited, p.ms]))
    }).collect::<Vec<_>>()));

    // 5. the book of Addendum AF at that cost, on the four versions of Bybit
    let mut perps = w.perps;
    let ok = |b: bool| if b { "PASS" } else { "FAIL" };
    let mut gates = [charged.iter().all(|c| *c < RISK.cost) && paired >= 3.0, true, true];
    let mut table = String::new();
    let mut rows: Vec<Value> = vec![];
    for (k, (rule, hole)) in [(CapRule::Known, 0), (CapRule::Known, 1), (CapRule::KnownOrUnknown, 0), (CapRule::KnownOrUnknown, 1)].into_iter().enumerate() {
        set(&mut perps, hole, rule);
        let w = world(perps);
        let label = format!("unknown market cap {}, hole in the upload {}", if rule == CapRule::Known { "forbidden" } else { "allowed" }, ["filled with Binance", "forbidden (to 2026-07-14)"][hole]);
        let mut dt = Data::new(if hole == 0 { z } else { d(2026, 7, 14) });
        dt.plan = Plan { cost: charged[1], ..RISK };
        let (v, g, t_all, _) = dt.evaluate(&mut o, &w, &What::carry(), &label, 1000, 0x0AE1_0000 + 0x4_0000 * k as u64)?;
        let sim = |cost: f64| pm::simulate(&w, &[&t_all.sleeves[0]], 1.0, &Plan { cost, ..RISK }, t_all.from, dt.z).0;
        let st = |cost: f64, x: usize| ct::stats(&cut(&sim(cost), &dt.wins[x]));
        let (before, after, early0, early) = (st(RISK.cost, 1), st(charged[1], 1), st(RISK.cost, 0), st(charged[0], 0));
        let bar = f(&after, "t") >= 3.0 && f(&early, "mean_year") > 0.0;
        gates[1] &= bar;
        gates[2] &= g.iter().all(|x| *x);
        writeln!(table, "   {label:<75} 2023–2026: costs {:.1} → {:.1}% a year, net {:+.1} → {:+.1}%, Sharpe {:+.2} → {:+.2}, t {:+.2} → {:+.2} | 2021-07–2022: net {:+.1} → {:+.1}% (t {:+.2}) | EV bias-corrected {:+.0} against {:+.0} $ | bar {} | account {}", 100.0 * f(&before, "cost_year"), 100.0 * f(&after, "cost_year"), 100.0 * f(&before, "mean_year"), 100.0 * f(&after, "mean_year"), f(&before, "sharpe"), f(&after, "sharpe"), f(&before, "t"), f(&after, "t"), 100.0 * f(&early0, "mean_year"), 100.0 * f(&early, "mean_year"), f(&early, "t"), f(&v, "bias_corrected"), f(&v, "no_edge"), ok(bar), g.map(ok).join(" "))?;
        rows.push(json!({"run": label, "af": before, "ai": after, "early_af": early0, "early_ai": early, "bar": bar, "gates": g}));
        js.insert(format!("run{}", k + 1), v);
        perps = w.perps;
    }
    writeln!(o, "\nSUMMARY — charged {:.4}% of the amount in 2021-07–2022 and {:.4}% in 2023–2026, instead of {:.2}%\n{table}", 100.0 * charged[0], 100.0 * charged[1], 100.0 * RISK.cost)?;
    writeln!(o, "GATES OF ADDENDUM AI: 1 patience pays {} | 2 the owner's bar in the four runs {} | 3 the account in the four runs {}", ok(gates[0]), ok(gates[1]), ok(gates[2]))?;
    js.insert("table".into(), json!(rows));
    js.insert("gates".into(), json!(gates));
    print!("{o}");
    std::fs::write(out.with_extension("txt"), &o)?;
    std::fs::write(&out, serde_json::to_string(&js)?)?;
    println!("written {} ({:.0} s)", out.display(), t0.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_orders_of_the_file_give_the_same_trades() {
        let head = "timestamp,symbol,side,size,price,tickDirection\n";
        let l = ["1625961600.1234,AUSDT,Buy,1,2.5,PlusTick\n", "1625961600.1234,AUSDT,Sell,1,2.4,MinusTick\n", "1625961661,AUSDT,Sell,3,2.3,MinusTick\n", "1625968800,AUSDT,Buy,3,2.3,MinusTick\n"];
        let day = d(2021, 7, 11);
        let (a, b) = (format!("{head}{}{}{}{}", l[0], l[1], l[2], l[3]), format!("{head}{}{}{}{}", l[3], l[2], l[1], l[0]));
        let (up, down) = (Daily::new(&a, day).unwrap(), Daily::new(&b, day).unwrap());
        assert_eq!((up.backwards, down.backwards, up.end), (false, true, 7_200_000));
        let v = up.prints().unwrap();
        // the trade of two hours later is not needed
        assert_eq!((v.len(), &v), (3, &down.prints().unwrap()));
        assert_eq!(v[0], Print { ms: 123, price: 2.5, buy: true });
        assert_eq!((v[1].buy, v[2].ms), (false, 61_000));
        assert!(Daily::new("time,price\n1,2\n", day).is_err() && Daily::new(head, day).unwrap().prints().unwrap().is_empty());
        let mixed = format!("{head}{}{}{}", l[2], l[0], l[3]);
        assert!(Daily::new(&mixed, day).unwrap().prints().is_err());
    }

    #[test]
    fn large_orders_are_drawn_more_often() {
        let v = [(5, 0, 0.0, 0.03), (6, 1, 0.02, 0.01), (99, 2, 0.0, 9.0)];
        let x = draw(&v, 0, 10, 40_000, 0, &mut Rng(7));
        let share = x.iter().filter(|x| x.coin == 0).count() as f64 / 40_000.0;
        assert!((share - 0.75).abs() < 0.01 && x.iter().all(|x| x.coin < 2 && x.buy == (x.coin == 0)));
    }
}
