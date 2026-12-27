//! Addendum AI: what a small order really pays at 00:01 UTC, at once or by waiting, on the record of every trade.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Print {
    /// milliseconds since 00:00 UTC
    pub ms: u32,
    pub price: f64,
    /// the impatient side was the buyer
    pub buy: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fill {
    pub price: f64,
    pub fee: f64,
    pub ms: u32,
    /// filled while waiting, not by a market order
    pub waited: bool,
}

/// Bybit's fees for a waiting order and for a market order
pub const FEE_WAIT: f64 = 0.0002;
pub const FEE_TAKE: f64 = 0.00055;
const MINUTE: u32 = 60_000;
/// orders start one minute after midnight and stop waiting one hour later
pub const START: u32 = MINUTE;
pub const END: u32 = 61 * MINUTE;
/// a new price counts one second after it is decided
const DELAY: u32 = 1_000;
/// a market order looks five minutes ahead for a trade on its side
pub const LOOK: u32 = 5 * MINUTE;

impl Fill {
    /// Price obtained against `close`, signed (positive = lost), plus the fee.
    pub fn cost(&self, buy: bool, close: f64) -> f64 {
        (self.price / close - 1.0) * if buy { 1.0 } else { -1.0 } + self.fee
    }
}

/// The smallest gap between two prices seen.
pub fn tick(p: &[Print]) -> f64 {
    let mut v: Vec<f64> = p.iter().map(|x| x.price).collect();
    v.sort_by(|a, b| a.total_cmp(b));
    v.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 1e-9 * v[0]).fold(f64::INFINITY, f64::min)
}

/// A market order sent at `at`: the price of the next impatient trade on our side.
pub fn market(p: &[Print], buy: bool, close: f64, at: u32) -> Fill {
    let k = p.partition_point(|x| x.ms <= at);
    let last = if k > 0 { p[k - 1].price } else { close };
    match p[k..].iter().take_while(|x| x.ms <= at + LOOK).find(|x| x.buy == buy) {
        Some(x) => Fill { price: x.price, fee: FEE_TAKE, ms: x.ms, waited: false },
        None => Fill { price: last * (1.0 + if buy { 5e-4 } else { -5e-4 }), fee: FEE_TAKE, ms: at + LOOK, waited: false },
    }
}

/// An order waiting at the best price on our side, moved towards the market every minute, filled only when somebody
/// trades at a strictly worse price; a market order after one hour.
pub fn patient(p: &[Print], buy: bool, close: f64) -> Fill {
    let gap = tick(p);
    if !gap.is_finite() {
        return market(p, buy, close, END);
    }
    let s = if buy { 1.0 } else { -1.0 };
    // the best price on our side: where an impatient seller just sold (we buy), one tick under an impatient buyer
    let quote = |x: &Print| if x.buy == buy { x.price - s * gap } else { x.price };
    let k = p.partition_point(|x| x.ms < START);
    let mut last = if k > 0 { p[k - 1] } else { Print { ms: 0, price: close, buy } };
    let (mut old, mut now, mut valid): (Option<f64>, Option<f64>, u32) = (None, None, 0);
    let mut mark = START;
    for x in &p[k..] {
        while mark <= x.ms && mark < END {
            let q = quote(&last);
            if now.is_none_or(|w| s * (q - w) > 0.5 * gap) {
                old = if mark >= valid { now } else { old };
                now = Some(q);
                valid = mark + DELAY;
            }
            mark += MINUTE;
        }
        if x.ms >= END {
            break;
        }
        if let Some(w) = if x.ms >= valid { now } else { old } {
            if s * (w - x.price) > 0.5 * gap {
                return Fill { price: w, fee: FEE_WAIT, ms: x.ms, waited: true };
            }
        }
        last = *x;
    }
    market(p, buy, close, END)
}

