//! Addendum AQ: two coins of one account, one bought and one sold, held until the gap between them closes.

use crate::crypto_trend::{date, Day, Rng};
use crate::premia::World;

/// Hours of formation (three weeks) and of trading (one week), pairs at most.
pub const FORM: usize = 504;
pub const WEEK: usize = 168;
pub const PLACES: usize = 20;
/// The gap that opens a pair, in deviations.
const ENTER: f64 = 2.0;
/// Engle & Granger's 5% limit for two series of this length (MacKinnon 2010).
const LIMIT: f64 = -3.35;
/// Daily deviation of a pair in the book before it is scaled: twenty of them, if they were independent, make 0.75%.
const UNIT: f64 = 0.0075 / 4.472_135_955;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rule {
    Cointegration,
    Distance,
}

/// gap = (ln a − slope · ln b − mean) ÷ dev; $1 of the pair is 1/(1+slope) of `a` against slope/(1+slope) of `b`.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub a: usize,
    pub b: usize,
    pub slope: f64,
    pub mean: f64,
    pub dev: f64,
    /// daily deviation, in formation, of the result of $1
    pub risk: f64,
    /// what ranks it, lowest first: the t of the test, or the sum of squared differences
    pub score: f64,
}

/// Hourly closes of every contract from the first hour of day `first` (NaN where unknown).
pub struct Hours {
    pub first: usize,
    pub p: Vec<Vec<f64>>,
}

impl Hours {
    pub fn new(world: &World, first: usize, last: usize) -> Hours {
        let day = |x: &crate::premia::Perp, t: usize| match x.hours.get(&t) {
            Some(h) if x.c[t - 1] > 0.0 => h.map(|v| x.c[t - 1] * v[2] as f64),
            _ => [f64::NAN; 24],
        };
        Hours { first, p: world.perps.iter().map(|x| (first..=last).flat_map(|t| day(x, t)).collect()).collect() }
    }

    /// The last hour of day `t`.
    pub fn end(&self, t: usize) -> usize {
        (t - self.first) * 24 + 23
    }
}

fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

fn deviation(x: &[f64]) -> f64 {
    let m = mean(x);
    (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() - 1) as f64).sqrt()
}

/// Engle & Granger: a = slope · b + mean + residual; the deviation of the residual and the t of the Dickey–Fuller test on it (one lag).
pub fn fit(a: &[f64], b: &[f64]) -> (f64, f64, f64, f64) {
    let (ma, mb) = (mean(a), mean(b));
    let slope = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum::<f64>() / b.iter().map(|y| (y - mb).powi(2)).sum::<f64>();
    let m = ma - slope * mb;
    let e: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - slope * y - m).collect();
    // Δe(t) = g · e(t−1) + f · Δe(t−1) + noise
    let (mut s11, mut s12, mut s22, mut y1, mut y2, mut yy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for w in e.windows(3) {
        let (level, before, now) = (w[1], w[1] - w[0], w[2] - w[1]);
        s11 += level * level;
        s12 += level * before;
        s22 += before * before;
        y1 += now * level;
        y2 += now * before;
        yy += now * now;
    }
    let det = s11 * s22 - s12 * s12;
    let (g, f) = ((y1 * s22 - y2 * s12) / det, (y2 * s11 - y1 * s12) / det);
    let noise = (yy - g * y1 - f * y2) / (e.len() - 2 - 2) as f64;
    (slope, m, deviation(&e), g / (noise * s22 / det).sqrt())
}

/// The pair as `rule` sees it on the logs of its prices; `None` when the rule refuses it (`any`: only its slope can be refused).
fn pair(rule: Rule, (i, a): (usize, &[f64]), (j, b): (usize, &[f64]), any: bool) -> Option<Pair> {
    let (a, b, i, j, slope, mean, dev, score) = match rule {
        Rule::Cointegration => {
            let (x, y) = (fit(a, b), fit(b, a));
            let (a, b, i, j, x) = if x.3 <= y.3 { (a, b, i, j, x) } else { (b, a, j, i, y) };
            if !(1.0 / 3.0..=3.0).contains(&x.0) || !(any || x.3 <= LIMIT) {
                return None;
            }
            (a, b, i, j, x.0, x.1, x.2, x.3)
        }
        Rule::Distance => {
            let d: Vec<f64> = a.iter().zip(b).map(|(x, y)| x - y).collect();
            let far = a.iter().zip(b).map(|(x, y)| ((x - a[0]).exp() - (y - b[0]).exp()).powi(2)).sum();
            (a, b, i, j, 1.0, d[d.len() - 1], deviation(&d), far)
        }
    };
    let x: Vec<f64> = a.iter().zip(b).map(|(x, y)| (x - slope * y) / (1.0 + slope)).collect();
    let risk = deviation(&x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()) * 24f64.sqrt();
    (dev > 0.0 && risk > 0.0).then_some(Pair { a: i, b: j, slope, mean, dev, risk, score })
}

