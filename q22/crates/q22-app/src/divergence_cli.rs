//! Addendum BF: divergences of the Nasdaq with the S&P 500, the Dow and the dollar, and of currency pairs with each other. How often a day offers
//! one, and what it is worth in FTMO's accounts.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use chrono::NaiveDate;
use q22_research::clock::{at, weekdays, City, Series};
use q22_research::crypto_trend::Rng;
use q22_research::divergence::{apart, breaks, by_days, candles, day_of, engulfing, outcome, ranges, stop, Break, Candle, Clocks, Link, Sizes, TARGETS};
use q22_research::nights::sizes;
use q22_research::trend_day::{result, trades, Market as Session, MARKETS, PAST};
use serde_json::{json, Value};

use crate::clock_cli::{prices, say, yes, Spreads, COMMISSION, DOLLAR_FIRST};
use crate::clock_fetch::PAIRS;
use crate::ftmo_costs::CONVERSION;
use crate::nights_cli::{Costs, Prices};

const fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}
const FROM: NaiveDate = date(2010, 6, 7);
/// First day of the currencies.
const FOREX: NaiveDate = date(2012, 1, 2);
const TO: NaiveDate = date(2026, 11, 30);
/// The second half of the years begins.
const SECOND: NaiveDate = date(2019, 1, 1);
/// From this day the dollar index is Exness's own; before it is built from its pairs.
const OWN: NaiveDate = date(2026, 5, 1);
fn midnight(d: NaiveDate) -> i64 {
    d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp()
}

/// Candles in minutes; the first is only described.
const LENGTHS: [i64; 3] = [5, 15, 60];
/// Hours of Paris in which a candle may close for a setup, minutes after midnight.
const HOURS: [i64; 2] = [8 * 60, 21 * 60];
/// Everything is closed at this minute of New York.
const OUT: i64 = 16 * 60 + 45;
/// The usual "killzones", minutes of New York: currencies, indices (https://www.ebc.com/forex/what-are-ict-killzone-times-simple-trading-hours-guide ).
const KILLZONES: [&[[i64; 2]]; 2] = [&[[120, 300], [420, 600]], &[[510, 660]]];
/// Correlation from which two currency pairs are linked, and loosely linked.
const LINKED: [f64; 2] = [0.6, 0.3];
/// Other days drawn for each trade.
const COINS: usize = 5;

const US100: usize = 0;
const US500: usize = 1;
const US30: usize = 2;
const DOLLAR: usize = 3;
/// First currency pair; they come in the order of `PAIRS`.
const FX: usize = 4;
/// Currency pairs from the cheapest to the dearest at FTMO, one trade a day (Addendum AZ, `results/ftmo_costs_AZ.txt`).
const CHEAPEST: [&str; 7] = ["EURUSD", "GBPUSD", "USDJPY", "AUDUSD", "NZDUSD", "USDCHF", "USDCAD"];

const KINDS: [&str; 5] = ["any divergence", "at the day's low or high", "and in the killzone", "with an engulfing candle", "all of it (strict)"];
const STRICT: usize = 4;

/// What one side of a trade costs at each half-hour of Paris: a share of the amount, and a price.
struct Cost {
    share: Vec<f64>,
    price: Vec<f64>,
    /// share of each result that the conversion into dollars takes
    kept: f64,
}
impl Cost {
    fn side(&self, minutes: i64, p: f64) -> f64 {
        let h = (minutes / 30) as usize;
        self.share[h] * p + self.price[h]
    }
}

struct Market {
    name: &'static str,
    /// five-minute prices without the jumps from one contract to the next
    s: Series,
    /// from each of these moments on the prices are those of another contract; what has been added to older ones
    changes: Vec<(i64, f64)>,
    cost: Cost,
}
impl Market {
    fn new(name: &'static str, mut s: Series, changes: Vec<(i64, f64)>, cost: Cost) -> Market {
        let mut add: f64 = changes.iter().map(|c| c.1).sum();
        let mut c = changes.iter().peekable();
        for (t, v) in s.t.iter().zip(&mut s.v) {
            while c.peek().is_some_and(|c| c.0 <= *t) {
                add -= c.next().unwrap().1;
            }
            v.iter_mut().for_each(|x| *x += add);
        }
        Market { name, s, changes, cost }
    }
    /// The price as it was quoted.
    fn quoted(&self, ts: i64, p: f64) -> f64 {
        p - self.changes.iter().filter(|c| c.0 > ts).map(|c| c.1).sum::<f64>()
    }
    /// What one side of a trade at this moment and price costs, in price.
    fn side(&self, clocks: &Clocks, ts: i64, p: f64) -> f64 {
        self.cost.side(clocks.minutes(ts)[0], self.quoted(ts, p))
    }
}

pub struct World {
    m: Vec<Market>,
    clocks: Clocks,
    /// Exness's own dollar index since June 2021
    own: Series,
    /// the two American indices as they were quoted, their changes of contract, and what US100 costs
    usa: Vec<(Series, Vec<(i64, f64)>)>,
    costs: Costs,
}

