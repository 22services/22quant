//! Addendum Z: funding carry between two exchanges — long BTC spot on Bitfinex, short the Deribit
//! perpetual (research/PREREGISTRATION.md). Market-neutral; paid by leveraged longs.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate};
use serde_json::{json, Value};

use crate::crypto_arb::{Ex, Series, SLIP};

/// Deribit standard-tier taker fee on perpetuals, bp.
const PERP_FEE: f64 = 3.5;
/// Capital per 1 of notional: the spot in full plus 20% margin for the short.
pub const CAPITAL: f64 = 1.2;

pub struct Inputs<'a> {
    /// hour end (unix s) → funding paid by longs over that hour (fraction)
    pub funding: &'a BTreeMap<i64, f64>,
    /// hour end → perpetual price
    pub perp: &'a BTreeMap<i64, f64>,
    pub spot: &'a Series,
    /// annual T-bill yield (fraction) by date
    pub bill: &'a BTreeMap<NaiveDate, f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum When {
    Always,
    /// trailing 7-day funding (annualised) above the T-bill yield
    AboveBill,
    /// break-even entry: above the T-bill plus all costs spread over 30 days; out below the T-bill
    BreakEven,
}

#[derive(Clone, Copy, Debug)]
pub struct Day {
    pub date: NaiveDate,
    pub on: bool,
    /// on capital, in excess of T-bills (idle capital earns the T-bill, so 0 when off)
    pub excess: f64,
    pub funding: f64,
    pub basis: f64,
    pub cost: f64,
    pub bill: f64,
}

/// One-side cost (spot + perp, taker, slippage) as a fraction.
pub fn side_cost(ts: i64) -> f64 {
    (Ex::Bitfinex.fee(ts) + PERP_FEE + 2.0 * SLIP) / 1e4
}

/// Spot price at time `t`: last trade within the previous 30 minutes.
fn spot_at(s: &Series, t: i64) -> Option<f64> {
    let i = s.ts.partition_point(|x| *x < t);
    (i > 0 && t - s.ts[i - 1] <= 1800).then(|| s.c[i - 1])
}

pub fn run(x: &Inputs, when: When) -> Vec<Day> {
    let hours: Vec<i64> = x.funding.keys().copied().collect();
    let (Some(&first), Some(&last)) = (hours.first(), hours.last()) else { return vec![] };
    let mut out = vec![];
    let mut on = false;
    let mut t = first.div_euclid(86_400) * 86_400 + 8 * 86_400;
    while t + 86_400 <= last {
        let date = DateTime::from_timestamp(t, 0).unwrap().date_naive();
        let bill = x.bill.range(..=date).next_back().map_or(0.0, |v| *v.1);
        let week: Vec<f64> = x.funding.range(t - 7 * 86_400 + 1..=t).map(|v| *v.1).collect();
        let f7 = if week.len() >= 120 { week.iter().sum::<f64>() / week.len() as f64 * 24.0 * 365.0 } else { f64::NAN };
        let want = match when {
            When::Always => true,
            When::AboveBill => f7 > bill,
            When::BreakEven => f7 > if on { bill } else { bill + 2.0 * side_cost(t) * 365.0 / 30.0 },
        };
        let e = t + 86_400;
        let px = (spot_at(x.spot, t), x.perp.get(&t), spot_at(x.spot, e), x.perp.get(&e));
        let mut d = Day { date, on: false, excess: 0.0, funding: 0.0, basis: 0.0, cost: 0.0, bill };
        if let (Some(s0), Some(p0), Some(s1), Some(p1)) = px {
            d.cost = if want != on { side_cost(t) } else { 0.0 };
            on = want;
            if on {
                d.on = true;
                d.funding = x.funding.range(t + 1..=e).map(|v| v.1).sum();
                d.basis = ((s1 - s0) - (p1 - p0)) / s0;
                d.excess = (d.funding + d.basis - d.cost) / CAPITAL - bill / 365.0;
            } else {
                d.excess = -d.cost / CAPITAL;
            }
        }
        out.push(d);
        t = e;
    }
    out
}

pub fn stats(v: &[Day]) -> Value {
    let n = v.len() as f64;
    if n < 30.0 {
        return json!({"days": v.len()});
    }
    let ex: Vec<f64> = v.iter().map(|d| d.excess).collect();
    let m = ex.iter().sum::<f64>() / n;
    let sd = (ex.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let (mut eq, mut pk, mut dd) = (0.0f64, 0.0f64, 0.0f64);
    for e in &ex {
        eq += e;
        pk = pk.max(eq);
        dd = dd.min(eq - pk);
    }
    let on: Vec<&Day> = v.iter().filter(|d| d.on).collect();
    let y = 365.0 / n;
    json!({
        "days": v.len(), "share_on": on.len() as f64 / n,
        "excess_year": m * 365.0, "t": if sd > 0.0 { m / sd * n.sqrt() } else { 0.0 },
        "funding_year": on.iter().map(|d| d.funding).sum::<f64>() / on.len().max(1) as f64 * 365.0,
        "bill_year": v.iter().map(|d| d.bill).sum::<f64>() / n,
        "cost_year": v.iter().map(|d| d.cost).sum::<f64>() * y,
        "switches": v.iter().filter(|d| d.cost > 0.0).count(),
        "worst_day": ex.iter().copied().fold(f64::INFINITY, f64::min), "max_dd": dd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn always_on_earns_funding_minus_bill_and_one_entry() {
        let t0 = 1_600_000_000i64.div_euclid(86_400) * 86_400;
        let hours: Vec<i64> = (0..=40 * 24).map(|h| t0 + h * 3600).collect();
        let funding = hours.iter().map(|h| (*h, 1e-5)).collect();
        let perp = hours.iter().map(|h| (*h, 100.0)).collect();
        let spot = Series { ts: hours.iter().map(|h| h - 60).collect(), o: vec![100.0; hours.len()], c: vec![100.0; hours.len()], v: vec![1.0; hours.len()] };
        let bill = [(NaiveDate::from_ymd_opt(2020, 1, 1).unwrap(), 0.0365)].into_iter().collect();
        let x = Inputs { funding: &funding, perp: &perp, spot: &spot, bill: &bill };
        let d = run(&x, When::Always);
        // 24 × 1e-5 a day on 1.2 of capital, minus 0.01% of T-bill a day
        assert!((d[1].excess - (24e-5 / 1.2 - 1e-4)).abs() < 1e-12);
        assert!((d[0].cost - 25.5e-4).abs() < 1e-12 && d[1].cost == 0.0);
        // 8.76% a year of funding beats the T-bill but not T-bill + costs over 30 days (62% a year)
        assert!(run(&x, When::AboveBill)[1].on);
        assert!(run(&x, When::BreakEven).iter().all(|d| !d.on));
    }
}
