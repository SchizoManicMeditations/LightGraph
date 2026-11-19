//! Compositors that work over time: trails (fading persistence) and tube delay (per-tube lag).

use std::collections::VecDeque;

use crate::node::*;
use crate::types::{Rgb, SocketType::*};

// ---------------------------------------------------------------- Trails

pub fn trails_def() -> NodeDef {
    NodeDef {
        kind: "trails",
        label: "Trails",
        category: "Compose",
        description: "Light leaves a fading trail: each pixel falls off over Decay ms instead of going dark at once.",
        inputs: vec![field_in("light", "Light"), value_in("decay", "Decay", 300.0, 10.0, 5000.0, "ms")],
        outputs: vec![out("light", "Light", Field)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Trails { buf: Vec::new() }),
    }
}

struct Trails {
    buf: Vec<Rgb>,
}

impl Node for Trails {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let len = ctx.layout.len();
        if self.buf.len() != len {
            self.buf = vec![[0.0; 3]; len];
        }
        let k = (-4.6 * ctx.dt / (io.value(1).max(10.0) / 1000.0)).exp();
        let src = io.field(0);
        for (i, px) in self.buf.iter_mut().enumerate() {
            let s = src.get(i).copied().unwrap_or([0.0; 3]);
            for c in 0..3 {
                px[c] = s[c].max(px[c] * k);
            }
        }
        io.field_out(0, len).copy_from_slice(&self.buf);
    }
}

// ---------------------------------------------------------------- Tube Delay

const ORDERS: &[&str] = &["Left → Right", "Right → Left", "Center Out", "Edges In"];
/// Longest lag kept, and a memory cap for the history.
const MAX_LAG_S: f64 = 4.0;
const MAX_HISTORY_BYTES: usize = 16 << 20;

pub fn tube_delay_def() -> NodeDef {
    NodeDef {
        kind: "tube_delay",
        label: "Tube Delay",
        category: "Compose",
        description: "Each tube shows the light Delay ms later than the one before it, so one flash ripples \
                      across the stage. Order picks where the ripple starts.",
        inputs: vec![field_in("light", "Light"), value_in("delay", "Delay", 80.0, 0.0, 1000.0, "ms")],
        outputs: vec![out("light", "Light", Field)],
        params: vec![enum_param("order", "Order", ORDERS)],
        widgets: &[],
        make: || Box::new(TubeDelay { history: VecDeque::new() }),
    }
}

struct TubeDelay {
    /// (time, frame), oldest first.
    history: VecDeque<(f64, Vec<Rgb>)>,
}

/// How many delay steps tube `t` of `n` lags behind.
fn rank(order: usize, t: usize, n: usize) -> f32 {
    let center = |t: usize| (t as f32 - (n as f32 - 1.0) / 2.0).abs();
    let min_c = (0..n).map(center).fold(f32::MAX, f32::min);
    let max_c = (0..n).map(center).fold(0.0, f32::max);
    match order {
        0 => t as f32,
        1 => (n - 1 - t) as f32,
        2 => center(t) - min_c,
        _ => max_c - center(t),
    }
}

impl Node for TubeDelay {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let len = ctx.layout.len();
        let (tubes, ppt) = (ctx.layout.tubes, ctx.layout.pixels_per_tube);
        if self.history.back().is_some_and(|(_, f)| f.len() != len) {
            self.history.clear();
        }
        let delay = io.value(1).max(0.0) as f64 / 1000.0;
        let order = io.choice("order", ORDERS);
        let ranks: Vec<f32> = (0..tubes).map(|t| rank(order, t, tubes)).collect();
        let max_lag = (ranks.iter().fold(0.0f32, |a, &b| a.max(b)) as f64 * delay).min(MAX_LAG_S);

        // Record this frame (reusing the oldest buffer when the history is full).
        let now = ctx.time;
        let max_frames = (MAX_HISTORY_BYTES / (len.max(1) * 12)).max(2);
        let mut buf = if self.history.len() >= max_frames { self.history.pop_front().unwrap().1 } else { Vec::new() };
        buf.clear();
        let src = io.field(0);
        buf.extend((0..len).map(|i| src.get(i).copied().unwrap_or([0.0; 3])));
        self.history.push_back((now, buf));
        // Drop frames no tube can need any more (keep one older than the longest lag).
        while self.history.len() > 2 && self.history[1].0 < now - max_lag - 1e-6 {
            self.history.pop_front();
        }

        let f = io.field_out(0, len);
        for t in 0..tubes {
            let target = now - (ranks[t] as f64 * delay).min(MAX_LAG_S) + 1e-6;
            let frame = self.history.iter().rev().find(|(time, _)| *time <= target).unwrap_or(&self.history[0]);
            f[t * ppt..(t + 1) * ppt].copy_from_slice(&frame.1[t * ppt..(t + 1) * ppt]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Data, Layout};
    use serde_json::json;

    #[test]
    fn trails_fade_instead_of_cutting() {
        let layout = Layout { tubes: 1, pixels_per_tube: 1 };
        let mut t = Trails { buf: vec![] };
        let on = [Data::Field(vec![[1.0; 3]]), Data::Value(100.0)];
        let off = [Data::Field(vec![[0.0; 3]]), Data::Value(100.0)];
        run_once(&mut t, &on, json!({}), layout, 0.01, 0.0, 1);
        let o = run_once(&mut t, &off, json!({}), layout, 0.05, 0.0, 1);
        let Data::Field(f) = &o[0] else { panic!() };
        assert!((f[0][0] - 0.1).abs() < 0.005, "half the decay time = -20 dB: {}", f[0][0]);
    }

    #[test]
    fn ranks() {
        assert_eq!((0..5).map(|t| rank(2, t, 5)).collect::<Vec<_>>(), vec![2.0, 1.0, 0.0, 1.0, 2.0]);
        assert_eq!((0..4).map(|t| rank(2, t, 4)).collect::<Vec<_>>(), vec![1.0, 0.0, 0.0, 1.0]);
        assert_eq!((0..5).map(|t| rank(3, t, 5)).collect::<Vec<_>>(), vec![0.0, 1.0, 2.0, 1.0, 0.0]);
    }

    #[test]
    fn flash_ripples_left_to_right() {
        let layout = Layout { tubes: 3, pixels_per_tube: 1 };
        let mut d = TubeDelay { history: VecDeque::new() };
        let frame = |v: f32| [Data::Field(vec![[v; 3]; 3]), Data::Value(100.0)];
        let mut lit_at = vec![None; 3];
        for k in 0..40 {
            let v = if k == 5 { 1.0 } else { 0.0 };
            let o = run_once(&mut d, &frame(v), json!({}), layout, 0.01, k as f64 * 0.01, 1);
            let Data::Field(f) = &o[0] else { panic!() };
            for t in 0..3 {
                if f[t][0] > 0.0 {
                    lit_at[t] = Some(k);
                }
            }
        }
        assert_eq!(lit_at, vec![Some(5), Some(15), Some(25)]);
    }
}
