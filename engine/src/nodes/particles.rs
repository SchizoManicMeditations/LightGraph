//! Particle-style effects: rain, shimmer, lightning.

use std::f32::consts::PI;

use crate::node::*;
use crate::types::{Rgb, Rng, SocketType::*};

fn add(px: &mut Rgb, c: Rgb, k: f32) {
    for i in 0..3 {
        px[i] += c[i] * k;
    }
}

/// `c` pushed toward white by `w` (0..1), keeping it a light rather than a pastel of nothing.
fn whiten(c: Rgb, w: f32) -> Rgb {
    c.map(|v| v * (1.0 - w) + w)
}

// ---------------------------------------------------------------- Rain

const MAX_DROPS: usize = 512;

pub fn rain_def() -> NodeDef {
    NodeDef {
        kind: "rain",
        label: "Rain",
        category: "Effects",
        description: "Drops fall down the tubes and splash at the bottom. Each Spawn pulse drops Burst drops on \
                      random tubes; Rate adds a steady drizzle.",
        inputs: vec![
            trig_in("spawn", "Spawn"),
            value_in("burst", "Burst", 3.0, 1.0, 20.0, ""),
            value_in("rate", "Rate", 2.0, 0.0, 60.0, "/s"),
            value_in("speed", "Speed", 1.2, 0.1, 6.0, "tube/s"),
            value_in("tail", "Tail", 10.0, 1.0, 60.0, "px"),
            value_in("splash", "Splash", 0.5, 0.0, 1.0, ""),
            color_in("color", "Color", [0.25, 0.5, 1.0]),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Rain::default()),
    }
}

struct Drop {
    tube: usize,
    /// Head position in pixels from the bottom.
    pos: f32,
    /// Per-drop speed variation.
    speed: f32,
    amp: f32,
}

#[derive(Default)]
struct Rain {
    drops: Vec<Drop>,
    splash: Vec<f32>,
    carry: f32,
    rng: Rng,
}

impl Node for Rain {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let tubes = ctx.layout.tubes;
        let ppt = ctx.layout.pixels_per_tube;
        let top = ppt as f32;
        let dt = ctx.dt;
        self.splash.resize(tubes, 0.0);
        self.drops.retain(|d| d.tube < tubes);

        // Spawn.
        let burst = io.value(1).round().clamp(1.0, 50.0) as u32;
        self.carry += io.value(2).max(0.0) * dt;
        let steady = self.carry.floor();
        self.carry -= steady;
        let n = io.trig(0) * burst + steady as u32;
        for _ in 0..n {
            if self.drops.len() >= MAX_DROPS {
                break;
            }
            let r = &mut self.rng;
            self.drops.push(Drop {
                tube: r.below(tubes),
                pos: top - 0.5,
                speed: 0.75 + 0.5 * r.f32(),
                amp: 0.6 + 0.4 * r.f32(),
            });
        }

        // Move; a drop splashes when its head crosses the bottom.
        let v = io.value(3).max(0.0) * top;
        let tail = io.value(4).max(1.0);
        let splash = io.value(5).clamp(0.0, 1.0);
        let k = (-4.6 * dt / 0.18).exp();
        self.splash.iter_mut().for_each(|s| *s *= k);
        for d in &mut self.drops {
            let was = d.pos;
            d.pos -= v * d.speed * dt;
            if was >= 0.0 && d.pos < 0.0 {
                self.splash[d.tube] = self.splash[d.tube].max(splash * d.amp);
            }
        }
        self.drops.retain(|d| d.pos > -tail);

