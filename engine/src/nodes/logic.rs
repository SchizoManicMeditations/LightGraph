//! Trigger / value logic: chance, threshold, drop detector.

use crate::node::*;
use crate::types::{Rng, SocketType::*};

// ---------------------------------------------------------------- Chance

pub fn chance_def() -> NodeDef {
    NodeDef {
        kind: "chance",
        label: "Chance",
        category: "Logic",
        description: "Lets each pulse through with probability Chance (Pass); the rest go out of Miss.",
        inputs: vec![trig_in("trigger", "Trigger"), value_in("chance", "Chance", 0.5, 0.0, 1.0, "")],
        outputs: vec![out("pass", "Pass", Trigger), out("miss", "Miss", Trigger)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Chance(Rng::new())),
    }
}

struct Chance(Rng);

impl Node for Chance {
    fn process(&mut self, io: &mut Io, _: &mut Ctx) {
        let p = io.value(1).clamp(0.0, 1.0);
        let n = io.trig(0);
        let pass = (0..n).filter(|_| self.0.f32() < p).count() as u32;
        io.set_trig(0, pass);
        io.set_trig(1, n - pass);
    }
}

// ---------------------------------------------------------------- Threshold

pub fn threshold_def() -> NodeDef {
    NodeDef {
        kind: "threshold",
        label: "Threshold",
        category: "Logic",
        description: "Turns a value into pulses: Rise fires when it goes above Threshold, Fall when it drops back \
                      below Threshold − Hysteresis. Gate is 1 while above.",
        inputs: vec![
            value_in("value", "Value", 0.0, 0.0, 1.0, ""),
            value_in("threshold", "Threshold", 0.5, 0.0, 1.0, ""),
            value_in("hysteresis", "Hysteresis", 0.1, 0.0, 0.5, ""),
        ],
        outputs: vec![out("rise", "Rise", Trigger), out("fall", "Fall", Trigger), out("gate", "Gate", Value)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Threshold { above: false }),
    }
}

struct Threshold {
    above: bool,
}

impl Node for Threshold {
    fn process(&mut self, io: &mut Io, _: &mut Ctx) {
        let (v, thr, hyst) = (io.value(0), io.value(1), io.value(2).max(0.0));
        let (mut rise, mut fall) = (0, 0);
        if !self.above && v > thr {
            self.above = true;
            rise = 1;
        } else if self.above && v < thr - hyst {
            self.above = false;
            fall = 1;
        }
        io.set_trig(0, rise);
        io.set_trig(1, fall);
        io.set_value(2, self.above as u32 as f32);
    }
}

// ---------------------------------------------------------------- Drop Detector

pub fn drop_detector_def() -> NodeDef {
    NodeDef {
        kind: "drop_detector",
        label: "Drop Detector",
        category: "Logic",
        description: "Wire the bass level in. When the bass has been gone for at least Min Break seconds \
                      (a breakdown), Drop fires the moment it slams back. Breakdown ramps 0→1 while the bass is \
                      gone (use it to build tension); Energy is the level relative to the track's usual level.",
        inputs: vec![
            value_in("level", "Level", 0.0, 0.0, 1.0, ""),
            value_in("min_break", "Min Break", 4.0, 0.5, 32.0, "s"),
            value_in("sensitivity", "Sensitivity", 0.5, 0.0, 1.0, ""),
        ],
        outputs: vec![out("drop", "Drop", Trigger), out("breakdown", "Breakdown", Value), out("energy", "Energy", Value)],
        params: vec![],
        widgets: &[],
        make: || Box::new(DropDetector::default()),
    }
}

/// Below this reference level the track is treated as silent (no breakdown detection).
const REF_FLOOR: f32 = 0.03;

#[derive(Default)]
struct DropDetector {
    /// Smoothed level: fast attack, slow release.
    energy: f32,
    /// The track's usual loud level (only learned while the bass is present).
    reference: f32,
    /// Seconds the bass has been gone.
    quiet: f32,
    in_break: bool,
}

impl Node for DropDetector {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let dt = ctx.dt;
        let level = io.value(0).max(0.0);
        let min_break = io.value(1).max(0.1);
        let sens = io.value(2).clamp(0.0, 1.0);