/// Mean and its standard error when everything of one day is drawn together.
pub fn by_day(x: &[(usize, f64)]) -> (f64, f64) {
    let n = x.len() as f64;
    let m = x.iter().map(|x| x.1).sum::<f64>() / n;
    let mut d: std::collections::HashMap<usize, f64> = Default::default();
    x.iter().for_each(|(t, v)| *d.entry(*t).or_default() += v - m);
    let k = d.len() as f64;
    (m, (d.values().map(|v| v * v).sum::<f64>() * k / (k - 1.0)).sqrt() / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: &[(u32, f64, bool)]) -> Vec<Print> {
        v.iter().map(|&(s, price, buy)| Print { ms: s * 1000, price, buy }).collect()
    }

    #[test]
    fn market_takes_the_next_trade_on_its_side() {
        let x = p(&[(10, 100.0, true), (61, 99.0, false), (62, 101.0, true), (63, 102.0, true)]);
        assert_eq!(market(&x, true, 100.0, START).price, 101.0);
        assert_eq!(market(&x, false, 100.0, START).price, 99.0);
        // nobody on our side within five minutes: the last price and 0.05%
        let y = p(&[(10, 100.0, true), (61, 99.0, false), (400, 101.0, true)]);
        assert!((market(&y, true, 90.0, START).price - 100.05).abs() < 1e-9);
        assert!((market(&[], false, 100.0, START).price - 99.95).abs() < 1e-9);
        assert!((market(&x, true, 100.0, START).cost(true, 100.0) - 0.01055).abs() < 1e-12);
        assert!((market(&x, false, 100.0, START).cost(false, 100.0) - 0.01055).abs() < 1e-12);
    }

    #[test]
    fn a_waiting_order_needs_a_strictly_worse_price() {
        // an impatient seller at 100 sets the best bid; trades AT 100 do not fill us, a trade at 99 does
        let x = p(&[(50, 100.0, false), (70, 100.0, false), (80, 101.0, true), (90, 99.0, false), (95, 98.0, false)]);
        let f = patient(&x, true, 100.0);
        assert_eq!((f.price, f.ms, f.waited, f.fee), (100.0, 90_000, true, FEE_WAIT));
        // the seller's mirror image: last trade sold at 100, the best ask is one tick higher
        let f = patient(&x, false, 100.0);
        assert!(!f.waited || f.price == 101.0);
        // after an impatient buyer at 101 the best bid is one tick lower: 100
        let y = p(&[(50, 101.0, true), (70, 100.0, false), (90, 99.0, false)]);
        assert_eq!(patient(&y, true, 100.0), Fill { price: 100.0, fee: FEE_WAIT, ms: 90_000, waited: true });
    }

    #[test]
    fn it_follows_the_market_and_never_backs_off() {
        // the price walks away upwards; every minute the bid follows it, and is filled on the first step back
        let mut v = vec![(50, 100.0, false)];
        (1..10).for_each(|k| v.push((60 * k + 30, 100.0 + k as f64, false)));
        v.push((600 + 30, 107.0, false));
        let f = patient(&p(&v), true, 100.0);
        assert_eq!((f.price, f.ms), (109.0, 630_000));
        // a new price counts after one second: a dip in that second only meets the old order
        let z = p(&[(50, 100.0, false), (110, 105.0, false), (120, 104.0, false), (121, 104.0, false)]);
        assert_eq!(patient(&z, true, 100.0), Fill { price: 105.0, fee: FEE_WAIT, ms: 121_000, waited: true });
        // the best bid falls by a tick without trading through us: the order stays where it was
        let w = p(&[(50, 100.0, false), (70, 101.0, true), (110, 100.0, true), (200, 99.0, false)]);
        assert_eq!(patient(&w, true, 100.0).price, 100.0);
    }

    #[test]
    fn it_gives_up_after_an_hour() {
        let mut v = vec![(50, 100.0, false)];
        (1..=62).for_each(|k| v.push((60 * k + 59, 100.0 + k as f64, true)));
        let f = patient(&p(&v), true, 100.0);
        assert_eq!((f.waited, f.price, f.fee, f.ms), (false, 161.0, FEE_TAKE, 3_719_000));
        // no trade at all, or one single price: a market order at the end
        assert!(!patient(&[], true, 100.0).waited && !patient(&p(&[(70, 100.0, false)]), true, 100.0).waited);
    }

    #[test]
    fn errors_are_grouped_by_day() {
        // two days, each drawn twice: twice the draws, not twice the evidence
        let one = by_day(&[(1, 1.0), (2, 3.0)]);
        let two = by_day(&[(1, 1.0), (1, 1.0), (2, 3.0), (2, 3.0)]);
        assert_eq!(one, (2.0, 1.0));
        assert!((two.0 - 2.0).abs() < 1e-12 && (two.1 - 1.0).abs() < 1e-12);
    }
}