        // Draw: bright head, tail fading upward.
        let color = io.color(6);
        let f = io.field_out(0, ctx.layout.len());
        f.fill([0.0; 3]);
        for d in &self.drops {
            let lo = (d.pos - 1.0).floor().max(0.0) as usize;
            let hi = ((d.pos + tail).ceil() as usize).min(ppt);
            for p in lo..hi {
                let x = p as f32 + 0.5 - d.pos; // distance above the head
                let w = if x < 0.0 { (1.0 + x).max(0.0) } else { (1.0 - x / tail).max(0.0).powi(2) };
                add(&mut f[d.tube * ppt + p], color, w * d.amp);
            }
        }
        let splash_color = whiten(color, 0.4);
        for (t, &s) in self.splash.iter().enumerate() {
            if s > 0.002 {
                for p in 0..ppt.min(4) {
                    add(&mut f[t * ppt + p], splash_color, s * (1.0 - p as f32 / 4.0));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- Shimmer

const STYLES: &[&str] = &["Sparkle", "Twinkle"];

pub fn shimmer_def() -> NodeDef {
    NodeDef {
        kind: "shimmer",
        label: "Shimmer",
        category: "Effects",
        description: "Random pixels sparkle and fade. Density sets how many (wire a hi-hat level in); Burst lights \
                      a handful at once. Sparkle: instant flash. Twinkle: soft rise and fall.",
        inputs: vec![
            value_in("density", "Density", 0.3, 0.0, 1.0, ""),
            trig_in("burst", "Burst"),
            value_in("decay", "Decay", 400.0, 20.0, 5000.0, "ms"),
            value_in("whiteness", "Whiteness", 0.3, 0.0, 1.0, ""),
            color_in("color", "Color", [0.6, 0.7, 1.0]),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![enum_param("style", "Style", STYLES)],
        widgets: &[],
        make: || Box::new(Shimmer::default()),
    }
}

#[derive(Default)]
struct Shimmer {
    /// Per pixel: life 0..1, or < 0 when dark.
    phase: Vec<f32>,
    amp: Vec<f32>,
    white: Vec<f32>,
    rng: Rng,
}

impl Shimmer {
    fn start(&mut self, i: usize, whiteness: f32) {
        self.phase[i] = 0.0;
        self.amp[i] = 0.4 + 0.6 * self.rng.f32();
        self.white[i] = whiteness * self.rng.f32();
    }
}

impl Node for Shimmer {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let len = ctx.layout.len();
        self.phase.resize(len, -1.0);
        self.amp.resize(len, 0.0);
        self.white.resize(len, 0.0);
        let decay_s = io.value(2).max(20.0) / 1000.0;
        let whiteness = io.value(3).clamp(0.0, 1.0);
        // Density 1 = each pixel starts about twice a second.
        let p = io.value(0).clamp(0.0, 1.0) * 2.0 * ctx.dt;
        let step = ctx.dt / decay_s;
        for i in 0..len {
            if self.phase[i] >= 0.0 {
                self.phase[i] += step;
                if self.phase[i] >= 1.0 {
                    self.phase[i] = -1.0;
                }
            }
            if self.phase[i] < 0.0 && self.rng.f32() < p {
                self.start(i, whiteness);
            }
        }
        for _ in 0..io.trig(1) {
            for _ in 0..(len / 8).max(1) {
                let i = self.rng.below(len);
                self.start(i, whiteness);
            }
        }

        let twinkle = io.choice("style", STYLES) == 1;
        let color = io.color(4);
        let f = io.field_out(0, len);
        for (i, px) in f.iter_mut().enumerate() {
            let ph = self.phase[i];
            *px = if ph < 0.0 {
                [0.0; 3]
            } else {
                let b = if twinkle { (PI * ph).sin() } else { (1.0 - ph).powi(3) };
                whiten(color, self.white[i]).map(|v| v * b * self.amp[i])
            };
        }
    }
}

// ---------------------------------------------------------------- Lightning

pub fn lightning_def() -> NodeDef {
    NodeDef {
        kind: "lightning",
        label: "Lightning",
        category: "Effects",
        description: "Each Strike hits a random tube with a jagged bolt and a few re-strikes. Glow lights the other \
                      tubes faintly; Spread is the chance other tubes get struck too.",
        inputs: vec![
            trig_in("strike", "Strike"),
            color_in("color", "Color", [0.75, 0.8, 1.0]),
            value_in("intensity", "Intensity", 1.0, 0.0, 1.0, ""),
            value_in("glow", "Glow", 0.12, 0.0, 1.0, ""),
            value_in("spread", "Spread", 0.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Lightning::default()),
    }
}

#[derive(Default)]
struct Bolt {
    level: f32,
    pattern: Vec<f32>,
    /// (ms until it fires, amplitude)
    pending: Vec<(f32, f32)>,
}

#[derive(Default)]
struct Lightning {
    bolts: Vec<Bolt>,
    rng: Rng,
}

impl Lightning {
    fn schedule(&mut self, tube: usize, delay_ms: f32, amp: f32) {
        let restrikes = 1 + self.rng.below(3);
        let mut t = delay_ms;
        self.bolts[tube].pending.push((t, amp));
        for _ in 0..restrikes {
            t += 40.0 + 90.0 * self.rng.f32();
            let a = amp * (0.4 + 0.6 * self.rng.f32());
            self.bolts[tube].pending.push((t, a));
        }
    }

    /// Jagged segments of random brightness along the tube.
    fn new_pattern(rng: &mut Rng, ppt: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(ppt);
        while out.len() < ppt {
            let seg = 3 + rng.below(8);
            let b = 0.25 + 0.75 * rng.f32();
            out.extend(std::iter::repeat(b).take(seg));
        }
        out.truncate(ppt);
        out
    }
}

impl Node for Lightning {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let tubes = ctx.layout.tubes;
        let ppt = ctx.layout.pixels_per_tube;
        self.bolts.resize_with(tubes, Bolt::default);
        let spread = io.value(4).clamp(0.0, 1.0);
        for _ in 0..io.trig(0).min(4) {
            let main = self.rng.below(tubes);
            self.schedule(main, 0.0, 1.0);
            for t in (0..tubes).filter(|&t| t != main) {
                if self.rng.f32() < spread {
                    let delay = 20.0 + 40.0 * self.rng.f32();
                    self.schedule(t, delay, 0.7);
                }
            }
        }

        let k = (-4.6 * ctx.dt / 0.09).exp();
        let dt_ms = ctx.dt * 1000.0;
        for bolt in &mut self.bolts {
            bolt.level *= k;
            let mut fire = 0.0f32;
            bolt.pending.retain_mut(|(t, a)| {
                *t -= dt_ms;
                if *t <= 0.0 {
                    fire = fire.max(*a);
                    false
                } else {
                    true
                }
            });
            if fire > 0.0 {
                bolt.level = bolt.level.max(fire);
                bolt.pattern = Lightning::new_pattern(&mut self.rng, ppt);
            }
            if bolt.pattern.len() != ppt {
                bolt.pattern = Lightning::new_pattern(&mut self.rng, ppt);
            }
        }

        let color = io.color(1).map(|v| v * io.value(2).clamp(0.0, 1.0));
        let glow = io.value(3).clamp(0.0, 1.0) * self.bolts.iter().map(|b| b.level).fold(0.0, f32::max);
        let f = io.field_out(0, ctx.layout.len());
        for (t, bolt) in self.bolts.iter().enumerate() {
            for p in 0..ppt {
                let b = (bolt.level * bolt.pattern[p]).max(glow);
                f[t * ppt + p] = color.map(|v| v * b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Data, Layout};
    use serde_json::json;

    fn field(d: &Data) -> &[Rgb] {
        match d {
            Data::Field(f) => f,
            _ => panic!("no field"),
        }
    }
    fn total(f: &[Rgb]) -> f32 {
        f.iter().map(|c| c[0] + c[1] + c[2]).sum()
    }

    #[test]
    fn rain_falls_and_splashes() {
        let layout = Layout { tubes: 1, pixels_per_tube: 20 };
        let mut r = Rain::default();
        let ins = |spawn| {
            vec![
                Data::Trigger(spawn),
                Data::Value(1.0),
                Data::Value(0.0),
                Data::Value(1.0), // one tube per second
                Data::Value(3.0),
                Data::Value(1.0),
                Data::Color([1.0, 1.0, 1.0]),
            ]
        };
        let o = run_once(&mut r, &ins(1), json!({}), layout, 0.01, 0.0, 1);
        let f = field(&o[0]);
        assert!(f[19][0] > 0.0 && f[0][0] == 0.0, "new drop is at the top");
        (r.drops[0].pos, r.drops[0].speed) = (20.0, 1.0);
        for _ in 0..90 {
            run_once(&mut r, &ins(0), json!({}), layout, 0.01, 0.0, 1);
        }
        let f = run_once(&mut r, &ins(0), json!({}), layout, 0.01, 0.0, 1);
        let f = field(&f[0]);
        assert!(f[19][0] == 0.0 && f[2][0] > 0.0, "drop near the bottom: {:?}", &f[..4]);
        for _ in 0..30 {
            run_once(&mut r, &ins(0), json!({}), layout, 0.01, 0.0, 1);
        }
        assert!(r.drops.is_empty());
        assert!(r.splash[0] > 0.0, "landed drop splashed");
    }

    #[test]
    fn shimmer_density_zero_is_dark_and_burst_lights() {
        let layout = Layout { tubes: 2, pixels_per_tube: 40 };
        let mut s = Shimmer::default();
        let ins = |density, burst| {
            vec![Data::Value(density), Data::Trigger(burst), Data::Value(400.0), Data::Value(0.0), Data::Color([1.0; 3])]
        };
        let o = run_once(&mut s, &ins(0.0, 0), json!({}), layout, 0.01, 0.0, 1);
        assert_eq!(total(field(&o[0])), 0.0);
        let o = run_once(&mut s, &ins(0.0, 1), json!({}), layout, 0.01, 0.0, 1);
        assert!(total(field(&o[0])) > 0.0);
        for style in ["Sparkle", "Twinkle"] {
            for _ in 0..60 {
                run_once(&mut s, &ins(0.0, 0), json!({ "style": style }), layout, 0.01, 0.0, 1);
            }
        }
        let o = run_once(&mut s, &ins(0.0, 0), json!({}), layout, 0.01, 0.0, 1);
        assert_eq!(total(field(&o[0])), 0.0, "everything faded after Decay");
    }

    #[test]
    fn lightning_strikes_one_tube_and_fades() {
        let layout = Layout { tubes: 5, pixels_per_tube: 30 };
        let mut l = Lightning::default();
        let ins = |n| vec![Data::Trigger(n), Data::Color([1.0; 3]), Data::Value(1.0), Data::Value(0.0), Data::Value(0.0)];
        let o = run_once(&mut l, &ins(1), json!({}), layout, 0.01, 0.0, 1);
        let f = field(&o[0]);
        let lit: Vec<usize> = (0..5).filter(|t| total(&f[t * 30..(t + 1) * 30]) > 0.0).collect();
        assert_eq!(lit.len(), 1, "one tube struck: {lit:?}");
        for _ in 0..200 {
            run_once(&mut l, &ins(0), json!({}), layout, 0.01, 0.0, 1);
        }
        let o = run_once(&mut l, &ins(0), json!({}), layout, 0.01, 0.0, 1);
        assert!(total(field(&o[0])) < 0.01);
    }
}