/// The pairs formed on the `FORM` hours that end with hour `e`: the best ones first, a contract in one pair only. With `draw`,
/// contracts are paired at random.
pub fn form(h: &Hours, who: &[usize], e: usize, rule: Rule, draw: Option<&mut Rng>) -> Vec<Pair> {
    let mut ln: Vec<(usize, Vec<f64>)> = who
        .iter()
        .map(|&i| (i, &h.p[i][e + 1 - FORM..=e]))
        .filter(|x| x.1.iter().all(|v| *v > 0.0))
        .map(|x| (x.0, x.1.iter().map(|v| v.ln()).collect()))
        .collect();
    if let Some(rng) = draw {
        for k in (1..ln.len()).rev() {
            ln.swap(k, rng.below(k + 1));
        }
        return ln.chunks_exact(2).filter_map(|x| pair(rule, (x[0].0, &x[0].1), (x[1].0, &x[1].1), true)).take(PLACES).collect();
    }
    let mut all = vec![];
    for (k, x) in ln.iter().enumerate() {
        all.extend(ln[k + 1..].iter().filter_map(|y| pair(rule, (x.0, &x.1), (y.0, &y.1), false)));
    }
    all.sort_by(|x, y| x.score.total_cmp(&y.score).then((x.a, x.b).cmp(&(y.a, y.b))));
    let mut used = std::collections::HashSet::new();
    let mut out = vec![];
    for x in all {
        if out.len() < PLACES && !used.contains(&x.a) && !used.contains(&x.b) {
            used.extend([x.a, x.b]);
            out.push(x);
        }
    }
    out
}

#[derive(Clone, Copy)]
pub struct Cfg {
    /// cost of $1 traded
    pub cost: f64,
    /// hours between a decision and its execution
    pub late: usize,
    pub break_even: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    /// the gap has crossed zero
    Closed,
    BreakEven,
    /// end of the week
    Week,
    /// a contract can no longer be traded
    Gone,
}

/// Results of $1 of the pair, both sides together.
#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub a: usize,
    pub b: usize,
    /// the Sunday whose close ends the formation
    pub sunday: usize,
    /// hours after that close
    pub open: usize,
    pub close: usize,
    pub price: f64,
    /// funding received
    pub fund: f64,
    pub cost: f64,
    pub why: Why,
}

impl Trade {
    pub fn net(&self) -> f64 {
        self.price + self.fund - self.cost
    }
}

struct Position {
    open: usize,
    /// +1: `a` bought and `b` sold
    side: f64,
    /// prices paid, then the last known ones as multiples of them
    paid: [f64; 2],
    now: [f64; 2],
    price: f64,
    fund: f64,
    cost: f64,
    /// what the pair makes if the gap closes
    way: f64,
    armed: bool,
}

