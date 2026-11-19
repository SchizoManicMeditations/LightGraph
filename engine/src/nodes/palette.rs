//! Palette: picks colors from a gradient, as one color and as a gradient over every tube.

use crate::node::*;
use crate::types::{hsv, Rgb, SocketType::*};

const PALETTES: &[&str] = &["Rainbow", "Sunset", "Ocean", "Fire", "Neon", "Ice", "Custom"];
const MODES: &[&str] = &["Blend", "Steps"];

/// Linear-RGB stops for the presets (Rainbow and Custom are handled separately).
const PRESETS: [[Rgb; 4]; 5] = [
    [[1.0, 0.1, 0.25], [1.0, 0.35, 0.02], [0.95, 0.75, 0.1], [0.45, 0.05, 0.6]],
    [[0.0, 0.15, 0.6], [0.0, 0.55, 0.9], [0.1, 0.9, 0.75], [0.02, 0.3, 0.45]],
    [[0.5, 0.0, 0.0], [1.0, 0.15, 0.0], [1.0, 0.5, 0.02], [1.0, 0.85, 0.35]],
    [[1.0, 0.0, 0.6], [0.1, 0.2, 1.0], [0.0, 1.0, 0.7], [0.75, 0.0, 1.0]],
    [[0.6, 0.85, 1.0], [0.1, 0.4, 1.0], [0.85, 0.9, 1.0], [0.2, 0.25, 0.9]],
];

pub fn def() -> NodeDef {
    NodeDef {
        kind: "palette",
        label: "Palette",
        category: "Values",
        description: "Picks a color from a palette at Position (wraps around). Each Step pulse jumps to the next \
                      color. Gradient paints the palette up every tube: Span = how much of it fits in one tube, \
                      Tube Offset shifts each tube along it. Custom uses colors A–D.",
        inputs: vec![
            value_in("position", "Position", 0.0, 0.0, 1.0, ""),
            trig_in("step", "Step"),
            value_in("span", "Span", 1.0, 0.0, 4.0, "×"),
            value_in("tube_offset", "Tube Offset", 0.0, 0.0, 1.0, ""),
            color_in("a", "A", [1.0, 0.0, 0.5]),
            color_in("b", "B", [0.0, 0.6, 1.0]),
            color_in("c", "C", [1.0, 0.6, 0.0]),
            color_in("d", "D", [0.5, 0.0, 1.0]),
        ],
        outputs: vec![out("color", "Color", Color), out("gradient", "Gradient", Field)],
        params: vec![enum_param("palette", "Palette", PALETTES), enum_param("mode", "Mode", MODES)],
        widgets: &[],
        make: || Box::new(Palette { steps: 0 }),
    }
}

struct Palette {
    steps: u32,
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Samples cyclic `stops` at x (any real; wraps). Steps mode holds each stop.
pub fn sample(stops: &[Rgb], x: f32, steps: bool) -> Rgb {
    let n = stops.len();
    let x = x.rem_euclid(1.0) * n as f32;
    let i = (x as usize).min(n - 1);
    if steps {
        stops[i]
    } else {
        lerp(stops[i], stops[(i + 1) % n], x - i as f32)
    }
}

impl Node for Palette {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let which = io.choice("palette", PALETTES);
        let steps = io.choice("mode", MODES) == 1;
        let stops: Vec<Rgb> = match which {
            0 => (0..6).map(|i| hsv(i as f32 / 6.0, 1.0, 1.0)).collect(),
            6 => vec![io.color(4), io.color(5), io.color(6), io.color(7)],
            k => PRESETS[k - 1].to_vec(),
        };
        let n = stops.len();
        self.steps = (self.steps + io.trig(1)) % n as u32;
        let base = io.value(0) + self.steps as f32 / n as f32;
        // Rainbow blends through hue for clean, saturated in-betweens.
        let pick = |x: f32| if which == 0 && !steps { hsv(x, 1.0, 1.0) } else { sample(&stops, x, steps) };
        io.set_color(0, pick(base));

        let (span, offset) = (io.value(2), io.value(3));
        let ppt = ctx.layout.pixels_per_tube;
        let f = io.field_out(1, ctx.layout.len());
        for (i, px) in f.iter_mut().enumerate() {
            let (t, p) = (i / ppt, i % ppt);
            *px = pick(base + t as f32 * offset + (p as f32 + 0.5) / ppt as f32 * span);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Data, Layout};
    use serde_json::json;

    #[test]
    fn sampling_wraps_and_steps() {
        let stops = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        assert_eq!(sample(&stops, 0.25, false), [0.5, 0.0, 0.5]);
        assert_eq!(sample(&stops, 1.25, false), [0.5, 0.0, 0.5]);
        assert_eq!(sample(&stops, -0.25, true), [0.0, 0.0, 1.0]);
    }

    #[test]
    fn step_advances_one_color() {
        let mut p = Palette { steps: 0 };
        let ins = |step| {
            let c = Data::Color([0.0; 3]);
            vec![Data::Value(0.0), Data::Trigger(step), Data::Value(1.0), Data::Value(0.0), c.clone(), c.clone(), c.clone(), c]
        };
        let params = json!({ "palette": "Fire", "mode": "Steps" });
        let layout = Layout { tubes: 1, pixels_per_tube: 4 };
        let o = run_once(&mut p, &ins(0), params.clone(), layout, 0.01, 0.0, 2);
        assert!(matches!(o[0], Data::Color(c) if c == PRESETS[2][0]));
        let o = run_once(&mut p, &ins(1), params.clone(), layout, 0.01, 0.0, 2);
        assert!(matches!(o[0], Data::Color(c) if c == PRESETS[2][1]));
        // Gradient with span 1 shows each of the 4 stops once over 4 pixels.
        let Data::Field(f) = &o[1] else { panic!() };
        assert_eq!(f[0], PRESETS[2][1]);
        assert_eq!(f[3], PRESETS[2][0]);
    }
}