        let tau = if level > self.energy { 0.03 } else { 0.4 };
        self.energy += (level - self.energy) * (1.0 - (-dt / tau).exp());
        let e = self.energy;
        let r = self.reference;

        let below = r > REF_FLOOR && e < r * (0.2 + 0.4 * sens);
        let mut drops = 0;
        if below {
            self.quiet += dt;
        } else if e > r * 0.7 {
            if self.in_break {
                drops = 1;
                self.in_break = false;
            }
            self.quiet = 0.0;
        }
        if self.quiet >= min_break {
            self.in_break = true;
        }
        if !below && !self.in_break {
            self.reference += (e - r) * (1.0 - (-dt / 6.0).exp());
        }

        let breakdown = if below || self.in_break { (self.quiet / (2.0 * min_break)).min(1.0) } else { 0.0 };
        let energy = if r > REF_FLOOR { (e / r).min(2.0) } else { 0.0 };
        io.set_trig(0, drops);
        io.set_value(1, breakdown);
        io.set_value(2, energy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Data, Layout};
    use serde_json::json;

    const L: Layout = Layout { tubes: 1, pixels_per_tube: 1 };

    #[test]
    fn chance_splits_pulses() {
        let mut c = Chance(Rng::new());
        let o = run_once(&mut c, &[Data::Trigger(10), Data::Value(1.0)], json!({}), L, 0.01, 0.0, 2);
        assert!(matches!((&o[0], &o[1]), (Data::Trigger(10), Data::Trigger(0))));
        let o = run_once(&mut c, &[Data::Trigger(10), Data::Value(0.0)], json!({}), L, 0.01, 0.0, 2);
        assert!(matches!((&o[0], &o[1]), (Data::Trigger(0), Data::Trigger(10))));
    }

    #[test]
    fn threshold_has_hysteresis() {
        let mut t = Threshold { above: false };
        let mut step = |v: f32| {
            let o = run_once(&mut t, &[Data::Value(v), Data::Value(0.5), Data::Value(0.1)], json!({}), L, 0.01, 0.0, 3);
            match (&o[0], &o[1]) {
                (Data::Trigger(r), Data::Trigger(f)) => (*r, *f),
                _ => panic!(),
            }
        };
        assert_eq!(step(0.6), (1, 0));
        assert_eq!(step(0.7), (0, 0));
        assert_eq!(step(0.45), (0, 0), "inside the hysteresis band");
        assert_eq!(step(0.3), (0, 1));
        assert_eq!(step(0.55), (1, 0));
    }

    /// Feeds `level` for `secs`, returns how many drops fired and the last breakdown value.
    fn feed(d: &mut DropDetector, level: f32, secs: f32) -> (u32, f32) {
        let mut drops = 0;
        let mut bd = 0.0;
        for _ in 0..(secs * 100.0) as usize {
            let o = run_once(d, &[Data::Value(level), Data::Value(4.0), Data::Value(0.5)], json!({}), L, 0.01, 0.0, 3);
            if let Data::Trigger(n) = o[0] {
                drops += n;
            }
            if let Data::Value(v) = o[1] {
                bd = v;
            }
        }
        (drops, bd)
    }

    #[test]
    fn drop_fires_once_after_a_real_breakdown() {
        let mut d = DropDetector::default();
        assert_eq!(feed(&mut d, 0.8, 10.0).0, 0);
        let (n, bd) = feed(&mut d, 0.02, 6.0);
        assert_eq!(n, 0);
        assert!(bd > 0.5, "breakdown ramps up: {bd}");
        let (n, bd) = feed(&mut d, 0.8, 0.2);
        assert_eq!(n, 1, "drop fires when the bass returns");
        assert_eq!(bd, 0.0);
        assert_eq!(feed(&mut d, 0.8, 5.0).0, 0);
    }

    #[test]
    fn short_gap_is_not_a_drop() {
        let mut d = DropDetector::default();
        feed(&mut d, 0.8, 10.0);
        feed(&mut d, 0.0, 2.0);
        assert_eq!(feed(&mut d, 0.8, 1.0).0, 0);
    }

    #[test]
    fn silence_at_startup_is_not_a_breakdown() {
        let mut d = DropDetector::default();
        feed(&mut d, 0.0, 8.0);
        assert_eq!(feed(&mut d, 0.8, 1.0).0, 0);
    }
}