/// One pair during the week that follows day `t`. `hour(k, net, funding, cost, open)` receives every hour's result (k = 1..=168) of $1.
pub fn trade(h: &Hours, world: &World, q: &Pair, t: usize, cfg: &Cfg, hour: &mut dyn FnMut(usize, f64, f64, f64, bool)) -> Vec<Trade> {
    let e = h.end(t);
    let w = [1.0 / (1.0 + q.slope), q.slope / (1.0 + q.slope)];
    let px = |k: usize| [h.p[q.a][e + k], h.p[q.b][e + k]];
    let gap = |k: usize| (px(k)[0].ln() - q.slope * px(k)[1].ln() - q.mean) / q.dev;
    let mut out = vec![];
    let mut pos: Option<Position> = None;
    // (hour, side); side 0 closes
    let mut order: Option<(usize, f64)> = None;
    let (mut why, mut wait) = (Why::Closed, false);
    // an order due at hour k; its cost belongs to that hour (to the first one when it is given at the start)
    let mut execute = |k: usize, pos: &mut Option<Position>, side: f64, why: Why, hour: &mut dyn FnMut(usize, f64, f64, f64, bool)| {
        if side == 0.0 {
            if let Some(p) = pos.take() {
                let cost = cfg.cost * (w[0] * p.now[0] + w[1] * p.now[1]);
                hour(k.max(1), -cost, 0.0, cost, false);
                out.push(Trade { a: q.a, b: q.b, sunday: t, open: p.open, close: k, price: p.price, fund: p.fund, cost: p.cost + cost, why });
            }
        } else {
            hour(k.max(1), -cfg.cost, 0.0, cfg.cost, false);
            *pos = Some(Position { open: k, side, paid: px(k), now: [1.0; 2], price: 0.0, fund: 0.0, cost: cfg.cost, way: -side * gap(k) * q.dev / (1.0 + q.slope), armed: false });
        }
    };
    for k in 0..=WEEK {
        let known = px(k).iter().all(|x| *x > 0.0);
        if let (Some(p), true) = (&mut pos, known) {
            p.now = [px(k)[0] / p.paid[0], px(k)[1] / p.paid[1]];
            let v = p.side * (w[0] * (p.now[0] - 1.0) - w[1] * (p.now[1] - 1.0));
            // the one who holds pays the rate of the day, an hour at a time; unknown: what is bought pays 3 bp, what is sold receives nothing
            let pay = |i: usize, x: f64| x * Some(world.perps[i].fund[t + 1 + (k - 1) / 24]).filter(|f| f.is_finite()).unwrap_or(if x > 0.0 { 3e-4 } else { 0.0 }) / 24.0;
            let f = -pay(q.a, p.side * w[0] * p.now[0]) - pay(q.b, -p.side * w[1] * p.now[1]);
            hour(k, v - p.price + f, f, 0.0, true);
            p.price = v;
            p.fund += f;
        }
        let day = t + k / 24;
        if !known || k == WEEK || (k > 0 && k % 24 == 0 && !(world.perps[q.a].allowed[day] && world.perps[q.b].allowed[day])) {
            execute(k, &mut pos, 0.0, if known && k == WEEK { Why::Week } else { Why::Gone }, hour);
            break;
        }
        if let Some((_, side)) = order.filter(|o| o.0 == k) {
            execute(k, &mut pos, side, why, hour);
            order = None;
        }
        // what is decided at this close
        let g = gap(k);
        match &mut pos {
            Some(p) => {
                let now = p.price + p.fund - p.cost - cfg.cost * (w[0] * p.now[0] + w[1] * p.now[1]);
                p.armed |= now >= 0.5 * p.way;
                if g * p.side >= 0.0 {
                    (order, why) = (Some((k + cfg.late, 0.0)), Why::Closed);
                } else if cfg.break_even && p.armed && now <= 0.0 {
                    (order, why, wait) = (Some((k + cfg.late, 0.0)), Why::BreakEven, true);
                }
            }
            None if g.abs() < ENTER => wait = false,
            None if !wait && k + cfg.late < WEEK => order = Some((k + cfg.late, -g.signum())),
            None => {}
        }
        if let Some((_, side)) = order.filter(|o| o.0 == k) {
            execute(k, &mut pos, side, why, hour);
            order = None;
        }
    }
    out
}

/// All the weeks of a rule: its trades, and by hour the result, the funding received, the cost and the size open, before scaling.
pub struct Book {
    first: usize,
    pub trades: Vec<Trade>,
    hours: Vec<[f64; 5]>,
}

pub fn book(h: &Hours, world: &World, weeks: &[(usize, Vec<Pair>)], cfg: &Cfg) -> Book {
    let (mut trades, mut hours) = (vec![], vec![[0.0; 5]; h.p[0].len()]);
    for (t, pairs) in weeks {
        let e = h.end(*t);
        for q in pairs {
            let size = UNIT / q.risk;
            trades.extend(trade(h, world, q, *t, cfg, &mut |k, net, fund, cost, open| {
                let x = &mut hours[e + k];
                x[0] += size * net;
                x[1] += size * fund;
                x[2] += size * cost;
                if open {
                    x[3] += size;
                    x[4] += 1.0;
                }
            }));
        }
    }
    Book { first: h.first, trades, hours }
}