impl World {
    pub fn load(data: &Path, minutes: &Path, table: &Path) -> Result<World> {
        let (p, dow, fx, built, own) = std::thread::scope(|t| {
            let a = t.spawn(|| Prices::load(data, minutes));
            let b = ["US30_cfd", "DXY", "DXY_cfd"].map(|f| t.spawn(move || Series::load(&data.join(format!("{f}.csv")))));
            let c = t.spawn(|| prices(data, PAIRS.len(), true));
            let p = a.join().unwrap()?;
            let [x, y, z] = b.map(|h| h.join().unwrap());
            anyhow::Ok((p, x?, c.join().unwrap()?, y?, z?))
        })?;
        let costs = Costs::new(table, &["US100.cash", "US500.cash", "US30.cash"], &[p.s[1].clone(), p.s[0].clone(), dow.clone()])?;
        let hours: Vec<_> = (0..48).map(|h| at(City::Frankfurt, h / 2, h % 2 * 30)).collect();
        let usa: Vec<_> = p.s.into_iter().take(2).zip(p.changes).collect();
        let sp = Spreads(&fx);
        let c = COMMISSION / 1e5;
        let pair = |i: usize| {
            let (share, more, kept) = if DOLLAR_FIRST[i] { (c, 0.0, CONVERSION) } else { (0.0, c, 0.0) };
            Cost { share: vec![share; 48], price: hours.iter().map(|h| more + sp.price(i, *h, 1.0)).collect(), kept }
        };
        let index = |i: usize| Cost { share: hours.iter().map(|h| costs.side(i, *h, 1.0)).collect(), price: vec![0.0; 48], kept: 0.0 };
        // the dollar index has no spread on FTMO's page: that of EUR/USD, the cheapest of its parts
        let euro = fx[0].v.last().context("no price")?[4];
        let dollar = Cost { share: pair(0).price.iter().map(|x| x / euro).collect(), price: vec![0.0; 48], kept: 0.0 };
        let cut = midnight(OWN);
        let last = midnight(OWN.pred_opt().unwrap()) + 18 * 3600;
        let gap = own.at(last).context("no price")?.0 - built.at(last).context("no price")?.0;
        let mut m = vec![
            Market::new("US100", usa[1].0.clone(), usa[1].1.clone(), index(0)),
            Market::new("US500", usa[0].0.clone(), usa[0].1.clone(), index(1)),
            Market::new("US30", dow, vec![], index(2)),
            Market::new("dollar index", built.between(0, cut).then(own.between(cut, i64::MAX)), vec![(cut, gap)], dollar),
        ];
        let paid: Vec<Cost> = (0..PAIRS.len()).map(pair).collect();
        m.extend(fx.into_iter().zip(paid).zip(PAIRS).map(|((s, c), name)| Market::new(name, s, vec![], c)));
        for x in &mut m {
            x.s = x.s.between(0, midnight(TO.succ_opt().unwrap()));
        }
        Ok(World { m, clocks: Clocks::new(date(2009, 12, 31), date(2027, 12, 31)), own, usa, costs })
    }
}

/// The first market is traded, the second one is what it is compared with.
struct Duo {
    name: String,
    m: [usize; 2],
    /// do they move in opposite directions? none: what the correlation of the last sixty weekdays says
    opposite: Option<bool>,
}

fn duos() -> Vec<Duo> {
    let fx = |n: &str| FX + PAIRS.iter().position(|p| *p == n).unwrap();
    let named = |name: &str, a: usize, b: usize, opposite: bool| Duo { name: name.into(), m: [a, b], opposite: Some(opposite) };
    let mut v = vec![
        named("US100 with US500", US100, US500, false),
        named("US100 with US30", US100, US30, false),
        named("US100 with the dollar", US100, DOLLAR, true),
        named("US100 with AUD/USD", US100, fx("AUDUSD"), false),
        named("EUR/USD with the dollar", fx("EURUSD"), DOLLAR, true),
        named("GBP/USD with the dollar", fx("GBPUSD"), DOLLAR, true),
        named("EUR/USD with GBP/USD", fx("EURUSD"), fx("GBPUSD"), false),
        named("EUR/USD with USD/CHF", fx("EURUSD"), fx("USDCHF"), true),
        named("AUD/USD with NZD/USD", fx("AUDUSD"), fx("NZDUSD"), false),
        named("AUD/USD with USD/CAD", fx("AUDUSD"), fx("USDCAD"), true),
    ];
    for (i, a) in CHEAPEST.iter().enumerate() {
        for b in &CHEAPEST[i + 1..] {
            v.push(Duo { name: format!("{a} {b}"), m: [fx(a), fx(b)], opposite: None });
        }
    }
    v
}
/// How many of them have a name of their own; the others are the 21 duos of the currencies.
const NAMED: usize = 10;

/// One trade, in units of its stop.
#[derive(Clone, Copy)]
struct Done {
    day: i64,
    /// correlation of the two markets known that morning
    rho: f64,
    /// the traded market is the one that broke
    broke: bool,
    /// before costs, for each target: against the break, and with it
    r: [[f64; 4]; 2],
    /// spread, commission and slippage
    cost: [f64; 2],
    /// conversion of the result of the second target
    kept: [f64; 2],
    /// same hour on other days: average before costs, share won after them
    coin: [f64; 2],
}
impl Done {
    fn net(&self, way: usize) -> f64 {
        self.r[way][1] - self.cost[way] - self.kept[way]
    }
}

/// What a duo gives with candles of one length.
#[derive(Default)]
struct Part {
    /// weekdays with their hours, and the correlation known that morning
    days: Vec<(i64, f64)>,
    /// setups of each kind on each day
    found: [HashMap<i64, u32>; 5],
    trades: [Vec<Done>; 5],
    /// breaks of the traded market in which the other one breaks too
    both: Vec<Done>,
    /// day, correlation, the gap after four candles and at the day's end, costs of both legs, in usual moves of a candle
    gaps: Vec<(i64, f64, [f64; 2], f64)>,
}

