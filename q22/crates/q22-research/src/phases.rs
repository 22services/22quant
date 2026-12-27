//! Do results move in phases? Addenda AN and AO: a book whose good and bad days come in stretches of months has fewer independent
//! results than days, and an ordinary t believes in it too easily.

/// t of the average when results up to `lag` days apart may be related (Newey & West 1987, Bartlett weights).
pub fn newey_west_t(x: &[f64], lag: usize) -> f64 {
    let n = x.len() as f64;
    let m = x.iter().sum::<f64>() / n;
    let cov = |k: usize| x[k.min(x.len())..].iter().zip(x).map(|(a, b)| (a - m) * (b - m)).sum::<f64>() / n;
    let v = cov(0) + 2.0 * (1..=lag).map(|k| (1.0 - k as f64 / (lag + 1) as f64) * cov(k)).sum::<f64>();
    m / (v / n).sqrt()
}

/// Variance of the sums over `q` days in a row ÷ q × the variance of a day: 1 when days are independent.
pub fn variance_ratio(x: &[f64], q: usize) -> f64 {
    let n = x.len();
    let m = x.iter().sum::<f64>() / n as f64;
    let day = x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n as f64;
    let w = (n - q + 1) as f64;
    let sums = x.windows(q).map(|v| v.iter().map(|v| v - m).sum::<f64>().powi(2)).sum::<f64>() / w;
    sums / (q as f64 * day) * n as f64 / w
}

pub fn correlation(x: &[(f64, f64)]) -> f64 {
    let n = x.len() as f64;
    let (a, b) = (x.iter().map(|v| v.0).sum::<f64>() / n, x.iter().map(|v| v.1).sum::<f64>() / n);
    let s = |f: &dyn Fn(&(f64, f64)) -> f64| x.iter().map(f).sum::<f64>();
    s(&|v| (v.0 - a) * (v.1 - b)) / (s(&|v| (v.0 - a).powi(2)) * s(&|v| (v.1 - b).powi(2))).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto_trend::Rng;

    #[test]
    fn independent_days_and_phases() {
        let mut rng = Rng(5);
        let mut u = || rng.below(1 << 30) as f64 / (1u64 << 30) as f64 - 0.5;
        let free: Vec<f64> = (0..20_000).map(|_| u() + 0.01).collect();
        let t = newey_west_t(&free, 0);
        assert!((newey_west_t(&free, 90) / t - 1.0).abs() < 0.2 && (variance_ratio(&free, 90) - 1.0).abs() < 0.2);
        // every result repeated ten times: the same average, ten times fewer results
        let same: Vec<f64> = free[..2000].iter().flat_map(|x| [*x; 10]).collect();
        assert!((newey_west_t(&same, 200) / newey_west_t(&same, 0) - 0.1f64.sqrt()).abs() < 0.05, "{}", newey_west_t(&same, 200) / newey_west_t(&same, 0));
        assert!((variance_ratio(&same, 100) / 10.0 - 1.0).abs() < 0.15, "{}", variance_ratio(&same, 100));
        // without a lag it is the usual t, up to n against n − 1
        assert!((t / crate::forward::t_stat(&free) - 1.0).abs() < 1e-4);
        assert!((correlation(&[(1.0, 2.0), (2.0, 4.0), (3.0, 6.0)]) - 1.0).abs() < 1e-12);
    }
}