impl Book {
    /// The book at `sigma` a day (RiskMetrics on its own past days, λ = 0.94, thirty days to start) and `cap` × the balance at most,
    /// from the day that follows these thirty.
    pub fn days(&self, sigma: f64, cap: f64) -> Vec<Day> {
        let d: Vec<&[[f64; 5]]> = self.hours.chunks_exact(24).collect();
        let sum = |x: &[[f64; 5]], j: usize| x.iter().map(|v| v[j]).sum::<f64>();
        let Some(a) = d.iter().position(|x| sum(x, 3) > 0.0) else { return vec![] };
        if a + 30 >= d.len() {
            return vec![];
        }
        let mut var = d[a..a + 30].iter().map(|x| sum(x, 0).powi(2)).sum::<f64>() / 30.0;
        let mut out = vec![];
        for t in a + 30..d.len() {
            let most = d[t - 30..t].iter().flat_map(|x| x.iter().map(|v| v[3])).fold(0.0, f64::max);
            let k = (sigma / var.sqrt()).min(if most > 0.0 { cap / most } else { f64::INFINITY });
            let (mut e, mut high, mut worst, mut drop) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for v in d[t] {
                e += k * v[0];
                high = high.max(e);
                worst = worst.min(e);
                drop = drop.max(high - e);
            }
            out.push(Day { date: date(self.first + t), net: e, worst, drop, gross: k * sum(d[t], 3) / 24.0, coins: (sum(d[t], 4) / 12.0).round() as u32, fund: -k * sum(d[t], 1), cost: k * sum(d[t], 2) });
            var = 0.94 * var + 0.06 * sum(d[t], 0).powi(2);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::premia::Perp;

    fn noise(seed: u64, n: usize) -> Vec<f64> {
        let mut r = Rng(seed);
        (0..n).map(|_| r.below(1 << 30) as f64 / (1u64 << 30) as f64 - 0.5).collect()
    }

    #[test]
    fn two_series_that_belong_together() {
        let b: Vec<f64> = noise(3, FORM).iter().scan(2.0, |s, x| { *s += 0.02 * x; Some(*s) }).collect();
        let e: Vec<f64> = noise(4, FORM).iter().scan(0.0, |s, x| { *s = 0.8 * *s + 0.01 * x; Some(*s) }).collect();
        let a: Vec<f64> = b.iter().zip(&e).map(|(b, e)| 1.0 + 0.5 * b + e).collect();
        let (slope, m, dev, t) = fit(&a, &b);
        assert!((slope - 0.5).abs() < 0.05 && (m - 1.0).abs() < 0.1 && (dev - deviation(&e)).abs() < 0.001 && t < -6.0, "{slope} {m} {dev} {t}");
        // two walks that ignore each other pass the 5% limit about once in twenty
        let walks: Vec<Vec<f64>> = (0..400).map(|k| noise(100 + k, FORM).iter().scan(0.0, |s, x| { *s += x; Some(*s) }).collect()).collect();
        let n = walks.chunks(2).filter(|x| fit(&x[0], &x[1]).3 <= LIMIT).count();
        assert!((3..=20).contains(&n), "{n} of 200");
    }

    /// Two contracts, 22 days of formation at 1.0, then the prices of `a` given for the first hours of the week (the last one stays).
    fn two(path: &[f64], rate: f64) -> (World, Hours, Pair) {
        let n = 40;
        let mut a: Vec<f64> = vec![1.0; 24 * n];
        for (k, x) in a[24 * 25..].iter_mut().enumerate() {
            *x = path[k.min(path.len() - 1)];
        }
        let perp = |i: usize, p: &[f64]| {
            let c: Vec<f64> = (0..n).map(|t| p[24 * t + 23]).collect();
            let hours = (1..n).map(|t| (t, Box::new(std::array::from_fn(|h| [(p[24 * t + h] / c[t - 1]) as f32; 3])))).collect();
            Perp { sym: format!("C{i}USDT"), base: format!("C{i}"), age: (1..=n as u32).collect(), qv30: vec![1e9; n], spot: vec![true; n], cap: vec![1e9; n], allowed: vec![true; n], fund: vec![if i == 0 { rate } else { 0.0 }; n], c, hours, signal: None, venue: None, growth: vec![], flow: vec![], dollars: vec![], volume: vec![1e9; n], given: vec![] }
        };
        let w = World::new(vec![perp(0, &a), perp(1, &vec![1.0; 24 * n])], &[], vec![], vec![0.0; n]);
        let h = Hours::new(&w, 1, n - 1);
        (w, h, Pair { a: 0, b: 1, slope: 1.0, mean: 0.0, dev: 0.01, risk: 0.01, score: 0.0 })
    }

    #[test]
    fn a_gap_that_closes() {
        // +3% at the second hour, +4% at the third (where the order is carried out), back to +1%, then −0.1% and 0%
        let (w, h, q) = two(&[1.0, 1.03, 1.04, 1.01, 0.999, 1.0], 0.0024);
        let cfg = Cfg { cost: 0.001, late: 1, break_even: false };
        let mut net = vec![0.0; WEEK + 1];
        let t = trade(&h, &w, &q, 24, &cfg, &mut |k, x, _, _, _| net[k] += x);
        assert_eq!(t.len(), 1);
        let x = t[0];
        assert_eq!((x.open, x.close, x.why), (3, 6, Why::Closed));
        // sold at 1.04, bought back at 1.00: half of 1 − 1/1.04 for $1 of both sides
        assert!((x.price - 0.5 * (1.0 - 1.0 / 1.04)).abs() < 1e-6, "{}", x.price);
        // three hours at 0.01% an hour received on what was sold (worth 1.01, 0.999, 1.0 ÷ 1.04 of half a dollar)
        assert!((x.fund - 1e-4 * 0.5 * (1.01 + 0.999 + 1.0) / 1.04).abs() < 1e-9);
        assert!((x.cost - 0.001 * (1.0 + 0.5 / 1.04 + 0.5)).abs() < 1e-9);
        assert!((net.iter().sum::<f64>() - x.net()).abs() < 1e-12);
        // carried out at once: sold at 1.03, bought back at 0.999
        let y = trade(&h, &w, &q, 24, &Cfg { late: 0, ..cfg }, &mut |_, _, _, _, _| {})[0];
        assert!((y.open, y.close) == (2, 5) && (y.price - 0.5 * (1.0 - 0.999 / 1.03)).abs() < 1e-6);
    }

    #[test]
    fn break_even_and_the_end_of_the_week() {
        // sold at 1.04; at 1.01 more than half of the way is made; back at 1.05 the result is below zero; the gap stays above 2
        let (w, h, q) = two(&[1.03, 1.04, 1.01, 1.05, 1.06], 0.0);
        let cfg = Cfg { cost: 0.001, late: 1, break_even: true };
        let t = trade(&h, &w, &q, 24, &cfg, &mut |_, _, _, _, _| {});
        // opened at 2, armed at 3, seen at 4, closed at 5; not opened again since the gap has been below 2 only while it was held
        assert_eq!(t.iter().map(|x| (x.open, x.close, x.why)).collect::<Vec<_>>(), [(2, 5, Why::BreakEven)]);
        assert!((t[0].price - 0.5 * (1.0 - 1.06 / 1.04)).abs() < 1e-6);
        // without it, the pair is kept to the end of the week
        let t = trade(&h, &w, &q, 24, &Cfg { break_even: false, ..cfg }, &mut |_, _, _, _, _| {});
        assert_eq!(t.iter().map(|x| (x.open, x.close, x.why)).collect::<Vec<_>>(), [(2, WEEK, Why::Week)]);
        // a contract that may no longer be held at the close of the second day
        let (mut w, h, q) = two(&[1.03, 1.04], 0.0);
        w.perps[1].allowed[26] = false;
        let t = trade(&h, &w, &q, 24, &cfg, &mut |_, _, _, _, _| {});
        assert_eq!(t.iter().map(|x| (x.open, x.close, x.why)).collect::<Vec<_>>(), [(2, 48, Why::Gone)]);
    }

    #[test]
    fn a_contract_is_in_one_pair_only() {
        // four contracts: 0 and 1 the same, 2 close to 3, 0 not far from 2
        let base = noise(9, 24 * 23);
        let walk = |k: f64, s: u64| -> Vec<f64> { base.iter().zip(noise(s, 24 * 23)).scan(0.0, |l, (x, y)| { *l += 0.01 * x + k * y; Some(l.exp()) }).collect() };
        let h = Hours { first: 0, p: vec![walk(0.0001, 1), walk(0.0001, 2), walk(0.001, 3), walk(0.001, 4), vec![f64::NAN; 24 * 23]] };
        let v = form(&h, &[0, 1, 2, 3, 4], h.end(22), Rule::Distance, None);
        assert_eq!(v.iter().map(|x| (x.a, x.b)).collect::<Vec<_>>(), [(0, 1), (2, 3)]);
        assert!(v[0].score < v[1].score && v.iter().all(|x| x.slope == 1.0));
        let r = form(&h, &[0, 1, 2, 3, 4], h.end(22), Rule::Distance, Some(&mut Rng(1)));
        assert_eq!(r.len(), 2);
    }
}
