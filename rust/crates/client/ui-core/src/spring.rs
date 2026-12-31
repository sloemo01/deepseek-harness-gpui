//! Spring physics matching opencode's `Spring` (packages/ui/src/motion/spring.ts):
//! an exact analytic damped-harmonic step with the SwiftUI duration/bounce
//! mapping — `omega = 2π / duration`, `zeta = 1 − bounce`. opencode's composer
//! curves are all critically damped (`bounce: 0`): snappy 0.3s, smooth 0.4s,
//! calm 0.55s, fades 0.15s. Values animate over normalized 0..1 ranges;
//! callers scale to degrees or pixels at render.

/// A clock that runs in the browser as well.
pub use web_time::Instant;

thread_local! {
    static CLOCK: std::cell::Cell<fn() -> Instant> = const { std::cell::Cell::new(Instant::now) };
}

/// Have the springs of this thread follow `clock`, such as the time of the
/// frame being drawn, in place of the time each one is asked at.
pub fn follow_clock(clock: fn() -> Instant) {
    CLOCK.set(clock);
}

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    value: f32,
    target: f32,
    velocity: f32,
    omega: f32,
    zeta: f32,
    last_tick: Option<Instant>,
}

impl Spring {
    /// opencode's defaults: omega 26, zeta 0.86.
    pub fn new(value: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            omega: 26.0,
            zeta: 0.86,
            last_tick: None,
        }
    }

    /// SwiftUI's nonnegative bounce mapping: `omega = 2π / duration`,
    /// `zeta = 1 − bounce` — duration in seconds, bounce in [0, 1).
    pub fn from_duration(value: f32, duration: f32, bounce: f32) -> Self {
        Self {
            omega: std::f32::consts::TAU / duration,
            zeta: 1.0 - bounce,
            ..Self::new(value)
        }
    }

    /// Continue from where it is with another duration and bounce, which mean
    /// what they do in [`Self::from_duration`].
    pub fn retime(&mut self, duration: f32, bounce: f32) {
        self.omega = std::f32::consts::TAU / duration;
        self.zeta = 1.0 - bounce;
    }

    pub fn resting(&self) -> bool {
        self.rests_at(self.value - self.target, self.velocity)
    }

    /// Whether `offset` from the target is too small to move on from. Far from
    /// zero that is more than 0.005: smaller steps of the value are lost there.
    fn rests_at(&self, offset: f32, velocity: f32) -> bool {
        let least = self.target.abs() * f32::EPSILON * 4.0;
        offset.abs() < least.max(0.005) && velocity.abs() < (least * self.omega).max(0.02)
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn set_target(&mut self, target: f32) {
        if self.target != target {
            self.target = target;
            // Restart the clock: a spring ticked on sporadic renders would
            // otherwise step its first post-retarget frame by the whole idle
            // gap (clamped to 0.1s — most of a 300ms travel in one frame).
            self.last_tick = None;
        }
    }

    /// Snap without animating (reduced motion, or first mount).
    pub fn snap(&mut self, target: f32) {
        self.target = target;
        self.value = target;
        self.velocity = 0.0;
    }

    /// Go on from here at `velocity`, in values per second, such as that of the
    /// finger that just let go.
    pub fn push(&mut self, velocity: f32) {
        self.velocity = velocity;
    }

    /// Keep the value at most `reach` away from the target, whatever its speed.
    pub fn hold_within(&mut self, reach: f32) {
        self.value = self.value.clamp(self.target - reach, self.target + reach);
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    /// Advance one frame using the dt of the clock clamped to 0.1s, as opencode's
    /// step does; returns true while still moving.
    pub fn tick(&mut self) -> bool {
        let now = CLOCK.get()();
        let dt = match self.last_tick.replace(now) {
            Some(prev) => (now - prev).as_secs_f32(),
            None => 1.0 / 60.0,
        };
        self.step(dt)
    }

    /// Exact analytic damped-harmonic step — port of opencode's `coefficients`
    /// matrix exponential. `dt` in seconds, clamped to [0, 0.1].
    pub fn step(&mut self, dt: f32) -> bool {
        let target = self.target;
        let x0 = self.value - target;
        let v0 = self.velocity;
        if x0 == 0.0 && v0 == 0.0 {
            return false;
        }
        let t = dt.clamp(0.0, 0.1);
        if t == 0.0 {
            return true;
        }
        let w = self.omega;
        let z = self.zeta;
        let zw = z * w;
        let e = (-zw * t).exp();
        let near = (z - 1.0).abs() < 1e-7;
        let wd = if near { 0.0 } else { w * (1.0 - z * z).abs().sqrt() };
        let wdt = wd * t;
        let c = if near {
            1.0
        } else if z < 1.0 {
            wdt.cos()
        } else {
            wdt.cosh()
        };
        let s = if near {
            t
        } else if z < 1.0 {
            wdt.sin() / wd
        } else {
            wdt.sinh() / wd
        };
        let d = e * (c + zw * s) * x0 + e * s * v0;
        let velocity = -e * w * w * s * x0 + e * (c - zw * s) * v0;
        if self.rests_at(d, velocity) {
            self.value = target;
            self.velocity = 0.0;
            return false;
        }
        self.value = target + d;
        self.velocity = velocity;
        true
    }
}

/// Critically damped spring easing over `duration` seconds — the closed-form
/// step response `1 − e^(−ωt)·(1 + ωt)` with `ω = 2π / duration`, normalized
/// so the curve lands exactly on 1.0 at t = duration. Use as the easing of a
/// `with_animation` driver to give ordinary time-based animations the
/// opencode spring feel (its composer curves are all `bounce: 0`).
pub fn spring_easing(duration: std::time::Duration) -> impl Fn(f32) -> f32 {
    let secs = duration.as_secs_f32();
    let omega = std::f32::consts::TAU / secs;
    move |t| {
        let time = t * secs;
        let wt = omega * time;
        let x = 1.0 - (-wt).exp() * (1.0 + wt);
        let end = 1.0 - (-std::f32::consts::TAU).exp() * (1.0 + std::f32::consts::TAU);
        (x / end).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Spring, spring_easing};

    #[test]
    fn spring_settles_on_target() {
        let mut spring = Spring::new(0.0);
        spring.set_target(1.0);
        let mut frames = 0;
        while spring.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 600, "spring must settle");
        }
        assert!((spring.value() - 1.0).abs() < 0.005);
    }

    #[test]
    fn spring_settles_far_from_zero() {
        for target in [40_000.0, 300_000.0, 5_000_000.0] {
            let mut spring = Spring::from_duration(target - 400.0, 0.3, 0.0);
            spring.set_target(target);
            let frames = (0..600).take_while(|_| spring.step(1.0 / 60.0)).count();
            assert!(frames < 60, "{frames} frames to {target}");
            assert_eq!(spring.value(), target);
            assert!(spring.resting());
        }
    }

    #[test]
    fn critically_damped_never_overshoots() {
        let mut spring = Spring::from_duration(0.0, 0.3, 0.0);
        spring.set_target(1.0);
        let mut peak = 0.0_f32;
        while spring.step(1.0 / 60.0) {
            peak = peak.max(spring.value());
        }
        assert!(peak <= 1.0, "bounce 0 must not overshoot, peak {peak}");
    }

    #[test]
    fn bounce_overshoots() {
        let mut spring = Spring::from_duration(0.0, 0.42, 0.3);
        spring.set_target(1.0);
        let mut peak = 0.0_f32;
        while spring.step(1.0 / 480.0) {
            peak = peak.max(spring.value());
        }
        // opencode's own test: bounce .3 produces ~4.6% overshoot.
        assert!(peak > 1.03 && peak < 1.07, "peak {peak}");
    }

    #[test]
    fn a_pushed_spring_goes_on_at_that_speed() {
        let first = |velocity: f32| {
            let mut spring = Spring::from_duration(0.0, 0.4, 0.0);
            spring.set_target(1.0);
            spring.push(velocity);
            spring.step(0.001);
            spring.value()
        };
        assert!((first(3.0) - first(0.0) - 0.003).abs() < 0.0005);
        assert!(first(-3.0) < 0.0);
    }

    #[test]
    fn spring_snaps_without_motion() {
        let mut spring = Spring::new(0.0);
        spring.snap(1.0);
        assert!(!spring.step(1.0 / 60.0));
        assert_eq!(spring.value(), 1.0);
    }

    #[test]
    fn easing_reaches_one() {
        let ease = spring_easing(std::time::Duration::from_millis(300));
        assert!((ease(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(ease(0.0), 0.0);
    }
}
