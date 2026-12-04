//! The statistics of a cell, from the raw values alone.

use crate::record::Stats;

/// The median, the minimum, the maximum and the nearest-rank p95 of
/// `values`; none for no value. The median of an even count is the mean of
/// the two middle values.
pub fn of(values: &[f64]) -> Option<Stats> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    // The nearest rank: the smallest value with at least 95 % of the values
    // at or below it.
    let rank = (n * 95).div_ceil(100).max(1);
    Some(Stats { count: n as u32, median, min: v[0], max: v[n - 1], p95: v[rank - 1] })
}

/// True when `a` and `b` are the same statistics. A value that went
/// through JSON can differ in its last bit; a forged value differs more.
pub fn same(a: &Stats, b: &Stats) -> bool {
    let close = |x: f64, y: f64| x == y || (x - y).abs() <= 1e-12 * x.abs().max(y.abs());
    a.count == b.count && close(a.median, b.median) && close(a.min, b.min) && close(a.max, b.max) && close(a.p95, b.p95)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statistics_of_known_values() {
        let s = of(&[5.0, 1.0, 3.0]).unwrap();
        assert_eq!((s.count, s.median, s.min, s.max, s.p95), (3, 3.0, 1.0, 5.0, 5.0));
        let s = of(&[4.0, 1.0, 3.0, 2.0]).unwrap();
        assert_eq!(s.median, 2.5);
        let twenty: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(of(&twenty).unwrap().p95, 19.0);
        let hundred: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(of(&hundred).unwrap().p95, 95.0);
        assert_eq!(of(&[7.0]).unwrap().p95, 7.0);
        assert!(of(&[]).is_none());
    }

    #[test]
    fn a_changed_value_is_not_the_same() {
        let a = of(&[1.0, 2.0, 3.0]).unwrap();
        assert!(same(&a, &a));
        assert!(!same(&a, &Stats { median: 2.0001, ..a }));
        assert!(!same(&a, &Stats { count: 4, ..a }));
    }
}
