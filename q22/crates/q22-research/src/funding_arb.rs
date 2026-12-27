//! Addendum AM: the same perpetual contract on two exchanges, bought where funding is low and sold where it is high.

/// One contract on both exchanges, day by day, prices in the same unit.
pub struct Both {
    pub close: [Vec<f64>; 2],
    /// paid by the buyers during the day
    pub fund: [Vec<f64>; 2],
    /// can be traded at this close, and still exists the next day
    pub ok: Vec<bool>,
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    /// days over which the gap between the two payments is averaged
    pub window: usize,
    pub break_even: bool,
    /// of the amount of every trade; a pair takes four of them
    pub cost: f64,
    pub places: usize,
}

/// A week of the same gap must pay for the round trip.
const WEEK: f64 = 7.0;
/// The result, exit costs included, from which a pair may no longer end as a loss.
pub const ARMED: f64 = 0.0013;

/// One day, as fractions of the capital.
#[derive(Clone, Copy, Debug, Default)]
pub struct Day {
    pub t: usize,
    pub funding: f64,
    pub price: f64,
    pub cost: f64,
    pub pairs: usize,
}

impl Day {
    pub fn net(&self) -> f64 {
        self.funding + self.price - self.cost
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Reversed,
    /// no longer tradable, or no data
    Gone,
    BreakEven,
    End,
}

/// One pair, as fractions of the amount on one side, before costs.
#[derive(Clone, Copy, Debug)]
pub struct Trade {
    pub who: usize,
    /// +1: sold on the first exchange, bought on the second
    pub side: f64,
    pub from: usize,
    pub to: usize,
    pub funding: f64,
    pub price: f64,
    pub why: Why,
}

pub fn run(v: &[Both], r: &Rule, from: usize, to: usize) -> (Vec<Day>, Vec<Trade>) {
    let size = 1.0 / r.places as f64;
    let enter = 4.0 * r.cost / WEEK;
    let gap = |i: usize, t: usize| (t + 1 - r.window..=t).map(|u| v[i].fund[0][u] - v[i].fund[1][u]).sum::<f64>() / r.window as f64;
    let mut open: Vec<(Trade, bool)> = vec![];
    let mut barred = vec![false; v.len()];
    let (mut days, mut done) = (vec![], vec![]);
    for t in from..=to {
        let mut d = Day { t, pairs: open.len(), ..Day::default() };
        open.retain_mut(|(p, armed)| {
            let x = &v[p.who];
            let moved = |k: usize| x.close[k][t] / x.close[k][t - 1] - 1.0;
            let (f, m) = (p.side * (x.fund[0][t] - x.fund[1][t]), p.side * (moved(1) - moved(0)));
            let known = f.is_finite() && m.is_finite();
            if known {
                p.funding += f;
                p.price += m;
                d.funding += size * f;
                d.price += size * m;
            }
            let result = p.funding + p.price - 4.0 * r.cost;
            let why = if t == to {
                Why::End
            } else if !known || !x.ok[t] {
                Why::Gone
            } else if p.side * gap(p.who, t) <= 0.0 {
                Why::Reversed
            } else if r.break_even && *armed && result <= 0.0 {
                Why::BreakEven
            } else {
                *armed |= result >= ARMED;
                return true;
            };
            barred[p.who] = why == Why::BreakEven;
            d.cost += size * 2.0 * r.cost;
            (p.to, p.why) = (t, why);
            done.push(*p);
            false
        });
        if t < to {
            let mut c: Vec<(f64, usize)> = (0..v.len()).filter(|&i| v[i].ok[t]).map(|i| (gap(i, t), i)).filter(|g| g.0.is_finite()).collect();
            c.iter().filter(|g| g.0.abs() < enter).for_each(|g| barred[g.1] = false);
            c.retain(|&(g, i)| g.abs() >= enter && !barred[i] && !open.iter().any(|p| p.0.who == i));
            c.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()).then(a.1.cmp(&b.1)));
            for (g, i) in c.into_iter().take(r.places - open.len()) {
                open.push((Trade { who: i, side: g.signum(), from: t, to: t, funding: 0.0, price: 0.0, why: Why::End }, false));
                d.cost += size * 2.0 * r.cost;
            }
        }
        days.push(d);
    }
    (days, done)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULE: Rule = Rule { window: 1, break_even: false, cost: 0.00065, places: 2 };

    fn contract(gap: &[f64], basis: &[f64]) -> Both {
        // the first exchange pays the gap; its price stands `basis` above the second's
        Both { close: [basis.iter().map(|b| 100.0 * (1.0 + b)).collect(), vec![100.0; basis.len()]], fund: [gap.iter().map(|g| g + 1e-4).collect(), vec![1e-4; gap.len()]], ok: vec![true; gap.len()] }
    }

    #[test]
    fn a_gap_is_collected_until_it_reverses() {
        let (days, done) = run(&[contract(&[0.001, 0.001, 0.001, -0.0001, 0.0], &[0.0; 5])], &RULE, 0, 4);
        let p = done[0];
        assert_eq!((done.len(), p.from, p.to, p.why, p.side), (1, 0, 3, Why::Reversed, 1.0));
        assert!((p.funding - 0.0019).abs() < 1e-12 && p.price == 0.0);
        assert!((days.iter().map(Day::net).sum::<f64>() - 0.5 * (0.0019 - 0.0026)).abs() < 1e-12, "half of the capital, four trades paid");
    }

    #[test]
    fn the_dearer_exchange_is_sold_and_a_narrowing_price_gap_pays() {
        // the first exchange is 1% dearer at the entry and level the next day
        let (_, done) = run(&[contract(&[0.001; 3], &[0.01, 0.0, 0.0])], &RULE, 0, 2);
        assert!((done[0].price - (1.0 - 100.0 / 101.0)).abs() < 1e-12);
        let (_, done) = run(&[contract(&[-0.001; 3], &[0.01, 0.0, 0.0])], &RULE, 0, 2);
        assert!(done[0].side == -1.0 && done[0].price < 0.0 && done[0].funding > 0.0);
    }

    #[test]
    fn a_small_gap_is_left_alone_and_the_largest_come_first() {
        let v = [contract(&[0.0003; 3], &[0.0; 3]), contract(&[0.0005; 3], &[0.0; 3]), contract(&[-0.004; 3], &[0.0; 3]), contract(&[0.001; 3], &[0.0; 3])];
        let (days, done) = run(&v, &RULE, 0, 2);
        assert_eq!((done.iter().map(|p| p.who).collect::<Vec<_>>(), days[1].pairs), (vec![2, 3], 2));
        // 0.26% / 7 = 0.037% a day is needed
        assert_eq!(run(&v[..1], &RULE, 0, 2).1.len(), 0);
    }

    #[test]
    fn break_even_closes_a_pair_that_had_paid_and_waits_for_a_new_gap() {
        let mut gap = vec![0.002; 9];
        gap[6] = 0.0001;
        // +0.4% of funding on day 2 (armed: 0.40 − 0.26 ≥ 0.13), then the price gap costs 0.5% on day 3
        let v = [contract(&gap, &[0.0, 0.0, 0.0, 0.005, 0.005, 0.005, 0.005, 0.005, 0.005])];
        let (_, stay) = run(&v, &RULE, 0, 8);
        assert_eq!((stay.len(), stay[0].to), (1, 8));
        let (_, be) = run(&v, &Rule { break_even: true, ..RULE }, 0, 8);
        assert_eq!((be[0].to, be[0].why), (3, Why::BreakEven));
        // back only after a day with a small gap (day 6)
        assert_eq!((be.len(), be[1].from), (2, 7));
    }

    #[test]
    fn a_contract_without_data_is_closed_at_its_last_known_price() {
        let mut x = contract(&[0.001; 5], &[0.0; 5]);
        x.close[1][2] = f64::NAN;
        x.ok[2] = false;
        x.ok[3] = false;
        let (days, done) = run(&[x], &RULE, 0, 4);
        assert_eq!((done.len(), done[0].to, done[0].why), (1, 2, Why::Gone));
        assert!((done[0].funding - 0.001).abs() < 1e-12 && days.iter().all(|d| d.net().is_finite()));
    }
}