struct Looked<'a> {
    w: &'a World,
    duo: &'a Duo,
    v: Vec<Candle>,
    range: Vec<f64>,
    minutes: i64,
    opposite: bool,
}

impl Looked<'_> {
    /// Out of the hours of trading, or a weekend: none.
    fn in_hours(&self, ts: i64) -> bool {
        Clocks::weekday(ts) && (HOURS[0]..=HOURS[1]).contains(&self.w.clocks.minutes(ts)[0])
    }
    fn killzone(&self, ts: i64) -> bool {
        let m = self.w.clocks.minutes(ts)[1];
        KILLZONES[(self.duo.m[0] < FX) as usize].iter().any(|z| z[0] < m && m <= z[1])
    }
    fn first(&self, ts: i64) -> Option<usize> {
        let s = &self.w.m[self.duo.m[0]].s;
        let i = s.t.partition_point(|t| *t < ts);
        s.t.get(i).is_some_and(|t| t - ts <= 600).then_some(i)
    }
    /// The trade taken after candle `k` because of `b`; second: when the one against the break is over.
    fn trade(&self, b: &Break, k: usize, rho: f64, luck: &mut Rng) -> Option<(Done, i64)> {
        let (m, c) = (&self.w.m[self.duo.m[0]], &self.w.clocks);
        let ts = self.v[k].end;
        let i = self.first(ts)?;
        let p = (m.s.v[i][0] + m.s.v[i][1]) / 2.0;
        let d = stop(&self.v, b, k, p, self.range[k])?;
        let until = c.new_york(ts, OUT);
        let ways = [-b.side, b.side].map(|dir| outcome(&m.s, i, until, dir, d));
        let fees = ways.map(|(_, over)| (m.side(c, ts, p) + m.side(c, over, p)) / d);
        let mut coin = [0.0; 2];
        let (mut n, mut tries) = (0, 0);
        while n < COINS && tries < 40 {
            tries += 1;
            let days = 1 + luck.below(42) as i64;
            let day = ts + 86_400 * if luck.below(2) == 0 { days } else { -days };
            let other = day + c.add(ts)[0] - c.add(day)[0];
            let Ok(q) = self.v.binary_search_by(|x| x.end.cmp(&other)) else { continue };
            let Some(j) = self.first(other).filter(|_| Clocks::weekday(other) && self.range[q] > 0.0) else { continue };
            let r = outcome(&m.s, j, c.new_york(other, OUT), -b.side, d / self.range[k] * self.range[q]).0[1];
            coin = [coin[0] + r, coin[1] + (r - fees[0] > m.cost.kept * r.abs()) as u8 as f64];
            n += 1;
        }
        let done = Done { day: day_of(ts), rho, broke: b.who == 0, r: ways.map(|x| x.0), cost: fees, kept: ways.map(|x| m.cost.kept * x.0[1].abs()), coin: coin.map(|x| x / n as f64) };
        Some((done, ways[0].1))
    }
    /// The one that broke against the one that held.
    fn gap(&self, b: &Break, rho: f64, sizes: &Sizes) -> Option<(i64, f64, [f64; 2], f64)> {
        let (c, ts) = (&self.w.clocks, self.v[b.k].end);
        let size = sizes.on(day_of(ts))?;
        let until = c.new_york(ts, OUT);
        let m = self.duo.m.map(|i| &self.w.m[i]);
        let p = [m[0].s.at(ts)?.0, m[1].s.at(ts)?.0];
        let way = [1.0, if self.opposite { -1.0 } else { 1.0 }];
        let at = |ts: i64| -> Option<f64> {
            let x: [Option<f64>; 2] = std::array::from_fn(|i| Some(way[i] * (m[i].s.at(ts)?.0 - p[i]) / size[i]));
            Some(-b.side * (x[b.who]? - x[1 - b.who]?))
        };
        let four = (ts + 240 * self.minutes).min(until);
        let cost = (0..2).map(|i| (m[i].side(c, ts, p[i]) + m[i].side(c, four, p[i])) / size[i]).sum();
        Some((day_of(ts), rho, [at(four)?, at(until).or_else(|| at(until - 14_400))?], cost))
    }
}

