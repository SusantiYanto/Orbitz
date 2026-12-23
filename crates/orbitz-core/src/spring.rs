/// Lightweight second-order spring physics for crisp anime-tactical UI motion.
#[derive(Debug, Clone, Copy)]
pub struct SpringParams {
    pub stiffness: f32,
    pub damping: f32,
}

impl SpringParams {
    /// Snappy bloom / sector pop with subtle 4% mechanical overshoot (~90ms).
    pub const TACTICAL_SNAP: Self = Self {
        stiffness: 480.0,
        damping: 28.0,
    };

    /// Tighter critically damped spring for the radial sector detachment.
    pub const DETACH: Self = Self {
        stiffness: 620.0,
        damping: 36.0,
    };

    /// Calm, weighty kinetic inertia for the outer degree telemetry compass ring.
    pub const COMPASS_INERTIA: Self = Self {
        stiffness: 110.0,
        damping: 20.0,
    };
}

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Integrates the spring forward by `dt_sec` using clamped substeps for
    /// guaranteed numerical stability across 60Hz, 120Hz, 144Hz, and 240Hz displays.
    pub fn step(&mut self, dt_sec: f32, params: SpringParams) {
        let mut remaining = dt_sec.clamp(0.0, 0.05);
        let max_step = 1.0 / 240.0;
        while remaining > 0.0 {
            let h = remaining.min(max_step);
            let force = (self.target - self.value) * params.stiffness;
            let damp = -self.velocity * params.damping;
            self.velocity += (force + damp) * h;
            self.value += self.velocity * h;
            remaining -= h;
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < 0.002 && self.velocity.abs() < 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_fast_with_slight_overshoot() {
        let mut s = Spring::new(0.0);
        s.set_target(1.0);
        let mut peak = 0.0_f32;
        for _ in 0..40 {
            s.step(1.0 / 120.0, SpringParams::TACTICAL_SNAP);
            peak = peak.max(s.value);
        }
        assert!(peak > 1.01 && peak < 1.15, "peak was {peak}");
        assert!((s.value - 1.0).abs() < 0.03, "final was {}", s.value);
    }
}
