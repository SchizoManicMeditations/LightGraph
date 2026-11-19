//! Small utility nodes: manual trigger, clock, LFO, envelope, math, color.

use std::f32::consts::TAU;

use crate::node::*;
use crate::types::{hsv, SocketType::*};

// ---------------------------------------------------------------- Button

pub fn button_def() -> NodeDef {
    NodeDef {
        kind: "button",
        label: "Button",
        category: "Inputs",
        description: "Fires a pulse when you click it. Handy for testing without audio.",
        inputs: vec![],
        outputs: vec![out("pulse", "Pulse", Trigger)],
        params: vec![],
        widgets: &["button"],
        make: || Box::new(Button { pending: 0 }),
    }
}

struct Button {
    pending: u32,
}

impl Node for Button {
    fn process(&mut self, io: &mut Io, _: &mut Ctx) {
        io.set_trig(0, std::mem::take(&mut self.pending));
    }
    fn poke(&mut self) {
        self.pending += 1;
    }
}

// ---------------------------------------------------------------- Clock

const DIVISIONS: &[&str] = &["1/4", "1/8", "1/16", "1/2", "1/1"];
const DIV_PER_BEAT: [f32; 5] = [1.0, 2.0, 4.0, 0.5, 0.25];

pub fn clock_def() -> NodeDef {
    NodeDef {
        kind: "clock",
        label: "Clock",
        category: "Time",
        description: "Free-running tempo clock. Tick fires every Division; Phase ramps 0→1 per Division.",
        inputs: vec![value_in("bpm", "BPM", 128.0, 20.0, 300.0, "bpm"), trig_in("reset", "Reset")],
        outputs: vec![out("tick", "Tick", Trigger), out("phase", "Phase", Value)],
        params: vec![enum_param("division", "Division", DIVISIONS)],
        widgets: &[],
        make: || Box::new(Clock { phase: 0.0, fire_next: true }),
    }
}

struct Clock {
    phase: f32,
    fire_next: bool,
}

impl Node for Clock {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        if io.trig(1) > 0 {
            self.phase = 0.0;
            self.fire_next = true;
        }
        let per_beat = DIV_PER_BEAT[io.choice("division", DIVISIONS)];
        let mut ticks = std::mem::take(&mut self.fire_next) as u32;
        self.phase += ctx.dt * io.value(0).clamp(1.0, 999.0) / 60.0 * per_beat;
        while self.phase >= 1.0 {
            self.phase -= 1.0;
            ticks += 1;
        }
        io.set_trig(0, ticks);
        io.set_value(1, self.phase);
    }
}

// ---------------------------------------------------------------- LFO

const SHAPES: &[&str] = &["Sine", "Triangle", "Saw", "Square"];

pub fn lfo_def() -> NodeDef {
    NodeDef {
        kind: "lfo",
        label: "LFO",
        category: "Time",
        description: "Oscillates between 0 and 1.",
        inputs: vec![value_in("rate", "Rate", 0.5, 0.01, 20.0, "Hz")],
        outputs: vec![out("value", "Value", Value)],
        params: vec![enum_param("shape", "Shape", SHAPES)],
        widgets: &[],
        make: || Box::new(Lfo { phase: 0.0 }),
    }
}

struct Lfo {
    phase: f32,
}

impl Node for Lfo {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        self.phase = (self.phase + ctx.dt * io.value(0).max(0.0)).fract();
        let p = self.phase;
        let v = match io.choice("shape", SHAPES) {
            0 => 0.5 - 0.5 * (p * TAU).cos(),
            1 => 1.0 - (2.0 * p - 1.0).abs(),
            2 => p,
            _ => (p < 0.5) as u32 as f32,
        };
        io.set_value(0, v);
    }
}

// ---------------------------------------------------------------- Envelope

pub fn envelope_def() -> NodeDef {
    NodeDef {
        kind: "envelope",
        label: "Envelope",
        category: "Time",
        description: "On each trigger, rises to Peak over Attack ms then decays to 0 over Decay ms.",
        inputs: vec![
            trig_in("trigger", "Trigger"),
            value_in("attack", "Attack", 0.0, 0.0, 2000.0, "ms"),
            value_in("decay", "Decay", 300.0, 1.0, 5000.0, "ms"),
            value_in("peak", "Peak", 1.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("value", "Value", Value)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Envelope { level: 0.0, target: 0.0, attacking: false }),
    }
}

struct Envelope {
    level: f32,
    target: f32,
    attacking: bool,
}

impl Node for Envelope {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        if io.trig(0) > 0 {
            self.target = io.value(3).max(0.0);
            self.attacking = true;
        }
        let attack_s = io.value(1).max(0.0) / 1000.0;
        let decay_s = io.value(2).max(1.0) / 1000.0;
        if self.attacking {
            if attack_s <= ctx.dt {
                self.level = self.target;
            } else {
                self.level += self.target * ctx.dt / attack_s;
            }
            if self.level >= self.target {
                self.level = self.target;
                self.attacking = false;
            }
        } else {
            // Exponential decay reaching -40 dB (1%) after `decay`.
            self.level *= (-4.6 * ctx.dt / decay_s).exp();
            if self.level < 1e-4 {
                self.level = 0.0;
            }
        }
        io.set_value(0, self.level);
    }
}

// ---------------------------------------------------------------- Math

const OPS: &[&str] = &["Multiply", "Add", "Subtract", "Max", "Min", "Power"];

pub fn math_def() -> NodeDef {
    NodeDef {
        kind: "math",
        label: "Math",
        category: "Values",
        description: "Combines two values.",
        inputs: vec![value_in("a", "A", 1.0, 0.0, 1.0, ""), value_in("b", "B", 1.0, 0.0, 1.0, "")],
        outputs: vec![out("value", "Value", Value)],
        params: vec![enum_param("op", "Operation", OPS)],
        widgets: &[],
        make: || Box::new(MathNode),
    }
}

struct MathNode;

impl Node for MathNode {
    fn process(&mut self, io: &mut Io, _: &mut Ctx) {
        let (a, b) = (io.value(0), io.value(1));
        let v = match io.choice("op", OPS) {
            0 => a * b,
            1 => a + b,
            2 => a - b,
            3 => a.max(b),
            4 => a.min(b),
            _ => a.max(0.0).powf(b),
        };
        io.set_value(0, if v.is_finite() { v } else { 0.0 });
    }
}

// ---------------------------------------------------------------- Color

pub fn color_def() -> NodeDef {
    NodeDef {
        kind: "color",
        label: "Color HSV",
        category: "Values",
        description: "Builds a color from hue, saturation and brightness (all 0-1). Wire an LFO into Hue to cycle.",
        inputs: vec![
            value_in("hue", "Hue", 0.6, 0.0, 1.0, ""),
            value_in("saturation", "Saturation", 1.0, 0.0, 1.0, ""),
            value_in("brightness", "Brightness", 1.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("color", "Color", Color)],
        params: vec![],
        widgets: &[],
        make: || Box::new(ColorNode),
    }
}

struct ColorNode;

impl Node for ColorNode {
    fn process(&mut self, io: &mut Io, _: &mut Ctx) {
        let c = hsv(io.value(0), io.value(1), io.value(2));
        io.set_color(0, c);
    }
}