fn look(w: &World, duo: &Duo, minutes: i64, link: &Link, seed: u64, with_results: bool) -> Part {
    let mut out = Part::default();
    let mut luck = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let s = duo.m.map(|i| &w.m[i].s);
    for opposite in [false, true] {
        if duo.opposite.is_some_and(|x| x != opposite) {
            continue;
        }
        let v = candles(s[0], s[1], opposite, minutes);
        let l = Looked { w, duo, range: ranges(&v, 0), minutes, opposite, v };
        let size = Sizes::new(&l.v);
        // the correlation says which way round; a duo with a fixed one is taken as it is
        let rho = |ts: i64| match (duo.opposite, link.on(day_of(ts))) {
            (None, r) => r.filter(|r| (*r < 0.0) == opposite),
            (Some(_), r) => Some(r.unwrap_or(f64::NAN)),
        };
        let mut count = HashMap::<i64, i64>::new();
        l.v.iter().filter(|c| l.in_hours(c.end)).for_each(|c| *count.entry(day_of(c.end)).or_default() += 1);
        let full = (HOURS[1] - HOURS[0]) / minutes + 1;
        let mut days: Vec<i64> = count.into_iter().filter(|(d, n)| 10 * n >= 8 * full && rho(d * 86_400).is_some()).map(|x| x.0).collect();
        days.sort_unstable();
        let valid: HashSet<i64> = days.iter().copied().collect();
        out.days.extend(days.iter().map(|d| (*d, rho(d * 86_400).unwrap())));
        let all = breaks(&l.v, minutes);
        let mut busy = [0i64; 6];
        let mut i = 0;
        while i < all.len() {
            let k = all[i].k;
            let n = all[i..].iter().take_while(|b| b.k == k).count();
            let now = &all[i..i + n];
            i += n;
            let ts = l.v[k].end;
            let Some(r) = rho(ts).filter(|_| l.in_hours(ts) && valid.contains(&day_of(ts))) else { continue };
            // a candle that points both ways points nowhere
            let only = |alone: bool| {
                let mut x = now.iter().filter(|b| b.alone == alone && (alone || b.who == 0));
                let first = x.next()?;
                x.all(|b| b.side == first.side).then_some(first)
            };
            if let Some(b) = only(true) {
                let (level, hours, candle) = (b.day, l.killzone(ts), engulfing(&l.v, b).filter(|j| l.in_hours(l.v[*j].end) && day_of(l.v[*j].end) == day_of(ts)));
                let kinds = [Some(k), level.then_some(k), (level && hours).then_some(k), candle, candle.filter(|_| level && hours)];
                for (kind, k) in kinds.iter().enumerate().filter_map(|(i, k)| Some((i, (*k)?))) {
                    *out.found[kind].entry(day_of(ts)).or_default() += 1;
                    if with_results && l.v[k].end >= busy[kind] {
                        if let Some((t, over)) = l.trade(b, k, r, &mut luck) {
                            busy[kind] = over;
                            out.trades[kind].push(t);
                        }
                    }
                }
                if with_results {
                    out.gaps.extend(l.gap(b, r, &size));
                }
            }
            if let Some(b) = only(false).filter(|_| with_results && ts >= busy[5]) {
                if let Some((t, over)) = l.trade(b, k, r, &mut luck) {
                    busy[5] = over;
                    out.both.push(t);
                }
            }
        }
    }
    out
}

