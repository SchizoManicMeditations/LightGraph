//! Strobe: lights every pixel on a pulse.
//!
//! Flash:  each pulse turns the light on for Length ms (a new pulse restarts it).
//! Toggle: each pulse flips the light on/off.

use crate::node::*;
use crate::types::{scale, SocketType::*};

const MODES: &[&str] = &["Flash", "Toggle"];

pub fn def() -> NodeDef {
    NodeDef {
        kind: "strobe",
        label: "Strobe",
        category: "Effects",
        description: "Turns the light on with each pulse. Flash: on for Length ms. Toggle: each pulse flips it.",
        inputs: vec![
            trig_in("pulse", "Pulse"),
            color_in("color", "Color", [1.0, 1.0, 1.0]),
            value_in("length", "Length", 40.0, 5.0, 1000.0, "ms"),
            value_in("intensity", "Intensity", 1.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("light", "Light", Field), out("gate", "Gate", Value)],
        params: vec![enum_param("mode", "Mode", MODES)],
        widgets: &[],
        make: || Box::new(Strobe::default()),
    }
}

#[derive(Default)]
pub struct Strobe {
    /// Flash mode: milliseconds of light left.
    remaining_ms: f32,
    /// Toggle mode: current state.
    toggled: bool,
}

impl Node for Strobe {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let pulses = io.trig(0);
        let on = match io.choice("mode", MODES) {
            0 => {
                if pulses > 0 {
                    self.remaining_ms = io.value(2).max(1.0);
                }
                // Check before counting down, so even a flash shorter than one tick shows a frame.
                let on = self.remaining_ms > 0.0;
                self.remaining_ms -= ctx.dt * 1000.0;
                on
            }
            _ => {
                if pulses % 2 == 1 {
                    self.toggled = !self.toggled;
                }
                self.toggled
            }
        };
        let level = if on { io.value(3).clamp(0.0, 1.0) } else { 0.0 };
        let c = scale(io.color(1), level);
        let len = ctx.layout.len();
        io.field_out(0, len).fill(c);
        io.set_value(1, if on { 1.0 } else { 0.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Data, Layout};
    use serde_json::{json, Map};

    fn tick(s: &mut Strobe, pulse: u32, mode: &str, length_ms: f32, dt: f32) -> f32 {
        let inputs = vec![
            Data::Trigger(pulse),
            Data::Color([1.0, 0.5, 0.0]),
            Data::Value(length_ms),
            Data::Value(1.0),
        ];
        let mut params = Map::new();
        params.insert("mode".into(), json!(mode));
        let layout = Layout { tubes: 2, pixels_per_tube: 3 };
        let mut outputs = vec![Data::Field(vec![]), Data::Value(0.0)];
        let mut stage = vec![[0.0; 3]; layout.len()];
        let mut ctx = Ctx { dt, time: 0.0, layout, osc: &[], stage: &mut stage };
        s.process(&mut Io { inputs: &inputs, params: &params, outputs: &mut outputs }, &mut ctx);
        match &outputs[0] {
            Data::Field(f) => {
                assert_eq!(f.len(), 6);
                f[0][0]
            }
            _ => panic!("no field"),
        }
    }

    #[test]
    fn flash_lasts_length_then_stops() {
        let mut s = Strobe::default();
        let dt = 0.01;
        assert_eq!(tick(&mut s, 1, "Flash", 30.0, dt), 1.0);
        assert_eq!(tick(&mut s, 0, "Flash", 30.0, dt), 1.0);
        assert_eq!(tick(&mut s, 0, "Flash", 30.0, dt), 1.0);
        assert_eq!(tick(&mut s, 0, "Flash", 30.0, dt), 0.0);
    }

    #[test]
    fn flash_shorter_than_a_tick_still_shows_one_frame() {
        let mut s = Strobe::default();
        assert_eq!(tick(&mut s, 1, "Flash", 5.0, 0.01), 1.0);
        assert_eq!(tick(&mut s, 0, "Flash", 5.0, 0.01), 0.0);
    }

    #[test]
    fn toggle_flips_per_pulse() {
        let mut s = Strobe::default();
        assert_eq!(tick(&mut s, 1, "Toggle", 30.0, 0.01), 1.0);
        assert_eq!(tick(&mut s, 0, "Toggle", 30.0, 0.01), 1.0);
        assert_eq!(tick(&mut s, 1, "Toggle", 30.0, 0.01), 0.0);
        assert_eq!(tick(&mut s, 2, "Toggle", 30.0, 0.01), 0.0);
    }
}
