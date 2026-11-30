//! Value axis ticks: round steps of 1, 2, 2.5 or 5 times a power of ten, with
//! zero always on the axis.

/// The axis from `lo` to `hi` in steps of `step`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
}

impl Axis {
    /// About `target` steps covering `min..=max` and zero.
    pub fn nice(min: f64, max: f64, target: usize) -> Self {
        let (min, max) = (min.min(0.0), max.max(0.0));
        if max - min <= 0.0 || !(max - min).is_finite() {
            return Self { lo: 0.0, hi: 1.0, step: 0.2 };
        }
        let raw = (max - min) / target.max(1) as f64;
        let mag = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw * 0.999).unwrap_or(10.0 * mag);
        let lo = (min / step).floor() * step;
        let hi = (max / step).ceil() * step;
        Self { lo: ledger_calc::snap15(lo), hi: ledger_calc::snap15(hi), step }
    }

    /// Tick values from `lo` to `hi`, without float noise.
    pub fn ticks(&self) -> Vec<f64> {
        let n = ((self.hi - self.lo) / self.step).round() as i64;
        (0..=n).map(|k| ledger_calc::snap15(self.lo + k as f64 * self.step)).collect()
    }

    /// Where `v` sits between `lo` (0) and `hi` (1).
    pub fn frac(&self, v: f64) -> f64 {
        (v - self.lo) / (self.hi - self.lo)
    }
}

#[cfg(test)]
mod tests {
    use super::Axis;

    #[test]
    fn steps_are_round_and_include_zero() {
        let a = Axis::nice(12.0, 87.0, 5);
        assert_eq!((a.lo, a.hi, a.step), (0.0, 100.0, 20.0));
        assert_eq!(a.ticks(), vec![0.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
        let a = Axis::nice(-30.0, 45.0, 5);
        assert_eq!((a.lo, a.hi, a.step), (-40.0, 60.0, 20.0));
        let a = Axis::nice(0.0, 0.3, 5);
        assert_eq!(a.ticks(), vec![0.0, 0.1, 0.2, 0.3]);
        assert_eq!(Axis::nice(0.0, 12_345_678.9, 5).step, 2_500_000.0);
        assert_eq!(Axis::nice(0.0, 0.0, 5), Axis { lo: 0.0, hi: 1.0, step: 0.2 });
    }
}
