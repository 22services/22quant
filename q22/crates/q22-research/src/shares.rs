//! Addendum AS: US shares always held, at constant risk, in an account that never closes; a hundred years of days.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use chrono::{Duration, NaiveDate};

use crate::contract_book::{riskmetrics, Plan};
use crate::crypto_trend::Day;

/// A day of the calendar. Without trading its returns are zero and its volatility is the last one known.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub date: NaiveDate,
    pub open: bool,
    /// return of the whole market, dividends included, and what is left of it above a T-bill
    pub total: f64,
    pub excess: f64,
    /// lowest price of the day against the last close; the close itself where no low is known
    pub low: f64,
    /// RiskMetrics volatility of a trading day, known at the close
    pub vol: f64,
    /// the market closed above its average of `AVERAGE` trading days (Addendum AT); unknown before
    pub up: Option<bool>,
}

/// Ten months of trading days (Faber 2007; Addendum K).
pub const AVERAGE: usize = 210;

/// Is each price above the average of the last `AVERAGE` ones, itself included?
pub fn above_average(c: &[f64]) -> Vec<Option<bool>> {
    (0..c.len()).map(|k| (k + 1 >= AVERAGE).then(|| c[k] > c[k + 1 - AVERAGE..=k].iter().sum::<f64>() / AVERAGE as f64)).collect()
}

