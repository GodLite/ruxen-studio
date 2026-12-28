//! Finite, time-based editor-only motion. No widget layout or input belongs here.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    start: f64,
    duration: f64,
}

impl<const N: usize> Motion<N> {
    pub(crate) fn at(value: [f32; N]) -> Self {
        Self {
            from: value,
            to: value,
            start: 0.0,
            duration: 0.0,
        }
    }

    pub(crate) fn sample(self, now: f64) -> ([f32; N], bool) {
        if self.duration <= 0.0 || !now.is_finite() || now >= self.start + self.duration {
            return (self.to, false);
        }
        let t = ((now - self.start) / self.duration).clamp(0.0, 1.0) as f32;
        // Smoothstep: zero velocity at both ends; a new target starts from the
        // actual painted value. Never overshoots even under a rapid reversal.
        let eased = t * t * (3.0 - 2.0 * t);
        (
            std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * eased),
            true,
        )
    }

    pub(crate) fn retarget(
        &mut self,
        now: f64,
        target: [f32; N],
        duration: f64,
    ) -> ([f32; N], bool) {
        if !now.is_finite() || !duration.is_finite() || duration <= 0.0 || now < self.start {
            *self = Self::at(target);
            return (target, false);
        }
        if self.to != target {
            let from = self.sample(now).0;
            *self = Self {
                from,
                to: target,
                start: now,
                duration,
            };
        }
        self.sample(now)
    }
}

#[cfg(test)]
mod tests {
    use super::Motion;

    #[test]
    fn idle_and_exact_completion_never_require_another_frame() {
        let mut m = Motion::at([0.0]);
        assert_eq!(m.retarget(1.0, [0.0], 0.1), ([0.0], false));
        assert_eq!(m.retarget(2.0, [1.0], 0.1), ([0.0], true));
        let (half, busy) = m.sample(2.05);
        assert!(busy && (half[0] - 0.5).abs() < 1e-5);
        assert_eq!(m.sample(2.1), ([1.0], false));
        for n in 0..10_000 {
            assert_eq!(m.retarget(3.0 + n as f64, [1.0], 0.1), ([1.0], false));
        }
    }

    #[test]
    fn fast_reverse_starts_at_last_painted_value_without_overshoot() {
        let mut m = Motion::at([0.0, 100.0]);
        m.retarget(1.0, [100.0, 140.0], 0.16);
        let before = m.sample(1.06).0;
        assert_eq!(m.retarget(1.06, [0.0, 100.0], 0.16), (before, true));
        let mid = m.sample(1.14).0;
        assert!(mid[0] >= 0.0 && mid[0] <= before[0]);
        assert!(mid[1] >= 100.0 && mid[1] <= before[1]);
        assert_eq!(m.sample(1.23), ([0.0, 100.0], false));
    }

    #[test]
    fn reduced_motion_and_clock_reset_snap_without_repaint() {
        let mut m = Motion::at([3.0]);
        m.retarget(4.0, [9.0], 0.16);
        assert_eq!(m.retarget(4.05, [4.0], 0.0), ([4.0], false));
        m.retarget(5.0, [9.0], 0.16);
        assert_eq!(m.retarget(1.0, [2.0], 0.16), ([2.0], false));
        assert_eq!(m.retarget(f64::NAN, [8.0], 0.16), ([8.0], false));
    }

    #[test]
    fn sampling_is_refresh_rate_independent() {
        let mut m = Motion::at([0.0]);
        m.retarget(1.0, [1.0], 0.16);
        for hz in [30.0_f64, 60.0, 144.0, 240.0] {
            let mut last = 0.0;
            for frame in 0..=(hz * 0.16).ceil() as usize {
                let (v, _) = m.sample(1.0 + frame as f64 / hz);
                assert!(v[0] >= last && v[0] <= 1.0);
                last = v[0];
            }
            assert_eq!(last, 1.0);
        }
    }
}
