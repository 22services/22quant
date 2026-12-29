//! Addendum AZ, part 1: what each of FTMO's instruments costs, against how much it moves.
//! Input: `data/ftmo/instruments.csv`, FTMO's public table of 29 December 2026 and the spreads its page showed that morning.

use anyhow::{Context, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

/// "When you close a trade and the profit currency of the instrument differs from your account currency, a currency conversion
/// adjustment of 0.7% is applied to the realised result: it reduces a profit and increases a loss" (FTMO, page of 21 December 2026).
pub const CONVERSION: f64 = 0.007;
/// Average size of a normal move, in standard deviations.
const USUAL: f64 = 0.797_884_560_802_865_4;
/// Nights charged for a position held from Monday to Friday: Wednesday counts for three.
pub const NIGHTS: f64 = 6.0;

/// One line of FTMO's table.
#[derive(Clone, Debug)]
pub struct Listed {
    pub code: String,
    pub yahoo: String,
    pub class: String,
    pub digits: i32,
    pub long: f64,
    pub short: f64,
    pub percentage: bool,
    pub commission: f64,
    pub flat: bool,
    pub price: f64,
    pub spread: Option<f64>,
    pub pause: Option<f64>,
}

pub fn listed(file: &Path) -> Result<Vec<Listed>> {
    let mut out = vec![];
    for l in std::fs::read_to_string(file).with_context(|| format!("{}", file.display()))?.lines().skip(1) {
        let f: Vec<&str> = l.split(',').collect();
        anyhow::ensure!(f.len() == 13, "{l}");
        let n = |k: usize| f[k].parse::<f64>().with_context(|| l.to_string());
        out.push(Listed {
            code: f[0].into(),
            yahoo: f[1].into(),
            class: f[2].into(),
            digits: f[3].parse()?,
            long: n(4)?,
            short: n(5)?,
            percentage: f[6] == "percentage",
            commission: n(7)?,
            flat: f[8] == "flat_USD",
            price: n(9)?,
            spread: f[10].parse().ok(),
            pause: f[12].parse().ok(),
        });
    }
    Ok(out)
}

/// What an instrument costs. Shares of the value traded, except `day`-relative numbers.
#[derive(Clone, Debug)]
pub struct Cost {
    /// in and out: spread and commission; none when the page showed no spread
    pub trade: Option<f64>,
    /// usual move of a day, of a year
    pub day: f64,
    pub year: f64,
    /// what a night brings to a buyer, to a seller
    pub long: f64,
    pub short: f64,
    /// the firm's own part, a year of 365 nights
    pub margin: f64,
    /// the result is not in dollars
    pub converted: bool,
    /// longest pause of the market inside the week, hours
    pub pause: Option<f64>,
}

impl Cost {
    /// `closes`: the last 251 of the market; `dollars`: value of 1 unit of the first currency of a pair.
    pub fn new(l: &Listed, closes: &[f64], dollars: f64) -> Cost {
        let r: Vec<f64> = closes.windows(2).map(|w| (w[1] / w[0]).ln()).collect();
        let day = (r.iter().map(|x| x * x).sum::<f64>() / r.len() as f64).sqrt();
        let price = if l.price > 0.0 { l.price } else { closes[closes.len() - 1] };
        let night = |x: f64| if l.percentage { x / 100.0 / 365.0 } else { x * 0.1f64.powi(l.digits) / price };
        // five dollars per lot of 100,000 of the first currency; percentages are of the value, in and out together
        let commission = if l.flat { l.commission / (100_000.0 * dollars) } else { l.commission / 100.0 };
        let coin = l.class.starts_with("Crypto");
        Cost {
            trade: l.spread.map(|s| s / price + commission),
            day,
            year: day * if coin { 365.0f64 } else { 252.0 }.sqrt(),
            long: night(l.long),
            short: night(l.short),
            margin: -(night(l.long) + night(l.short)) / 2.0 * 365.0,
            converted: !in_dollars(&l.code),
            pause: l.pause,
        }
    }
    /// FTMO's currency conversion, as a share of the usual move of the trade.
    fn conversion(&self) -> f64 {
        if self.converted { CONVERSION * USUAL } else { 0.0 }
    }
    /// What one trade a day takes off a Sharpe ratio.
    pub fn daily(&self) -> Option<f64> {
        self.trade.map(|t| (t / self.day + self.conversion()) * 252f64.sqrt())
    }
    /// What holding from Monday to Friday with the overnight fee takes off a Sharpe ratio, every week of the year.
    pub fn week_with_nights(&self) -> Option<f64> {
        self.trade.map(|t| ((t + NIGHTS * self.margin / 365.0) / (self.day * 5f64.sqrt()) + self.conversion()) * 52f64.sqrt())
    }
    /// The same week, out before each evening's pause and in after it.
    pub fn week_without(&self) -> Option<f64> {
        self.trade.map(|t| (5.0 * t / (self.day * 5f64.sqrt()) + self.conversion() * 5f64.sqrt()) * 52f64.sqrt())
    }
    /// Flat before every pause of more than two hours: may it be held from one day to the next?
    pub fn overnight(&self) -> Option<bool> {
        self.pause.map(|p| p <= 2.0)
    }
}

/// Is the result of a trade in dollars?
pub fn in_dollars(code: &str) -> bool {
    let others = ["GER40", "FRA40", "EU50", "SPN35", "N25", "UK100", "JP225", "AUS200", "HK50"];
    match code.len() == 6 && code.bytes().all(|b| b.is_ascii_uppercase()) {
        true => code.ends_with("USD"),
        false => !others.iter().any(|o| code.starts_with(o)),
    }
}

/// Dollars for one unit of the first currency of a pair; 1 for everything that is not a pair of currencies.
fn first_currency(code: &str, price: &BTreeMap<String, f64>) -> Result<f64> {
    if code.len() != 6 || code.starts_with("USD") {
        return Ok(1.0);
    }
    price.get(&format!("{}USD", &code[..3])).copied().with_context(|| format!("no price of {} in dollars", &code[..3]))
}

/// Every instrument of the table with its cost; prices of Yahoo for the size of a usual day.
pub async fn all(table: &Path) -> Result<Vec<(Listed, Cost)>> {
    let l = listed(table)?;
    let closes: Vec<Result<Vec<f64>>> = futures::stream::iter(l.iter().map(|x| {
        let s = x.yahoo.clone();
        async move {
            let v = crate::macro_fetch::yahoo(&s).await.with_context(|| s.clone())?;
            Ok(v[v.len().saturating_sub(251)..].iter().map(|x| x.1).collect())
        }
    }))
    .buffered(8)
    .collect()
    .await;
    let mut out = vec![];
    let mut price = BTreeMap::new();
    let closes = closes.into_iter().collect::<Result<Vec<_>>>()?;
    let (l, closes): (Vec<Listed>, Vec<Vec<f64>>) = l.into_iter().zip(closes).filter(|(x, c)| c.len() == 251 || { println!("left out, no daily prices: {}", x.code); false }).unzip();
    for (x, c) in l.iter().zip(&closes) {
        price.insert(x.code.clone(), if x.price > 0.0 { x.price } else { c[c.len() - 1] });
    }
    for (x, c) in l.into_iter().zip(closes) {
        let d = if x.class == "Forex" { first_currency(&x.code, &price)? } else { 1.0 };
        let k = Cost::new(&x, &c, d);
        out.push((x, k));
    }
    Ok(out)
}

fn say(x: Option<f64>, wide: usize, digits: usize) -> String {
    x.map_or_else(|| format!("{:>wide$}", "?"), |v| format!("{v:>wide$.digits$}"))
}

/// `q22 ftmo-costs`
pub async fn run(table: &Path, out: &Path) -> Result<()> {
    let mut v = all(table).await?;
    // the cheapest way that the account allows to hold a week
    let best = |c: &Cost| match c.overnight() {
        Some(true) => c.week_with_nights().zip(c.week_without()).map(|(a, b)| a.min(b)),
        _ => c.week_without(),
    };
    v.sort_by(|a, b| best(&a.1).unwrap_or(99.0).total_cmp(&best(&b.1).unwrap_or(99.0)));
    println!("Addendum AZ, part 1: what FTMO's instruments cost, account in dollars. Fees of FTMO's public table and the spreads its page showed on the morning of 29 December 2026;");
    println!("usual day = last 250 days (Yahoo). \"Sharpe\" = what the cost takes off the Sharpe ratio of a position held at all times. Cheapest to hold first.\n");
    println!("{:<12} {:<10} {:>8} {:>8} {:>8} | {:>8} {:>8} {:>8} | {:>9} {:>9} {:>9} | {:>7} {}", "", "", "usual", "a trade", "share of", "a night:", "", "firm's", "one trade", "Mon-Fri", "out each", "pause", "overnight on");
    println!("{:<12} {:<10} {:>8} {:>8} {:>8} | {:>8} {:>8} {:>8} | {:>9} {:>9} {:>9} | {:>7} {}", "instrument", "class", "day, bp", "bp", "a day", "buyer bp", "seller", "% a year", "a day", "with fee", "evening", "hours", "Instant");
    let mut rows: Vec<Value> = vec![];
    for (l, c) in &v {
        let class = l.class.trim_end_matches(" CFD");
        let class = if class == "Cash" { if l.code.ends_with(".cash") { "Index/oil" } else { "Farm" } } else { class };
        println!(
            "{:<12} {class:<10} {:>8.0} {} {} | {:>+8.2} {:>+8.2} {:>8.1} | {} {} {} | {} {}",
            l.code.trim_end_matches(".cash").trim_end_matches(".c"),
            1e4 * c.day,
            say(c.trade.map(|t| 1e4 * t), 8, 2),
            say(c.trade.map(|t| 100.0 * t / c.day), 7, 1) + "%",
            1e4 * c.long,
            1e4 * c.short,
            100.0 * c.margin,
            say(c.daily(), 9, 2),
            say(c.week_with_nights(), 9, 2),
            say(c.week_without(), 9, 2),
            say(c.pause, 7, 2),
            match c.overnight() {
                Some(true) => "yes",
                Some(false) => "NO",
                None => "?",
            }
        );
        rows.push(json!({"code": l.code, "class": l.class, "usual_day_bp": 1e4 * c.day, "usual_year": c.year, "trade_bp": c.trade.map(|t| 1e4 * t), "night_buyer_bp": 1e4 * c.long, "night_seller_bp": 1e4 * c.short,
            "margin_a_year": c.margin, "converted": c.converted, "sharpe_one_trade_a_day": c.daily(), "sharpe_week_with_nights": c.week_with_nights(), "sharpe_week_out_each_evening": c.week_without(), "pause_hours": c.pause}));
    }
    println!("\n? = the page showed no spread that morning. Converted at 0.7% of each result (included): every instrument that is not priced in dollars.");
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(out, serde_json::to_string_pretty(&rows)?)?;
    println!("✓ {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_by_hand() {
        let l = |code: &str, class: &str, digits, long, short, percentage, commission, flat, price, spread| Listed { code: code.into(), yahoo: String::new(), class: class.into(), digits, long, short, percentage, commission, flat, price, spread: Some(spread), pause: Some(1.25) };
        // days of +1% and -1%
        let c: Vec<f64> = (0..251).map(|k| if k % 2 == 0 { 100.0 } else { 100.0 * 0.01f64.exp() }).collect();
        // euro at 1.25: 1 point of spread, 5 $ a lot of 125,000 $; a night -8 and +2 points
        let e = Cost::new(&l("EURUSD", "Forex", 5, -8.0, 2.0, false, 5.0, true, 1.25, 0.00001), &c, 1.25);
        assert!((e.day - 0.01).abs() < 1e-12 && !e.converted);
        assert!((e.trade.unwrap() - (0.00001 / 1.25 + 5.0 / 125_000.0)).abs() < 1e-15);
        assert!((e.long + 0.00008 / 1.25).abs() < 1e-15 && (e.margin - 3.0 * 0.00001 / 1.25 * 365.0).abs() < 1e-12);
        // one trade a day, out each evening for five days: the same thing
        assert!((e.daily().unwrap() - e.week_without().unwrap() * (252f64 / 260.0).sqrt()).abs() < 1e-12);
        // a coin: 0.065% in and out together, 30% a year on either side
        let b = Cost::new(&l("BTCUSD", "Crypto CFD", 2, -30.0, -30.0, true, 0.065, false, 50_000.0, 5.0), &c, 1.0);
        assert!((b.trade.unwrap() - (0.0001 + 0.00065)).abs() < 1e-15 && (b.margin - 0.3).abs() < 1e-12);
        // an index in yen pays 0.7% of its usual result besides
        let j = Cost::new(&l("JP225.cash", "Cash CFD", 2, 0.0, 0.0, false, 0.0, false, 50_000.0, 5.0), &c, 1.0);
        assert!(j.converted && (j.daily().unwrap() - (0.01 + 0.007 * USUAL) * 252f64.sqrt()).abs() < 1e-12);
        assert!(in_dollars("US500.cash") && in_dollars("XAUUSD") && !in_dollars("USDJPY") && !in_dollars("GER40.cash") && in_dollars("COCOA.c"));
    }
}