/// `market`: `date,excess,rf` in % (Kenneth French's library). `range`: `date,low,close` of the S&P 500, days with a real low only.
pub fn load(market: &Path, range: &Path) -> Result<Vec<Row>> {
    let read = |p: &Path| std::fs::read_to_string(p).with_context(|| format!("{} (run `q22 fetch-shares`)", p.display()));
    let (mut lows, mut last) = (HashMap::new(), None::<f64>);
    for l in read(range)?.lines().skip(1) {
        let v: Vec<&str> = l.split(',').collect();
        let (d, low, close): (NaiveDate, f64, f64) = (v[0].parse()?, v[1].parse()?, v[2].parse()?);
        if let Some(c) = last {
            lows.insert(d, low / c - 1.0);
        }
        last = Some(close);
    }
    let mut days: Vec<(NaiveDate, f64, f64)> = vec![];
    for l in read(market)?.lines().skip(1) {
        let v: Vec<&str> = l.split(',').collect();
        let (e, rf): (f64, f64) = (v[1].parse()?, v[2].parse()?);
        days.push((v[0].parse()?, (e + rf) / 100.0, e / 100.0));
    }
    let mut c = 1.0;
    let index: Vec<f64> = days.iter().map(|d| { c *= 1.0 + d.1; c }).collect();
    let vol = riskmetrics(&index, &(1..=days.len() as u32).collect::<Vec<_>>());
    let up = above_average(&index);
    let mut out: Vec<Row> = Vec::with_capacity(days.len() * 3 / 2);
    for (k, &(date, total, excess)) in days.iter().enumerate() {
        while let Some(r) = out.last().copied().filter(|r| r.date + Duration::days(1) < date) {
            out.push(Row { date: r.date + Duration::days(1), open: false, total: 0.0, excess: 0.0, low: 0.0, ..r });
        }
        let low = lows.get(&date).copied().unwrap_or(0.0).min(total).min(0.0);
        out.push(Row { date, open: true, total, excess, low, vol: vol[k], up: up[k] });
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    /// `plan.sigma` ÷ volatility, at most `plan.cap`
    Risk,
    /// always the same share of the balance
    Fixed(f64),
    /// `Risk` while the market is above its average, nothing below it; starts when the average is known
    Above,
}

/// Always long; positions in units of the initial balance. `premium`: what a long pays a year above the T-bill. `credit`: a stopped day
/// costs exactly the stop; without it, the stop or the whole loss of the day, whichever is larger. Also counts the days stopped.
pub fn hold(rows: &[Row], size: Size, plan: &Plan, premium: f64, credit: bool) -> (Vec<Day>, u32) {
    let (mut q, mut setup, mut stops) = (0.0f64, 0.0, 0u32);
    let from = rows.iter().position(|r| r.vol > 0.0 && (size != Size::Above || r.up.is_some())).unwrap_or(rows.len());
    let mut out = Vec::with_capacity(rows.len() - from);
    for (k, r) in rows[from..].iter().enumerate() {
        let fund = q * premium / 365.0;
        let (mut gain, mut worst, mut cost) = (q * r.excess, q * r.low, 0.0);
        if -worst >= plan.stop {
            gain = if credit { -plan.stop } else { gain.min(-plan.stop) };
            cost = plan.stop_cost * q;
            worst = if credit { gain - cost } else { worst.min(gain - cost) };
            (q, stops) = (0.0, stops + 1);
        }
        q *= 1.0 + r.total;
        if r.open {
            let target = match size {
                Size::Risk => (plan.sigma / r.vol).min(plan.cap),
                Size::Fixed(x) => x,
                Size::Above => if r.up == Some(true) { (plan.sigma / r.vol).min(plan.cap) } else { 0.0 },
            };
            if (q == 0.0) != (target == 0.0) || (q - target).abs() > 0.2 * target {
                cost += plan.cost * (target - q).abs();
                q = target;
            }
        }
        if k == 0 {
            setup = cost;
            continue;
        }
        cost += std::mem::take(&mut setup);
        out.push(Day { date: r.date, net: gain - fund - cost, worst: worst - fund, drop: fund - worst, gross: q, coins: 1, fund, cost });
    }
    (out, stops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract_book::PLAN;

    fn row(day: i64, open: bool, total: f64, low: f64) -> Row {
        Row { date: NaiveDate::from_ymd_opt(2000, 1, 1).unwrap() + Duration::days(day), open, total, excess: total, low, vol: 0.01, up: Some(true) }
    }

    #[test]
    fn a_position_is_sized_by_risk_and_pays_for_every_day() {
        let plan = Plan { sigma: 0.0075, cap: 1.9, ..PLAN };
        let rows = [row(0, true, 0.0, 0.0), row(1, true, 0.01, -0.01), row(2, false, 0.0, 0.0), row(3, true, -0.02, -0.03)];
        let (v, stops) = hold(&rows, Size::Risk, &plan, 0.0365, true);
        assert_eq!((v.len(), stops), (3, 0));
        // 0.75 of the balance, bought at 0.10%; 1% gained; 0.01% a day of financing; no trade within 20% of the target
        assert!((v[0].net - (0.0075 - 0.75e-4 - 0.75e-3)).abs() < 1e-12, "{:?}", v[0]);
        assert!((v[0].worst - (-0.0075 - 0.75e-4)).abs() < 1e-12);
        assert!((v[1].net + 0.7575e-4).abs() < 1e-12 && (v[2].net - (-0.02 * 0.7575 - 0.7575e-4)).abs() < 1e-12);
        assert!((v[2].gross - 0.7575 * 0.98).abs() < 1e-12);
        // a calm market: the ceiling
        assert!((hold(&rows.map(|r| Row { vol: 0.001, ..r }), Size::Risk, &plan, 0.0, true).0[0].gross - 1.9 * 1.01).abs() < 1e-12);
    }

    #[test]
    fn a_crash_ignores_the_stop_unless_it_is_credited() {
        let rows = [row(0, true, 0.0, 0.0), row(1, true, -0.20, -0.22), row(2, true, 0.02, 0.0)];
        let run = |credit| hold(&rows, Size::Fixed(1.0), &PLAN, 0.0, credit);
        let ((a, n), (b, _)) = (run(false), run(true));
        // out at 0.20%, in again at the close at 0.10%, the first purchase at 0.10%
        assert!(n == 1 && (a[0].net - (-0.20 - 0.002 - 0.001 - 0.001)).abs() < 1e-12 && (a[0].worst + 0.22).abs() < 1e-12, "{:?}", a[0]);
        assert!((b[0].net - (-0.03 - 0.004)).abs() < 1e-12 && (b[0].worst + 0.032).abs() < 1e-12);
        assert!((a[1].net - 0.02).abs() < 1e-12 && a[1].net == b[1].net);
    }

    #[test]
    fn nothing_is_held_below_the_average() {
        let c: Vec<f64> = (0..300).map(|k| if k < 250 { 100.0 + k as f64 } else { 200.0 }).collect();
        let up = above_average(&c);
        // at 250 the last 210 prices average (41 … 249) + 200: 243.9, far above 200
        assert!(up[AVERAGE - 2].is_none() && up[AVERAGE - 1] == Some(true) && up[249] == Some(true) && up[250] == Some(false));
        let mut rows = [row(0, true, 0.0, 0.0), row(1, true, 0.01, 0.0), row(2, true, -0.05, -0.05), row(3, true, 0.02, 0.0)];
        (rows[0].up, rows[1].up) = (None, Some(true));
        (rows[2].up, rows[3].up) = (Some(false), Some(true));
        let plan = Plan { sigma: 0.0075, stop: 1.0, ..PLAN };
        let v = hold(&rows, Size::Above, &plan, 0.0, false).0;
        // bought on the first day with an average, sold after the fall, bought again
        assert!(v.len() == 2 && (v[0].net - (-0.05 * 0.75 - 0.00075 - 0.001 * 0.75 * 0.95)).abs() < 1e-12 && v[0].gross == 0.0, "{:?}", v[0]);
        assert!((v[1].net + 0.00075).abs() < 1e-12 && v[1].gross == 0.75);
    }

    #[test]
    fn the_calendar_is_filled_and_lows_come_from_the_index() {
        let dir = std::env::temp_dir().join(format!("q22-shares-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // 40 weekdays up and down by 1%, above a T-bill of 0.01% a day
        let days: Vec<NaiveDate> = (0..56).map(|k| NaiveDate::from_ymd_opt(1999, 1, 4).unwrap() + Duration::days(k)).filter(|d| chrono::Datelike::weekday(d).num_days_from_monday() < 5).collect();
        let body: String = days.iter().enumerate().map(|(k, d)| format!("{d},{},0.01\n", if k % 2 == 0 { 1.0 } else { -1.0 })).collect();
        std::fs::write(dir.join("m.csv"), format!("h\n{body}")).unwrap();
        std::fs::write(dir.join("r.csv"), format!("h\n{},90,100\n{},97,100\n", days[34], days[35])).unwrap();
        let r = load(&dir.join("m.csv"), &dir.join("r.csv")).unwrap();
        assert!(r.len() == 54 && r.windows(2).all(|w| w[1].date - w[0].date == Duration::days(1)));
        assert_eq!(r.iter().filter(|r| r.open).count(), 40);
        let of = |d: NaiveDate| *r.iter().find(|r| r.date == d).unwrap();
        // no low known: the close; the first low has no close before it; then −3%
        assert!((of(days[33]).low + 0.0099).abs() < 1e-9 && of(days[34]).low == 0.0 && (of(days[35]).low + 0.03).abs() < 1e-12);
        assert!(of(days[29]).vol.is_nan() && (of(days[30]).vol - 0.01).abs() < 1e-4);
        assert!((of(days[4]).total - 0.0101).abs() < 1e-12 && (of(days[4]).excess - 0.01).abs() < 1e-12);
        let sunday = of(days[34] + Duration::days(2));
        assert!(!sunday.open && sunday.total == 0.0 && sunday.vol == of(days[34]).vol);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
