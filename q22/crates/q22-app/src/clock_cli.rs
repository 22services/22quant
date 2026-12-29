//! Addendum AZ: forex by the clock, and what it is worth in FTMO's accounts.

use anyhow::Result;
use q22_research::evaluation::{summary_of, Summary};
use q22_research::ftmo::{bootstrap, imagined, Contract, Policy, Session, INSTANT, ONE_STEP, TWO_STEP};

/// Two years of weekdays: how long an account is followed.
pub const HORIZON: usize = 522;

/// `q22 ftmo-policy`: which risk suits each of FTMO's accounts, by arithmetic on imagined books of a known Sharpe — no market data.
pub fn policy() -> Result<()> {
    let sharpes = [0.0, 0.5, 1.0];
    let books: Vec<Vec<Session>> = sharpes.iter().map(|&s| imagined(120_000, s, 11)).collect();
    for c in [&INSTANT, &TWO_STEP, &ONE_STEP] {
        println!("\n{}: fee {:.0} $, followed for two years. Average result, and in the middle; share lost with nothing.", c.name, c.fee);
        println!("   risk/day  full risk at  taken out from   {}", sharpes.map(|s| format!("{:^34}", format!("Sharpe {s:.1}"))).join(""));
        let mut all: Vec<(Policy, Vec<Summary>)> = vec![];
        for risk in [0.002, 0.003, 0.004, 0.005, 0.0065, 0.008, 0.01] {
            for full_at in [0.0, 0.03, 0.05] {
                for pay_min in [0.005, 0.02, 0.035] {
                    let p = Policy { risk, full_at, stop: 0.02, pay_min };
                    all.push((p, books.iter().map(|b| on(b, c, &p, 4_000)).collect()));
                }
            }
        }
        all.sort_by(|a, b| b.1[1].ev.total_cmp(&a.1[1].ev));
        for (p, s) in all.iter().take(14) {
            line(p, s);
        }
        println!("   …");
        for (p, s) in all.iter().filter(|x| x.0.full_at == 0.03 && x.0.pay_min == 0.005) {
            line(p, s);
        }
    }
    Ok(())
}

fn on(b: &[Session], c: &Contract, p: &Policy, paths: usize) -> Summary {
    summary_of(&bootstrap(b, HORIZON, 1, paths, 5, c, p), c.fee)
}

fn line(p: &Policy, s: &[Summary]) {
    let cells: String = s.iter().map(|s| format!("{:>+9.0} {:>+9.0} {:>4.0}% ±{:<4.0} ", s.ev, s.middle, 100.0 * s.nothing, s.error)).collect();
    println!("   {:>6.2}%  {:>11}  {:>13.1}%   {cells}", 100.0 * p.risk, if p.full_at > 0.0 { format!("{:.0}% left", 100.0 * p.full_at) } else { "always".into() }, 100.0 * p.pay_min);
}
