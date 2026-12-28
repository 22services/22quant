//! The multi-market book (Addendum AU): shares, currencies, gold, silver and oil, moved by three documented sources that do not depend on
//! each other: what is paid for holding (shares, gold), price trends (1, 3, 12 months) and trends of the economy itself (growth,
//! inflation, trade, monetary policy, risk). Rules of Brooks 2017 and Brooks, Feilbogen, Ooi & Akant 2023 (AQR).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Datelike, Duration, NaiveDate, Weekday};

pub const COUNTRIES: [&str; 10] = ["US", "GB", "DE", "FR", "JP", "AU", "CA", "NZ", "CH", "SE"];
pub const CURRENCIES: [&str; 8] = ["EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "NZD", "SEK"];
/// Gross domestic product of 2000 in current US $ (World Bank, NY.GDP.MKTP.CD), as weights of the consumers of oil and metals.
pub const GDP_2000: [f64; 10] = [10.251, 1.665, 1.967, 1.361, 5.042, 0.417, 0.745, 0.053, 0.282, 0.263];

/// Months since year 0.
pub fn month(d: NaiveDate) -> usize {
    (d.year() * 12 + d.month() as i32 - 1) as usize
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Class {
    Shares,
    Currency,
    Commodity,
    Coin,
}

pub struct Market {
    pub name: &'static str,
    pub class: Class,
    /// index in `COUNTRIES`; unused for commodities and coins
    pub country: usize,
    /// cost of a trade, one way, as a share of its value
    pub cost: f64,
    /// a currency counts from the month in which it floats
    pub from: (i32, u32),
    /// what a short pays a year in dividends
    pub dividend: f64,
}

const fn m(name: &'static str, class: Class, country: usize, bp: f64, from: (i32, u32), dividend: f64) -> Market {
    Market { name, class, country, cost: bp / 1e4, from, dividend }
}
use Class::*;
pub const MARKETS: [Market; 19] = [
    m("US500", Shares, 0, 1.0, (1971, 1), 0.03),
    m("UK100", Shares, 1, 1.0, (1971, 1), 0.03),
    m("GER40", Shares, 2, 1.0, (1971, 1), 0.0),
    m("FRA40", Shares, 3, 1.5, (1971, 1), 0.03),
    m("JPN225", Shares, 4, 1.5, (1971, 1), 0.03),
    m("AUS200", Shares, 5, 1.5, (1971, 1), 0.03),
    m("EURUSD", Currency, 2, 1.0, (1973, 3), 0.0),
    m("GBPUSD", Currency, 1, 1.0, (1972, 7), 0.0),
    m("JPYUSD", Currency, 4, 1.0, (1973, 2), 0.0),
    m("CHFUSD", Currency, 8, 1.0, (1973, 2), 0.0),
    m("CADUSD", Currency, 6, 1.0, (1971, 1), 0.0),
    m("AUDUSD", Currency, 5, 1.0, (1983, 12), 0.0),
    m("NZDUSD", Currency, 7, 2.0, (1985, 3), 0.0),
    m("SEKUSD", Currency, 9, 3.0, (1992, 12), 0.0),
    m("XAUUSD", Commodity, 0, 1.0, (1975, 4), 0.0),
    m("XAGUSD", Commodity, 0, 3.0, (1971, 1), 0.0),
    m("WTIUSD", Commodity, 0, 3.0, (1971, 1), 0.0),
    m("BTCUSD", Coin, 0, 4.0, (1971, 1), 0.0),
    m("ETHUSD", Coin, 0, 5.0, (1971, 1), 0.0),
];
pub const N: usize = MARKETS.len();
const GOLD: usize = 14;
const OIL: usize = 16;

/// Values by month and country.
#[derive(Default, Clone)]
pub struct Months(pub BTreeMap<usize, Vec<Option<f64>>>);

impl Months {
    pub fn load(path: &Path) -> Result<Months> {
        let mut t = BTreeMap::new();
        for l in std::fs::read_to_string(path).with_context(|| path.display().to_string())?.lines().skip(1) {
            let mut v = l.split(',');
            let p = v.next().context("empty line")?;
            let (y, mm) = p.split_once('-').context("month")?;
            t.insert(12 * y.parse::<usize>()? + mm.parse::<usize>()? - 1, v.map(|x| x.parse().ok()).collect());
        }
        Ok(Months(t))
    }
    pub fn at(&self, m: usize, c: usize) -> Option<f64> {
        *self.0.get(&m)?.get(c)?
    }
}

/// The economy's numbers, each with the date from which it could be known.
#[derive(Default, Clone)]
pub struct Economy {
    pub gdp: Months,
    pub cpi: Months,
    pub y2: Months,
    pub rate3m: Months,
    pub call: Months,
    pub shares: Months,
    pub neer_month: Months,
    pub neer_end: Months,
    /// columns: monthly average, last day of the month
    pub neer_euro: Months,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme {
    Growth,
    Inflation,
    Trade,
    Policy,
    Risk,
}
pub const THEMES: [Theme; 5] = [Theme::Growth, Theme::Inflation, Theme::Trade, Theme::Policy, Theme::Risk];

impl Economy {
    pub fn load(dir: &Path) -> Result<Economy> {
        let l = |f: &str| Months::load(&dir.join(f));
        Ok(Economy { gdp: l("gdp.csv")?, cpi: l("cpi.csv")?, y2: l("y2.csv")?, rate3m: l("rate3m.csv")?, call: l("call.csv")?, shares: l("shares.csv")?, neer_month: l("neer_month.csv")?, neer_end: l("neer_end.csv")?, neer_euro: l("neer_euro.csv")? })
    }

    /// One-year change known at the end of month `m`: growth and inflation in points, the trade-weighted currency and shares in logs,
    /// the two-year yield in points. `euro`: the euro area's own trade-weighted index from 1999.
    pub fn change(&self, th: Theme, c: usize, m: usize, euro: bool) -> Option<f64> {
        let diff = |s: &Months, c: usize, m: usize| Some(s.at(m, c)? - s.at(m - 12, c)?);
        let log = |s: &Months, c: usize, m: usize| Some((s.at(m, c)? / s.at(m - 12, c)?).ln());
        match th {
            // a quarter counts from three months after its end (the paper's "lagged one quarter")
            Theme::Growth => diff(&self.gdp, c, 3 * ((m + 1 - 3) / 3) - 1),
            // consumer prices count from the end of the second month after theirs; Australia and New Zealand report by quarter
            Theme::Inflation => (m - 4..=m - 2).rev().find_map(|k| diff(&self.cpi, c, k)),
            Theme::Trade if euro && m >= 12 * 1999 => log(&self.neer_euro, 1, m).or_else(|| log(&self.neer_euro, 0, m)).or_else(|| log(&self.neer_euro, 1, m - 1)),
            Theme::Trade => log(&self.neer_end, c, m).or_else(|| log(&self.neer_month, c, m)).or_else(|| log(&self.neer_end, c, m - 1)),
            Theme::Policy => [m, m - 1].iter().find_map(|&k| diff(&self.y2, c, k)).or_else(|| [m, m - 1].iter().find_map(|&k| diff(&self.rate3m, c, k))).or_else(|| [m, m - 1].iter().find_map(|&k| diff(&self.call, c, k))),
            Theme::Risk => [m, m - 1].iter().find_map(|&k| log(&self.shares, c, k)),
        }
    }

    /// Average of a country's one-year share returns up to month `m` (at least five years of them).
    fn usual_risk(&self, c: usize, m: usize) -> Option<f64> {
        let v: Vec<f64> = (12 * 1961..=m).filter_map(|k| Some((self.shares.at(k, c)? / self.shares.at(k - 12, c)?).ln())).collect();
        (v.len() >= 60).then(|| v.iter().sum::<f64>() / v.len() as f64)
    }

    /// Short rate of the month before, % a year.
    pub fn short_rate(&self, c: usize, m: usize) -> f64 {
        (m - 4..m).rev().find_map(|k| self.rate3m.at(k, c).or_else(|| self.call.at(k, c)).or_else(|| self.y2.at(k, c))).unwrap_or(0.0)
    }
}

pub type Matrix = [[f64; N]; N];

pub struct World {
    pub days: Vec<NaiveDate>,
    /// last close known on each weekday, NaN before the first
    pub px: Vec<Vec<f64>>,
    pub ret: Vec<Vec<f64>>,
    /// RiskMetrics volatility of a day (λ 0.94), known at its close; NaN for the first 60 days
    pub vol: Vec<Vec<f64>>,
    pub eco: Economy,
    /// (month, index of its last weekday)
    pub ends: Vec<(usize, usize)>,
    /// at each month end: correlations, and every question with the answer of every market that has one
    pub corr: Vec<Matrix>,
    pub asked: Vec<Vec<Question>>,
}

pub const LAMBDA: f64 = 0.94;
const WARM: usize = 60;
/// Correlations: three years of weekly sums, at least one.
const CORR: usize = 756;
const CORR_MIN: usize = 252;

/// Volatility known at each close; zero days of a holiday count as days.
pub fn riskmetrics(r: &[f64]) -> Vec<f64> {
    let mut out = vec![f64::NAN; r.len()];
    let Some(s) = r.iter().position(|x| x.is_finite()) else { return out };
    if s + WARM >= r.len() {
        return out;
    }
    let mut v = r[s..s + WARM].iter().map(|x| x * x).sum::<f64>() / WARM as f64;
    out[s + WARM - 1] = v.sqrt();
    for t in s + WARM..r.len() {
        v = LAMBDA * v + (1.0 - LAMBDA) * r[t] * r[t];
        out[t] = v.sqrt();
    }
    out
}

/// Volatility since the first day of a market, known at each close: what sizes would rest on without `riskmetrics`.
pub fn since_first(r: &[f64]) -> Vec<f64> {
    let mut out = vec![f64::NAN; r.len()];
    let Some(s) = r.iter().position(|x| x.is_finite()) else { return out };
    let mut sum = 0.0;
    for t in s..r.len() {
        sum += r[t] * r[t];
        if t + 1 >= s + WARM {
            out[t] = (sum / (t + 1 - s) as f64).sqrt();
        }
    }
    out
}

/// Joins series by their returns: each part rules up to its date, the last one to the end.
pub fn splice(parts: &[(&BTreeMap<NaiveDate, f64>, NaiveDate)]) -> BTreeMap<NaiveDate, f64> {
    let mut out: BTreeMap<NaiveDate, f64> = BTreeMap::new();
    let mut from = NaiveDate::MIN;
    for (s, to) in parts {
        let before = out.values().last().copied();
        // the level at which this part takes over: its own last price up to the junction
        let base = s.range(..=from).next_back().map(|x| *x.1);
        for (d, p) in s.range(..=*to).filter(|x| *x.0 > from) {
            out.insert(*d, match (before, base) {
                (Some(b), Some(x)) => b * p / x,
                _ => *p,
            });
        }
        from = *to;
    }
    out
}

pub type Prices = BTreeMap<String, BTreeMap<NaiveDate, f64>>;

pub fn load_px(path: &Path) -> Result<Prices> {
    let mut t = Prices::new();
    for l in std::fs::read_to_string(path).with_context(|| path.display().to_string())?.lines().skip(1) {
        let v: Vec<&str> = l.split(',').collect();
        t.entry(v[0].into()).or_default().insert(v[1].parse()?, v[2].parse()?);
    }
    Ok(t)
}

/// A file with one date column and one column per series.
pub fn load_wide(path: &Path) -> Result<Prices> {
    let s = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
    let head: Vec<&str> = s.lines().next().context("empty")?.split(',').collect();
    let mut t = Prices::new();
    for l in s.lines().skip(1) {
        let v: Vec<&str> = l.split(',').collect();
        for (h, x) in head.iter().zip(&v).skip(1) {
            if let Ok(x) = x.parse() {
                t.entry(h.to_string()).or_default().insert(v[0].parse()?, x);
            }
        }
    }
    Ok(t)
}

const fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(y, m, d) {
        Some(d) => d,
        None => panic!(),
    }
}

/// Oil by its front contract, except the three days on which the expiring one went below zero (April 2020): there the fund that had
/// already moved on (USO) stands in.
fn oil(front: &BTreeMap<NaiveDate, f64>, uso: &BTreeMap<NaiveDate, f64>) -> BTreeMap<NaiveDate, f64> {
    let (a, b) = (day(2020, 4, 17), day(2020, 4, 22));
    splice(&[(front, a), (uso, b), (front, NaiveDate::MAX)])
}

impl World {
    /// `px`: Yahoo's closes by symbol name; `fx`: dollars per unit; `metals`: gold and silver before August 2000.
    pub fn new(px: &Prices, fx: &Prices, metals: &Prices, eco: Economy, last: NaiveDate) -> World {
        let none = BTreeMap::new();
        let p = |k: &str| px.get(k).unwrap_or(&none);
        let old = |k: &str| metals.get(k).unwrap_or(&none);
        let series: Vec<BTreeMap<NaiveDate, f64>> = MARKETS.iter().map(|m| match m.name {
            "US500" => p("SPX").clone(),
            "UK100" => p("FTSE").clone(),
            "GER40" => p("DAX").clone(),
            "FRA40" => p("CAC").clone(),
            "JPN225" => p("N225").clone(),
            "AUS200" => splice(&[(p("AORD"), day(1992, 11, 30)), (p("AXJO"), NaiveDate::MAX)]),
            "XAUUSD" => splice(&[(old("GOLD"), day(2000, 8, 31)), (p("GOLD"), NaiveDate::MAX)]),
            "XAGUSD" => splice(&[(old("SILVER"), day(2000, 8, 31)), (p("SILVER"), NaiveDate::MAX)]),
            "WTIUSD" => oil(p("WTI"), p("USO")),
            "BTCUSD" => p("BTC").clone(),
            "ETHUSD" => p("ETH").clone(),
            c => fx.get(&c[..3]).cloned().unwrap_or_default(),
        }).collect();
        let first = day(1971, 1, 4);
        let days: Vec<NaiveDate> = first.iter_days().take_while(|d| *d <= last).filter(|d| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)).collect();
        let px: Vec<Vec<f64>> = series.iter().zip(&MARKETS).map(|(s, m)| {
            let start = day(m.from.0, m.from.1, 1);
            days.iter().map(|d| if *d < start { f64::NAN } else { s.range(start..=*d).next_back().map_or(f64::NAN, |x| *x.1) }).collect()
        }).collect();
        World::from_prices(days, px, eco)
    }

    pub fn from_prices(days: Vec<NaiveDate>, px: Vec<Vec<f64>>, eco: Economy) -> World {
        let ret: Vec<Vec<f64>> = px.iter().map(|p| (0..p.len()).map(|t| if t == 0 { f64::NAN } else { p[t] / p[t - 1] - 1.0 }).collect()).collect();
        let vol = ret.iter().map(|r| riskmetrics(r)).collect();
        // the month of the last day is complete only when the next weekday belongs to another month
        let next = |d: NaiveDate| d + Duration::days(if d.weekday() == Weekday::Fri { 3 } else { 1 });
        let ends: Vec<(usize, usize)> = days.iter().enumerate().filter(|(_, d)| month(next(**d)) != month(**d)).map(|(i, d)| (month(*d), i)).collect();
        let mut w = World { days, px, ret, vol, eco, ends, corr: vec![], asked: vec![] };
        let n = w.ends.len();
        let usual: Vec<Vec<Option<f64>>> = (0..COUNTRIES.len()).map(|c| w.ends.iter().map(|x| w.eco.usual_risk(c, x.0)).collect()).collect();
        let r = &w;
        (w.corr, w.asked) = std::thread::scope(|s| {
            let usual = &usual;
            let h: Vec<_> = (0..4).map(|k| s.spawn(move || (n * k / 4..n * (k + 1) / 4).map(|e| (r.correlation(r.ends[e].1), r.ask(e, &|c| usual[c][e]))).collect::<Vec<_>>())).collect();
            h.into_iter().flat_map(|h| h.join().unwrap()).unzip()
        });
        w
    }

    /// Correlations known at the close of day `t`: weekly sums of returns, each divided by the volatility expected for its day.
    /// NaN where fewer than a year is common to both.
    fn correlation(&self, t: usize) -> Matrix {
        let from = (t + 1).saturating_sub(CORR);
        let z: Vec<Vec<f64>> = (0..N).map(|i| {
            let d: Vec<f64> = (from..=t).map(|k| if k == 0 { f64::NAN } else { self.ret[i][k] / self.vol[i][k - 1] }).collect();
            (0..d.len()).map(|k| if k < 4 { f64::NAN } else { d[k - 4..=k].iter().sum() }).collect()
        }).collect();
        let mut c = [[f64::NAN; N]; N];
        for i in 0..N {
            for j in 0..=i {
                let (mut n, mut a, mut b, mut ab, mut aa, mut bb) = (0usize, 0.0, 0.0, 0.0, 0.0, 0.0);
                for (x, y) in z[i].iter().zip(&z[j]) {
                    if x.is_finite() && y.is_finite() {
                        n += 1;
                        (a, b, ab, aa, bb) = (a + x, b + y, ab + x * y, aa + x * x, bb + y * y);
                    }
                }
                if n >= CORR_MIN {
                    let n = n as f64;
                    let r = (ab - a * b / n) / ((aa - a * a / n) * (bb - b * b / n)).sqrt();
                    (c[i][j], c[j][i]) = (r, r);
                }
            }
        }
        c
    }
}

/// Positions in units of risk, one per market.
pub type Risk = [f64; N];

pub fn risk_of(a: &Risk, corr: &Matrix) -> f64 {
    let (mut v, mut own) = (0.0, 0.0);
    for i in 0..N {
        own += a[i] * a[i];
        for j in 0..N {
            if a[i] != 0.0 && a[j] != 0.0 {
                v += a[i] * a[j] * corr[i][j];
            }
        }
    }
    // pairs measured over different windows may add up to an impossible variance
    v.max(0.1 * own).sqrt()
}

/// Scaled to one unit of risk; `None` when it holds nothing.
pub fn unit(a: &Risk, corr: &Matrix) -> Option<Risk> {
    let r = risk_of(a, corr);
    (r > 1e-9).then(|| a.map(|x| x / r))
}

/// Sum of the parts, each of one unit of risk, brought back to one unit.
pub fn blend(parts: &[Option<Risk>], corr: &Matrix) -> Option<Risk> {
    let mut s = [0.0; N];
    for p in parts.iter().flatten() {
        for i in 0..N {
            s[i] += p[i];
        }
    }
    unit(&s, corr)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    /// held because it is paid: shares and gold
    Paid,
    /// price trend over 1, 3 and 12 months
    Price,
    /// trend of the economy, five themes
    Economic,
}
pub const SOURCES: [Source; 3] = [Source::Paid, Source::Price, Source::Economic];

/// One question asked of one class of markets, for example "is the country's inflation rising?", and every market's answer.
pub struct Question {
    pub source: Source,
    pub class: Class,
    pub name: &'static str,
    /// the answers are compared with each other (standardised ranks) instead of with zero
    pub ranked: bool,
    /// + is good for the market
    pub answers: Vec<(usize, f64)>,
}

pub struct Plan {
    pub coins: bool,
    /// signals moved by this many months (for the placebo): the votes of another time on today's markets
    pub shift: usize,
}
pub const AS_REGISTERED: Plan = Plan { coins: false, shift: 0 };

fn sgn(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Standardised ranks; nothing for fewer than three.
fn ranks(v: &[(usize, f64)]) -> Vec<(usize, f64)> {
    let n = v.len();
    if n < 3 {
        return vec![];
    }
    let mut o = v.to_vec();
    o.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mean = (n - 1) as f64 / 2.0;
    let sd = ((0..n).map(|k| (k as f64 - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
    o.iter().enumerate().map(|(k, x)| (x.0, (k as f64 - mean) / sd)).collect()
}

/// + where a rise is good news: shares, currencies, commodities (Brooks et al. 2023, exhibit 1).
/// Trade is measured by the currency itself, so that its sign is the opposite of the paper's "depreciation".
fn sign(th: Theme, class: Class) -> f64 {
    use Theme::*;
    match (class, th) {
        (Shares, Growth | Risk) => 1.0,
        (Shares, Inflation | Trade | Policy) => -1.0,
        (Currency, _) => 1.0,
        (_, Growth | Inflation | Risk) => 1.0,
        (_, Trade | Policy) => -1.0,
    }
}

fn theme_name(th: Theme, against: bool) -> &'static str {
    use Theme::*;
    match (th, against) {
        (Growth, false) => "growth",
        (Inflation, false) => "inflation",
        (Trade, false) => "trade",
        (Policy, false) => "policy",
        (Risk, false) => "risk",
        (Growth, true) => "growth, against the others",
        (Inflation, true) => "inflation, against the others",
        (Trade, true) => "trade, against the others",
        (Policy, true) => "policy, against the others",
        (Risk, true) => "risk, against the others",
    }
}

impl World {
    /// Every question at the end of `ends[e]`. `usual`: a country's average one-year share return so far.
    fn ask(&self, e: usize, usual: &dyn Fn(usize) -> Option<f64>) -> Vec<Question> {
        let mut out = vec![];
        let mut add = |source, class, name, ranked, answers: Vec<(usize, f64)>| {
            if !answers.is_empty() {
                out.push(Question { source, class, name, ranked, answers });
            }
        };
        let class = |c: Class| (0..N).filter(move |&i| MARKETS[i].class == c);
        let (mo, t) = self.ends[e];
        add(Source::Paid, Shares, "shares are paid", false, class(Shares).map(|i| (i, 1.0)).collect());
        add(Source::Paid, Commodity, "gold keeps its value", false, vec![(GOLD, 1.0)]);
        for (h, name) in [(1, "1 month"), (3, "3 months"), (12, "12 months")] {
            if e >= h {
                let u = self.ends[e - h].1;
                for c in [Shares, Currency, Commodity, Coin] {
                    add(Source::Price, c, name, false, class(c).filter(|&i| self.px[i][u].is_finite()).map(|i| (i, sgn(self.px[i][t] - self.px[i][u]))).collect());
                }
            }
        }
        for th in THEMES {
            let g = |c: usize, euro: bool| self.eco.change(th, c, mo, euro);
            // shares: the country's own news; the one-year return of shares counts against its usual size
            let own: Vec<(usize, f64)> = class(Shares).filter_map(|i| Some((i, sign(th, Shares) * g(MARKETS[i].country, false)?))).collect();
            let zero = |i: usize| if th == Theme::Risk { usual(MARKETS[i].country) } else { Some(0.0) };
            add(Source::Economic, Shares, theme_name(th, false), false, own.iter().filter_map(|&(i, x)| Some((i, sgn(x - zero(i)?)))).collect());
            add(Source::Economic, Shares, theme_name(th, true), true, own);
            // currencies: the country's news against America's
            let Some(us) = g(0, false) else { continue };
            let own: Vec<(usize, f64)> = class(Currency).filter_map(|i| Some((i, sign(th, Currency) * (g(MARKETS[i].country, MARKETS[i].name == "EURUSD")? - us)))).collect();
            add(Source::Economic, Currency, theme_name(th, false), false, own.iter().map(|&(i, x)| (i, sgn(x))).collect());
            add(Source::Economic, Currency, theme_name(th, true), true, own);
            // commodities: the news of the countries that use them, by size; trade is the dollar in which they are priced
            let of = |f: &dyn Fn(usize) -> Option<f64>| {
                let v: Vec<(f64, f64)> = (0..COUNTRIES.len()).filter_map(|c| Some((GDP_2000[c], f(c)?))).collect();
                (!v.is_empty()).then(|| v.iter().map(|x| x.0 * x.1).sum::<f64>() / v.iter().map(|x| x.0).sum::<f64>())
            };
            let news = match th {
                Theme::Trade => Some(us),
                Theme::Risk => of(&|c| Some(g(c, false)? - usual(c)?)),
                _ => of(&|c| g(c, false)),
            };
            // growth and risk move oil; for gold and silver the sources disagree on their sign, so they get no such vote
            if let Some(x) = news {
                add(Source::Economic, Commodity, theme_name(th, false), false, class(Commodity).filter(|&i| i == OIL || !matches!(th, Theme::Growth | Theme::Risk)).map(|i| (i, sign(th, Commodity) * sgn(x))).collect());
            }
        }
        out
    }

    /// Markets with a volatility and a year of correlations at the end of `ends[e]`.
    pub fn open(&self, e: usize, plan: &Plan) -> [bool; N] {
        let t = self.ends[e].1;
        std::array::from_fn(|i| self.vol[i][t] > 0.0 && self.corr[e][i][i].is_finite() && (plan.coins || MARKETS[i].class != Coin))
    }

    /// What one question asks for, in one unit of risk.
    pub fn answer(&self, q: &Question, e: usize, open: &[bool; N]) -> Option<Risk> {
        let v: Vec<(usize, f64)> = q.answers.iter().copied().filter(|x| open[x.0]).collect();
        let mut a = [0.0; N];
        for (i, x) in if q.ranked { ranks(&v) } else { v } {
            a[i] = x;
        }
        unit(&a, &self.corr[e])
    }

    /// The position asked for by each source at the end of `ends[e]`, one unit of risk each: its questions at equal risk inside a class
    /// of markets, then the classes at equal risk.
    pub fn sources(&self, e: usize, plan: &Plan) -> [Option<Risk>; 3] {
        let open = self.open(e, plan);
        let n = self.ends.len();
        SOURCES.map(|s| {
            let from = if s == Source::Paid { e } else { (e + n - plan.shift) % n };
            let by_class = [Shares, Currency, Commodity, Coin].map(|c| {
                let parts: Vec<Option<Risk>> = self.asked[from].iter().filter(|q| q.source == s && q.class == c).map(|q| self.answer(q, e, &open)).collect();
                blend(&parts, &self.corr[e])
            });
            blend(&by_class, &self.corr[e])
        })
    }
}

/// One day of a book whose expected volatility is one unit.
#[derive(Clone, Copy, Debug, Default)]
pub struct Day {
    pub date: NaiveDate,
    /// after costs
    pub net: f64,
    pub cost: f64,
    /// dividends paid on shorts, and financing in the variants
    pub carry: f64,
    /// sum of the positions per unit of risk
    pub gross: f64,
    /// cost of closing the whole book and opening it again
    pub turn: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Financing {
    /// swap-free account: the price change is the result; a short pays dividends
    Free,
    /// what a future or a fair swap would add
    Fair,
    /// fair, plus this much a year against every position
    Dealer(f64),
}

pub struct Costs {
    /// multiplies the cost of `MARKETS`
    pub times: f64,
    pub financing: Financing,
}
pub const COSTS: Costs = Costs { times: 1.0, financing: Financing::Free };

/// Trades a market only when its position is this far from the wanted one.
pub const BAND: f64 = 0.2;

/// Runs the monthly positions `want[e]` (units of risk, known at the close of `ends[e]`) day by day: divided by the volatility of each
/// market, traded one full day after they are known, only when 20% away. `each` sees every trade (day, market, new, old).
pub fn run(w: &World, want: &[Option<Risk>], c: &Costs, mut each: impl FnMut(usize, usize, f64, f64)) -> Vec<Day> {
    let Some(first) = want.iter().position(|x| x.is_some()) else { return vec![] };
    let start = w.ends[first].1 + 2;
    let mut held = [0.0f64; N];
    let mut out = vec![];
    // the month whose positions are known at the close of day t
    let mut e = first;
    for t in start..w.days.len() {
        // traded at yesterday's close with what was known the evening before
        let known = t - 2;
        while e + 1 < w.ends.len() && w.ends[e + 1].1 <= known {
            e += 1;
        }
        let mut cost = 0.0;
        if let Some(a) = &want[e] {
            for i in 0..N {
                let target = if a[i] == 0.0 { 0.0 } else { a[i] / w.vol[i][known] };
                if (target - held[i]).abs() > BAND * target.abs().max(held[i].abs()) {
                    cost += (target - held[i]).abs() * MARKETS[i].cost * c.times;
                    each(t - 1, i, target, held[i]);
                    held[i] = target;
                }
            }
        }
        let (mut r, mut carry, mut gross, mut turn) = (0.0, 0.0, 0.0, 0.0);
        let mo = month(w.days[t]);
        for i in (0..N).filter(|&i| held[i] != 0.0) {
            r += held[i] * w.ret[i][t];
            gross += held[i].abs();
            turn += 2.0 * held[i].abs() * MARKETS[i].cost * c.times;
            let k = &MARKETS[i];
            let fair = match k.class {
                Shares => k.dividend - w.eco.short_rate(k.country, mo) / 100.0,
                Currency => (w.eco.short_rate(k.country, mo) - w.eco.short_rate(0, mo)) / 100.0,
                _ => -w.eco.short_rate(0, mo) / 100.0,
            };
            carry += match c.financing {
                Financing::Free => -(-held[i]).max(0.0) * k.dividend,
                Financing::Fair => held[i] * fair,
                Financing::Dealer(x) => held[i] * fair - held[i].abs() * x,
            } / 260.0;
        }
        out.push(Day { date: w.days[t], net: r + carry - cost, cost, carry, gross, turn });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_trend::Rng;

    fn weekdays(n: usize) -> Vec<NaiveDate> {
        day(1971, 1, 4).iter_days().filter(|d| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun)).take(n).collect()
    }
    fn normal(r: &mut Rng) -> f64 {
        (0..12).map(|_| r.below(1 << 30) as f64 / (1u64 << 30) as f64).sum::<f64>() - 6.0
    }

    #[test]
    fn slow_and_quick_volatility() {
        // 100 calm days, then 100 days twice as wide
        let r: Vec<f64> = std::iter::once(f64::NAN).chain((0..200).map(|k| if k % 2 == 0 { 1.0 } else { -1.0 } * if k < 100 { 0.01 } else { 0.02 })).collect();
        let (quick, slow) = (riskmetrics(&r), since_first(&r));
        assert!(slow[59].is_nan() && quick[59].is_nan() && (slow[60] - 0.01).abs() < 1e-12 && (quick[60] - 0.01).abs() < 1e-12);
        // the quick one has followed, the slow one is the average of both halves
        assert!((quick[200] - 0.02).abs() < 1e-4 && (slow[200] - (2.5e-4f64).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn splice_joins_by_returns() {
        let s = |v: &[(u32, f64)]| v.iter().map(|x| (day(2020, 1, x.0), x.1)).collect::<BTreeMap<_, _>>();
        let (a, b) = (s(&[(1, 10.0), (2, 11.0), (3, 12.0)]), s(&[(2, 100.0), (3, 110.0), (6, 121.0)]));
        let j = splice(&[(&a, day(2020, 1, 2)), (&b, NaiveDate::MAX)]);
        assert_eq!(j.keys().map(|d| d.day()).collect::<Vec<_>>(), [1, 2, 3, 6]);
        assert!((j[&day(2020, 1, 3)] / 11.0 - 1.1).abs() < 1e-12 && (j[&day(2020, 1, 6)] / j[&day(2020, 1, 3)] - 1.1).abs() < 1e-12);
    }

    #[test]
    fn publication_dates() {
        let mut eco = Economy::default();
        let mo = |y: usize, m: usize| 12 * y + m - 1;
        // growth of the year's four quarters 1, 2, 3, 4, a year later 11, 12, 13, 14
        for (y, k) in [(2000, 0.0), (2001, 10.0)] {
            for q in 1..=4 {
                eco.gdp.0.insert(mo(y, 3 * q), vec![Some(q as f64 * q as f64 + k * q as f64)]);
            }
        }
        // the first quarter of 2001 counts from the end of June, not before
        assert_eq!(eco.change(Theme::Growth, 0, mo(2001, 5), false), None);
        assert_eq!(eco.change(Theme::Growth, 0, mo(2001, 6), false), Some(10.0));
        assert_eq!(eco.change(Theme::Growth, 0, mo(2001, 8), false), Some(10.0));
        assert_eq!(eco.change(Theme::Growth, 0, mo(2001, 9), false), Some(20.0));
        assert_eq!(eco.change(Theme::Growth, 0, mo(2002, 3), false), Some(40.0));
        for m in 0..24 {
            eco.cpi.0.insert(mo(2000, 1) + m, vec![Some((m * m) as f64)]);
        }
        // at the end of March 2001 the last known month is January 2001 (m = 12)
        assert_eq!(eco.change(Theme::Inflation, 0, mo(2001, 3), false), Some(144.0));
        eco.y2.0.insert(mo(2001, 1), vec![Some(5.0)]);
        eco.rate3m.0.insert(mo(2001, 1), vec![Some(5.5)]);
        eco.rate3m.0.insert(mo(2000, 1), vec![Some(4.0)]);
        // no two-year yield a year before: the short rate stands in
        assert_eq!(eco.change(Theme::Policy, 0, mo(2001, 1), false), Some(1.5));
        eco.y2.0.insert(mo(2000, 1), vec![Some(6.0)]);
        assert_eq!(eco.change(Theme::Policy, 0, mo(2001, 1), false), Some(-1.0));
    }

    #[test]
    fn units_of_risk() {
        let mut corr = [[0.0; N]; N];
        (0..N).for_each(|i| corr[i][i] = 1.0);
        (corr[0][1], corr[1][0]) = (1.0, 1.0);
        let mut a = [0.0; N];
        (a[0], a[1]) = (1.0, 1.0);
        // twice the same market is one market
        assert!((unit(&a, &corr).unwrap()[0] - 0.5).abs() < 1e-12);
        let mut b = [0.0; N];
        b[6] = 3.0;
        let s = blend(&[unit(&a, &corr), unit(&b, &corr), None], &corr).unwrap();
        assert!((risk_of(&s, &corr) - 1.0).abs() < 1e-12 && (s[6] - 0.5f64.sqrt()).abs() < 1e-12 && (s[0] - 0.5f64.sqrt() / 2.0).abs() < 1e-12);
        assert!(blend(&[None, None], &corr).is_none());
        let r = ranks(&[(4, 0.3), (2, -1.0), (9, 5.0)]);
        assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), [2, 4, 9]);
        assert!((r[0].1 + r[2].1).abs() < 1e-12 && r[1].1 == 0.0 && ranks(&[(1, 1.0), (2, 2.0)]).is_empty());
    }

    #[test]
    fn the_book_waits_a_full_day_and_reaches_its_risk() {
        let mut rng = Rng(3);
        let n = 3000;
        let days = weekdays(n);
        let px: Vec<Vec<f64>> = (0..N).map(|i| {
            let mut p = 100.0;
            (0..n).map(|_| { p *= 1.0 + 0.01 * (1.0 + i as f64 / 10.0) * normal(&mut rng); p }).collect()
        }).collect();
        let w = World::from_prices(days, px, Economy::default());
        let want: Vec<Option<Risk>> = (0..w.ends.len()).map(|e| (w.ends[e].1 > 800).then(|| w.sources(e, &AS_REGISTERED)[1]).flatten()).collect();
        let mut trades = vec![];
        let v = run(&w, &want, &Costs { times: 0.0, financing: Financing::Free }, |t, i, new, old| trades.push((t, i, new, old)));
        let sd = (v.iter().map(|d| d.net * d.net).sum::<f64>() / v.len() as f64).sqrt();
        assert!((sd - 1.0).abs() < 0.12, "{sd}");
        // the first positions: known at the close of a month's last day, traded at the next close, first result the day after that
        let first = w.ends.iter().find(|e| e.1 > 800).unwrap().1;
        assert_eq!((trades[0].0, v[0].date), (first + 1, w.days[first + 2]));
        // the result of a day does not move when tomorrow's price does
        let mut px = w.px.clone();
        for p in &mut px {
            p[2000] *= 1.5;
        }
        let x = World::from_prices(w.days.clone(), px, Economy::default());
        let want: Vec<Option<Risk>> = (0..x.ends.len()).map(|e| (x.ends[e].1 > 800).then(|| x.sources(e, &AS_REGISTERED)[1]).flatten()).collect();
        let y = run(&x, &want, &Costs { times: 0.0, financing: Financing::Free }, |_, _, _, _| {});
        let k = v.iter().position(|d| d.date == w.days[2000]).unwrap();
        assert!(v[..k].iter().zip(&y[..k]).all(|(a, b)| a.net == b.net) && v[k].net != y[k].net);
        // and the positions of day 2001 are still those decided before the price moved
        let (a, b) = (v[k + 1], y[k + 1]);
        assert_eq!(a.gross, b.gross);
    }
}