/// Every duo with every candle, on four threads: `[duo][length]`.
fn all(w: &World, duos: &[Duo], links: &[Link], with_results: bool) -> Vec<Vec<Part>> {
    let next = AtomicUsize::new(0);
    let n = LENGTHS.len();
    let mut out: Vec<(usize, Part)> = std::thread::scope(|t| {
        let h: Vec<_> = (0..4).map(|_| t.spawn(|| {
            let mut mine = vec![];
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= duos.len() * n {
                    return mine;
                }
                mine.push((i, look(w, &duos[i / n], LENGTHS[i % n], &links[i / n], 1 + i as u64, with_results)));
            }
        })).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    out.sort_by_key(|x| x.0);
    let mut out = out.into_iter().map(|x| x.1);
    duos.iter().map(|_| out.by_ref().take(n).collect()).collect()
}

struct Group {
    name: String,
    duos: Vec<usize>,
    /// smallest and largest correlation, whatever its sign
    rho: Option<[f64; 2]>,
}
impl Group {
    fn has(&self, rho: f64) -> bool {
        self.rho.is_none_or(|[a, b]| a <= rho.abs() && rho.abs() < b)
    }
}
fn groups(d: &[Duo]) -> Vec<Group> {
    let forex: Vec<usize> = (NAMED..d.len()).collect();
    let of = |name: &str, rho| Group { name: name.into(), duos: forex.clone(), rho: Some(rho) };
    let mut v = vec![of("F1 linked currency pairs", [LINKED[0], 2.0]), of("F2 loosely linked", [LINKED[1], LINKED[0]]), of("F3 not linked", [0.0, LINKED[1]])];
    let mut own: Vec<Group> = d[..NAMED].iter().enumerate().map(|(i, x)| Group { name: x.name.clone(), duos: vec![i], rho: None }).collect();
    v.splice(0..0, own.drain(..3));
    v.append(&mut own);
    v
}
/// Judged: the Nasdaq with the dollar, and the linked currency pairs.
const JUDGED: [usize; 2] = [2, 3];

fn halves(v: &[(i64, f64)]) -> [(usize, f64, f64); 2] {
    let cut = day_of(midnight(SECOND));
    [by_days(v.iter().copied().filter(|x| x.0 < cut)), by_days(v.iter().copied().filter(|x| x.0 >= cut))]
}

/// How often a day offers a setup: days, share of days for one duo, for any duo of the group, setups a day.
fn often(g: &Group, parts: &[Vec<Part>], length: usize, from: NaiveDate, to: NaiveDate) -> Value {
    let (a, z) = (day_of(midnight(from)), day_of(midnight(to)));
    let mut one = [0usize; 5];
    let (mut n, mut setups) = (0usize, [0u32; 5]);
    let (mut any, mut some): (HashSet<i64>, [HashSet<i64>; 5]) = Default::default();
    for &i in &g.duos {
        let p = &parts[i][length];
        for (d, _) in p.days.iter().filter(|x| (a..=z).contains(&x.0) && g.has(x.1)) {
            n += 1;
            any.insert(*d);
            for k in 0..5 {
                if let Some(c) = p.found[k].get(d) {
                    one[k] += 1;
                    setups[k] += c;
                    some[k].insert(*d);
                }
            }
        }
    }
    json!({"duo_days": n, "days": any.len(), "duos_a_day": n as f64 / any.len() as f64, "one_duo": one.map(|x| x as f64 / n as f64), "any_duo": some.map(|x| x.len() as f64 / any.len() as f64), "setups_a_duo_day": setups.map(|x| x as f64 / n as f64)})
}

fn numbers(v: &[Done]) -> Value {
    if v.len() < 30 {
        return json!({"n": v.len()});
    }
    let one = |way: usize| {
        let net: Vec<(i64, f64)> = v.iter().map(|x| (x.day, x.net(way))).collect();
        let (n, after, t) = by_days(net.iter().copied());
        let (won, lost): (Vec<f64>, Vec<f64>) = net.iter().map(|x| x.1).partition(|x| *x > 0.0);
        let (w, l) = (won.iter().sum::<f64>() / won.len() as f64, -lost.iter().sum::<f64>() / lost.len() as f64);
        let (_, before, tb) = by_days(v.iter().map(|x| (x.day, x.r[way][1])));
        let h = halves(&net);
        json!({"n": n, "before": before, "t_before": tb, "cost": before - after, "after": after, "t": t, "won": won.len() as f64 / n as f64, "needed": l / (w + l),
            "halves": h.iter().map(|x| json!({"n": x.0, "after": x.1, "t": x.2})).collect::<Vec<_>>(),
            "targets_before": (0..TARGETS.len()).map(|k| by_days(v.iter().map(|x| (x.day, x.r[way][k]))).1).collect::<Vec<_>>(),
            "passed": t >= 3.0 && h.iter().all(|x| x.1 > 0.0)})
    };
    let coin = |k: usize| v.iter().filter(|x| x.coin[k].is_finite()).map(|x| x.coin[k]).sum::<f64>() / v.iter().filter(|x| x.coin[k].is_finite()).count() as f64;
    let (_, more, t) = by_days(v.iter().filter(|x| x.coin[0].is_finite()).map(|x| (x.day, x.r[0][1] - x.coin[0])));
    json!({"reversal": one(0), "following": one(1), "coin": {"before": coin(0), "won": coin(1), "difference": more, "t": t}})
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

fn check(w: &World, d: &[Duo], links: &[Link]) -> Value {
    println!("DATA. First and last day of each market, and five-minute steps");
    for m in &w.m {
        let day = |t: Option<&i64>| t.and_then(|t| chrono::DateTime::from_timestamp(*t, 0)).map_or("-".into(), |t| t.date_naive().to_string());
        println!("   {:<13} {} to {}   {:>8}", m.name, day(m.s.t.first()), day(m.s.t.last()), m.s.t.len());
    }
    println!("\nCOSTS at FTMO at some hours of Paris, basis points in and out: {}", [10, 15, 17, 20].map(|h| format!("{h}:00")).join("  "));
    for m in &w.m {
        let p = { let v = m.s.v.last().unwrap(); m.quoted(*m.s.t.last().unwrap(), v[4]) };
        println!("   {:<13} {}{}", m.name, [10, 15, 17, 20].map(|h| format!("{:.2}", 2e4 * m.cost.side(h * 60, p) / p)).join("   "), if m.cost.kept > 0.0 { "   and 0.7% of each result" } else { "" });
    }
    // Addendum T counted 18.2 a week with the S&P breaking and 21.7 with the Nasdaq breaking, June 2010 to 9 July 2026, all hours
    let v = candles(&w.m[US100].s, &w.m[US500].s, false, 15);
    let end = midnight(date(2026, 7, 10));
    let n = [0, 1].map(|who| breaks(&v, 15).iter().filter(|b| b.alone && b.who == who && v[b.k].end < end).count() as f64);
    let weeks = (end - midnight(FROM)) as f64 / (7.0 * 86_400.0);
    println!("\nTHE SAME DEFINITION as Addendum T: US500 breaks and US100 holds {:.1} times a week (18.2 there), the reverse {:.1} (21.7), 15-minute candles, all hours", n[1] / weeks, n[0] / weeks);
    // the dollar index that is built, and Exness's own
    let built = &w.m[DOLLAR].s.between(midnight(date(2021, 7, 1)), midnight(OWN));
    let mut two = json!({});
    for minutes in [15, 60] {
        let c = candles(built, &w.own, false, minutes);
        let move_of = |x: usize| c.windows(2).map(|w| w[1].c[x] - w[0].c[x]).collect::<Vec<f64>>();
        let (a, b) = (move_of(0), move_of(1));
        let n = a.len() as f64;
        let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
        let cov = |x: &[f64], y: &[f64], mx: f64, my: f64| x.iter().zip(y).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>();
        let rho = cov(&a, &b, ma, mb) / (cov(&a, &a, ma, ma) * cov(&b, &b, mb, mb)).sqrt();
        let set = |s: &Series| -> HashSet<(i64, bool)> {
            let v = candles(&w.m[US100].s.between(built.t[0], midnight(OWN)), s, true, minutes);
            breaks(&v, minutes).iter().filter(|b| b.alone).map(|b| (v[b.k].end, b.side < 0.0)).collect()
        };
        let (x, y) = (set(built), set(&w.own));
        let both = x.intersection(&y).count() as f64;
        println!("   dollar index built from its pairs against Exness's own, July 2021 to April 2026, {minutes} minutes: correlation {rho:.3}; {:.0}% of the divergences with US100 are found with both", 200.0 * both / (x.len() + y.len()) as f64);
        two[minutes.to_string()] = json!({"correlation": rho, "same_divergences": 2.0 * both / (x.len() + y.len()) as f64});
    }
    println!("\nTHE LINK: correlation of 15-minute moves over the sixty weekdays before the last day of the data");
    let last = day_of(midnight(TO));
    let now: Vec<Value> = d.iter().zip(links).map(|(d, l)| json!({"duo": d.name, "rho": l.on(last)})).collect();
    println!("   {}", now.iter().map(|x| format!("{} {:+.2}", x["duo"].as_str().unwrap(), f(&x["rho"]))).collect::<Vec<_>>().join("   "));
    json!({"weekly_as_in_T": {"US500_breaks": n[1] / weeks, "US100_breaks": n[0] / weeks}, "dollar": two, "links": now})
}

/// How many breaks of a swing are divergences since 2019, in the hours of trading, with the real partner and with a false one: the same prices
/// one and two weeks earlier or later, which cannot know anything.
fn partners(w: &World, d: &[Duo]) -> Value {
    println!("\nREAL AND FALSE PARTNERS: share of the breaks that are divergences since 2019; the false partner is the same one of another week");
    let share = |a: &Series, b: &Series, opposite: bool, minutes: i64| {
        let v = candles(a, b, opposite, minutes);
        let mut n = [0.0; 2];
        for x in breaks(&v, minutes) {
            let ts = v[x.k].end;
            if ts >= midnight(SECOND) && Clocks::weekday(ts) && (HOURS[0]..=HOURS[1]).contains(&w.clocks.minutes(ts)[0]) {
                n = [n[0] + 1.0, n[1] + x.alone as u8 as f64];
            }
        }
        n[1] / n[0]
    };
    let one = |x: &Duo| {
        let [a, b] = x.m.map(|i| w.m[i].s.between(midnight(SECOND) - 30 * 86_400, i64::MAX));
        [15, 60].map(|minutes| {
            let false_ones = [-2, -1, 1, 2].map(|k: i64| share(&a, &Series { t: b.t.iter().map(|t| t + k * 7 * 86_400).collect(), v: b.v.clone() }, x.opposite == Some(true), minutes));
            [share(&a, &b, x.opposite == Some(true), minutes), false_ones.iter().sum::<f64>() / 4.0]
        })
    };
    let rows: Vec<[[f64; 2]; 2]> = std::thread::scope(|t| {
        let h: Vec<_> = d[..NAMED].chunks(3).map(|c| t.spawn(move || c.iter().map(one).collect::<Vec<_>>())).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut out = json!({});
    for (x, r) in d.iter().zip(&rows) {
        println!("   {:<26} 15 minutes {:>3.0}% (false {:>3.0}%)   60 minutes {:>3.0}% (false {:>3.0}%)", x.name, 100.0 * r[0][0], 100.0 * r[0][1], 100.0 * r[1][0], 100.0 * r[1][1]);
        out[&x.name] = json!({"15": {"real": r[0][0], "false": r[0][1]}, "60": {"real": r[1][0], "false": r[1][1]}});
    }
    out
}

/// Rule 2 of the frozen book on US100, split by whether the S&P or the dollar moves with it.
fn veto(w: &World) -> Value {
    println!("\nQUESTION 5. The second chart as a veto: trades of rule 2 on US100 (FOLLOWED), after costs, in units of the day's risk");
    let days = weekdays(FROM, TO);
    let of = |i: usize| {
        let m = Session { pair: 0, ..MARKETS[i] };
        let (s, c) = &w.usa[i];
        (trades(s, &m, &days, PAST, 0, c), m)
    };
    let ((nq, m), (es, _)) = (of(1), of(0));
    let r: Vec<Vec<Option<f64>>> = nq.iter().map(|t| vec![t.as_ref().and_then(|t| result(t, false))]).collect();
    let size = sizes(&r, &[0]);
    let side: Vec<f64> = m.looks(TO).iter().map(|h| w.costs.side(0, *h, 1.0)).collect();
    // day, result, confirmed by the S&P, by the dollar
    let mut v: Vec<(NaiveDate, f64, Option<bool>, Option<bool>)> = vec![];
    for ((d, t), (e, z)) in days.iter().zip(&nq).zip(es.iter().zip(&size)) {
        let (Some(t), Some(z)) = (t, z) else { continue };
        let open = w.m[DOLLAR].s.at(m.open.on(*d));
        for x in t {
            let net = z[0] * (x.side * (x.p[1] / x.p[0] - 1.0) - side[x.k[0]] - side[x.k[1]]);
            let by_es = e.as_ref().map(|e| e.iter().any(|y| y.side == x.side && y.k[0] <= x.k[0] && x.k[0] < y.k[1]));
            let by_dollar = open.zip(w.m[DOLLAR].s.at(x.ts[0])).filter(|_| *d >= FOREX).map(|(a, b)| x.side * (b.0 - a.0) < 0.0);
            v.push((*d, net, by_es, by_dollar));
        }
    }
    let mut out = json!({"trades": v.len(), "days_with_a_trade": v.iter().map(|x| x.0).collect::<HashSet<_>>().len(), "days": size.iter().zip(&nq).filter(|x| x.0.is_some() && x.1.is_some()).count()});
    println!("   {} trades on {} of {} days", v.len(), out["days_with_a_trade"], out["days"]);
    for (name, pick) in [("US500", 2), ("the dollar", 3)] {
        let is = |x: &(NaiveDate, f64, Option<bool>, Option<bool>)| if pick == 2 { x.2 } else { x.3 };
        let part = |yes: bool, a: NaiveDate, z: NaiveDate| -> Vec<(i64, f64)> { v.iter().filter(|x| is(x) == Some(yes) && (a..=z).contains(&x.0)).map(|x| (day_of(midnight(x.0)), x.1)).collect() };
        let mut rows = vec![];
        for (label, a, z) in [("all years", FROM, TO), ("until 2018", FROM, SECOND.pred_opt().unwrap()), ("since 2019", SECOND, TO)] {
            let (c, u) = (part(true, a, z), part(false, a, z));
            let (x, y) = (by_days(c.iter().copied()), by_days(u.iter().copied()));
            let (diff, t) = apart(&c, &u);
            println!("   {name:<11} {label:<11} confirmed {:>5} trades {:>+7.4} (t {:>+5.2})   not {:>5} trades {:>+7.4} (t {:>+5.2})   difference {:>+7.4} (t {:>+5.2})", x.0, x.1, x.2, y.0, y.1, y.2, diff, t);
            rows.push(json!({"years": label, "confirmed": {"n": x.0, "mean": x.1, "t": x.2}, "not": {"n": y.0, "mean": y.1, "t": y.2}, "difference": diff, "t": t}));
        }
        let passed = f(&rows[0]["t"]) >= 2.3 && f(&rows[1]["difference"]) > 0.0 && f(&rows[2]["difference"]) > 0.0;
        println!("   {name}: better when confirmed (t at least 2.3, same sign in both halves): {}", yes(passed));
        // the rule without the trades that are not confirmed, day by day; days without a trade are nothing
        let by_day = |all: bool| -> Vec<f64> {
            let mut sum = HashMap::<NaiveDate, f64>::new();
            v.iter().filter(|x| all || is(x) == Some(true)).for_each(|x| *sum.entry(x.0).or_default() += x.1);
            days.iter().zip(size.iter().zip(&nq)).filter(|(d, (z, t))| z.is_some() && t.is_some() && (pick == 2 || **d >= FOREX)).map(|(d, _)| sum.get(d).copied().unwrap_or(0.0)).collect()
        };
        out[name] = json!({"rows": rows, "passed": passed, "whole": say("rule 2, every trade", &by_day(true)), "confirmed_only": say(&format!("rule 2, only confirmed by {name}"), &by_day(false))});
    }
    out
}

pub fn run(data: &Path, minutes: &Path, table: &Path, only_check: bool, out: &Path) -> Result<()> {
    let w = World::load(data, minutes, table)?;
    let d = duos();
    let links: Vec<Link> = std::thread::scope(|t| {
        let h: Vec<_> = d.chunks(d.len().div_ceil(4)).map(|c| { let w = &w; t.spawn(move || c.iter().map(|d| Link::new(&candles(&w.m[d.m[0]].s, &w.m[d.m[1]].s, false, 15))).collect::<Vec<_>>()) }).collect();
        h.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut report = json!({"check": check(&w, &d, &links), "partners": partners(&w, &d)});
    let g = groups(&d);
    let parts = all(&w, &d, &links, !only_check);

    println!("\nQUESTION 1. How often a weekday offers a setup, 8:00 to 21:00 in Paris, 2019 to November 2026");
    println!("   {:<26} {:>7}  {}", "", "", KINDS.map(|k| format!("{k:>25}")).join(""));
    for (l, len) in LENGTHS.iter().enumerate() {
        println!("  candles of {len} minutes: share of the days for one duo (for any duo of the group), and setups a day");
        for x in &g {
            let o = often(x, &parts, l, SECOND, TO);
            println!("   {:<26} {:>4} d  {}", x.name, o["days"], (0..5).map(|k| format!("{:>25}", format!("{:.0}% ({:.0}%) {:.2}", 100.0 * f(&o["one_duo"][k]), 100.0 * f(&o["any_duo"][k]), f(&o["setups_a_duo_day"][k])))).collect::<String>());
            report["often"][len.to_string()][&x.name] = json!({"since_2019": o, "all_years": often(x, &parts, l, FROM, TO)});
        }
    }
    if only_check {
        return Ok(());
    }

    println!("\nQUESTION 2. What it is worth, in units of the stop's distance (R), target 2 R, after FTMO's costs; t by day");
    println!("   {:<26} {:<25} {:>7} {:>5} {:>6} {:>5} | {:>7} {:>6} {:>7} {:>6} | {:>7} {:>7} | {:>13} | {:>13}", "", "", "trades", "won", "needed", "coin", "before", "cost", "after", "t", "to 2018", "2019 on", "following", "less the coin");
    let mut passed = vec![];
    for (l, len) in LENGTHS.iter().enumerate() {
        println!("  candles of {len} minutes");
        for (i, x) in g.iter().enumerate() {
            for (k, kind) in KINDS.iter().enumerate() {
                let v: Vec<Done> = x.duos.iter().flat_map(|j| parts[*j][l].trades[k].iter().filter(|t| x.has(t.rho)).copied()).collect();
                let n = numbers(&v);
                if let Some(r) = n.get("reversal") {
                    let (q, c) = (&n["following"], &n["coin"]);
                    println!("   {:<26} {kind:<25} {:>7} {:>4.0}% {:>5.0}% {:>4.0}% | {:>+7.3} {:>6.3} {:>+7.3} {:>+6.1} | {:>+7.3} {:>+7.3} | {:>+7.3} {:>+5.1} | {:>+7.3} {:>+5.1}", if k == 0 { x.name.as_str() } else { "" }, v.len(), 100.0 * f(&r["won"]), 100.0 * f(&r["needed"]), 100.0 * f(&c["won"]), f(&r["before"]), f(&r["cost"]), f(&r["after"]), f(&r["t"]), f(&r["halves"][0]["after"]), f(&r["halves"][1]["after"]), f(&q["after"]), f(&q["t"]), f(&c["difference"]), f(&c["t"]));
                    if JUDGED.contains(&i) && *len > 5 && (k == 0 || k == STRICT) {
                        for way in ["reversal", "following"] {
                            passed.push(json!({"group": x.name, "minutes": len, "setup": kind, "trade": way, "after": n[way]["after"], "t": n[way]["t"], "passed": n[way]["passed"]}));
                        }
                    }
                }
                report["worth"][len.to_string()][&x.name][kind] = n;
            }
        }
    }
    println!("  the numbers that judge ({} of 16 could be counted):", passed.len());
    for p in &passed {
        println!("   {:<26} {:>2} minutes  {:<20} {:<10} {:>+7.3} R (t {:>+5.1})   {}", p["group"].as_str().unwrap(), p["minutes"], p["setup"].as_str().unwrap(), p["trade"].as_str().unwrap(), f(&p["after"]), f(&p["t"]), yes(p["passed"] == json!(true)));
    }
    report["judged"]["worth"] = json!(passed);

    println!("\nQUESTION 3. Does the second chart add anything? Breaks of the traded market when the other one holds, against breaks of both: same trade, before costs");
    for (l, len) in LENGTHS.iter().enumerate() {
        for x in g.iter() {
            let of = |both: bool| -> Vec<(i64, f64)> { x.duos.iter().flat_map(|j| { let p = &parts[*j][l]; if both { &p.both } else { &p.trades[0] } }.iter().filter(|t| x.has(t.rho) && t.broke)).map(|t| (t.day, t.r[0][1])).collect() };
            let (a, b) = (of(false), of(true));
            if a.len() < 30 || b.len() < 30 {
                continue;
            }
            let ((_, ma, ta), (_, mb, tb), (diff, t)) = (by_days(a.iter().copied()), by_days(b.iter().copied()), apart(&a, &b));
            println!("   {len:>2} minutes  {:<26} alone {:>7} trades {ma:>+7.3} (t {ta:>+5.1})   both {:>7} trades {mb:>+7.3} (t {tb:>+5.1})   difference {diff:>+7.3} (t {t:>+5.1})", x.name, a.len(), b.len());
            report["second_chart"][len.to_string()][&x.name] = json!({"alone": {"n": a.len(), "mean": ma, "t": ta}, "both": {"n": b.len(), "mean": mb, "t": tb}, "difference": diff, "t": t});
        }
    }

    println!("\nQUESTION 4. Does the gap close? The one that broke against the one that held, in usual moves of one candle, before costs");
    let mut gaps = vec![];
    for (l, len) in LENGTHS.iter().enumerate() {
        for (i, x) in g.iter().enumerate() {
            let v: Vec<_> = x.duos.iter().flat_map(|j| parts[*j][l].gaps.iter().filter(|t| x.has(t.1)).copied()).collect();
            let of = |k: usize| by_days(v.iter().map(|x| (x.0, x.2[k])));
            let ((n, m, t), (_, me, te)) = (of(0), of(1));
            let cost = v.iter().map(|x| x.3).sum::<f64>() / v.len() as f64;
            let h = halves(&v.iter().map(|x| (x.0, x.2[0])).collect::<Vec<_>>());
            println!("   {len:>2} minutes  {:<26} {n:>7}   after four candles {m:>+7.3} (t {t:>+5.1}; to 2018 {:>+6.3}, 2019 on {:>+6.3})   at the day's end {me:>+7.3} (t {te:>+5.1})   costs of both legs {cost:.2}", x.name, h[0].1, h[1].1);
            let ok = t.abs() >= 3.0 && m.abs() > cost && h.iter().all(|x| x.1 * m > 0.0);
            let row = json!({"group": x.name, "minutes": len, "n": n, "four": m, "t": t, "halves": [h[0].1, h[1].1], "end": me, "t_end": te, "cost": cost, "passed": ok});
            if JUDGED.contains(&i) && *len > 5 {
                gaps.push(row.clone());
            }
            report["gap"][len.to_string()][&x.name] = row;
        }
    }
    for p in &gaps {
        println!("   judged: {:<26} {:>2} minutes   {}", p["group"].as_str().unwrap(), p["minutes"], yes(p["passed"] == json!(true)));
    }
    report["judged"]["gap"] = json!(gaps);

    report["veto"] = veto(&w);
    std::fs::write(out, serde_json::to_string_pretty(&report)?)?;
    println!("✓ {}", out.display());
    Ok(())
}
