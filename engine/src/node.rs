//! The node API: how a node type is described (for the UI and the graph compiler) and how it runs.
//!
//! To add a node type: write a struct implementing [`Node`], describe it with a [`NodeDef`]
//! and add that def to `nodes::all()`. The UI builds itself from the registry, so nothing in
//! `ui/` needs to change unless the node wants a custom widget.

use serde_json::{json, Map, Value as Json};

use crate::types::{Data, Layout, OscMsg, Rgb, SocketType};

/// What an unconnected input uses instead of a wire. Shown in the UI as an inline control.
#[derive(Clone, Copy, Debug)]
pub enum Default {
    None,
    Value { v: f32, min: f32, max: f32, unit: &'static str },
    Color(Rgb),
}

pub struct InputDef {
    pub key: &'static str,
    pub label: &'static str,
    pub ty: SocketType,
    pub default: Default,
}

pub struct OutputDef {
    pub key: &'static str,
    pub label: &'static str,
    pub ty: SocketType,
}

pub enum ParamKind {
    Enum(&'static [&'static str]),
    Text,
    Number { min: f32, max: f32, step: f32 },
}

/// A node setting that is not a socket (a mode, an address, a host name...).
pub struct ParamDef {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
    pub default: Json,
}

pub struct NodeDef {
    pub kind: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub inputs: Vec<InputDef>,
    pub outputs: Vec<OutputDef>,
    pub params: Vec<ParamDef>,
    /// Extra UI widgets: "button" (sends a poke).
    pub widgets: &'static [&'static str],
    pub make: fn() -> Box<dyn Node>,
}

/// Shorthands for writing defs.
pub fn trig_in(key: &'static str, label: &'static str) -> InputDef {
    InputDef { key, label, ty: SocketType::Trigger, default: Default::None }
}
pub fn value_in(key: &'static str, label: &'static str, v: f32, min: f32, max: f32, unit: &'static str) -> InputDef {
    InputDef { key, label, ty: SocketType::Value, default: Default::Value { v, min, max, unit } }
}
pub fn color_in(key: &'static str, label: &'static str, c: Rgb) -> InputDef {
    InputDef { key, label, ty: SocketType::Color, default: Default::Color(c) }
}
pub fn field_in(key: &'static str, label: &'static str) -> InputDef {
    InputDef { key, label, ty: SocketType::Field, default: Default::None }
}
pub fn out(key: &'static str, label: &'static str, ty: SocketType) -> OutputDef {
    OutputDef { key, label, ty }
}
pub fn enum_param(key: &'static str, label: &'static str, options: &'static [&'static str]) -> ParamDef {
    ParamDef { key, label, kind: ParamKind::Enum(options), default: json!(options[0]) }
}
pub fn text_param(key: &'static str, label: &'static str, default: &str) -> ParamDef {
    ParamDef { key, label, kind: ParamKind::Text, default: json!(default) }
}
pub fn num_param(key: &'static str, label: &'static str, default: f32, min: f32, max: f32, step: f32) -> ParamDef {
    ParamDef { key, label, kind: ParamKind::Number { min, max, step }, default: json!(default) }
}

impl NodeDef {
    pub fn input_index(&self, key: &str) -> Option<usize> {
        self.inputs.iter().position(|i| i.key == key)
    }
    pub fn output_index(&self, key: &str) -> Option<usize> {
        self.outputs.iter().position(|o| o.key == key)
    }

    /// The registry entry the UI receives.
    pub fn to_json(&self) -> Json {
        let inputs: Vec<Json> = self
            .inputs
            .iter()
            .map(|i| {
                let mut o = json!({ "key": i.key, "label": i.label, "type": i.ty });
                match i.default {
                    Default::None => {}
                    Default::Value { v, min, max, unit } => {
                        o["default"] = json!(v);
                        o["min"] = json!(min);
                        o["max"] = json!(max);
                        o["unit"] = json!(unit);
                    }
                    Default::Color(c) => o["default"] = json!(c),
                }
                o
            })
            .collect();
        let outputs: Vec<Json> =
            self.outputs.iter().map(|o| json!({ "key": o.key, "label": o.label, "type": o.ty })).collect();
        let params: Vec<Json> = self
            .params
            .iter()
            .map(|p| {
                let mut o = json!({ "key": p.key, "label": p.label, "default": p.default });
                match &p.kind {
                    ParamKind::Enum(opts) => {
                        o["kind"] = json!("enum");
                        o["options"] = json!(opts);
                    }
                    ParamKind::Text => o["kind"] = json!("text"),
                    ParamKind::Number { min, max, step } => {
                        o["kind"] = json!("number");
                        o["min"] = json!(min);
                        o["max"] = json!(max);
                        o["step"] = json!(step);
                    }
                }
                o
            })
            .collect();
        json!({
            "type": self.kind, "label": self.label, "category": self.category,
            "description": self.description, "inputs": inputs, "outputs": outputs,
            "params": params, "widgets": self.widgets,
        })
    }
}

/// Per-tick context shared by all nodes.
pub struct Ctx<'a> {
    /// Seconds since the previous tick.
    pub dt: f32,
    /// Seconds since the engine started.
    pub time: f64,
    pub layout: Layout,
    /// OSC messages that arrived since the previous tick, oldest first.
    pub osc: &'a [OscMsg],
    /// What the tubes actually show this tick (output nodes write their slice here).
    pub stage: &'a mut [Rgb],
}

/// A node's inputs (already resolved: wire value or inline default), params and outputs.
pub struct Io<'a> {
    pub inputs: &'a [Data],
    pub params: &'a Map<String, Json>,
    pub outputs: &'a mut [Data],
}

impl<'a> Io<'a> {
    pub fn trig(&self, i: usize) -> u32 {
        match self.inputs.get(i) {
            Some(Data::Trigger(n)) => *n,
            _ => 0,
        }
    }
    pub fn value(&self, i: usize) -> f32 {
        match self.inputs.get(i) {
            Some(Data::Value(v)) if v.is_finite() => *v,
            _ => 0.0,
        }
    }
    pub fn color(&self, i: usize) -> Rgb {
        match self.inputs.get(i) {
            Some(Data::Color(c)) => *c,
            _ => [0.0; 3],
        }
    }
    pub fn field(&self, i: usize) -> &[Rgb] {
        match self.inputs.get(i) {
            Some(Data::Field(f)) => f,
            _ => &[],
        }
    }
    pub fn text(&self, key: &str) -> &str {
        self.params.get(key).and_then(|v| v.as_str()).unwrap_or("")
    }
    pub fn num(&self, key: &str) -> f32 {
        self.params.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32
    }
    /// Index of the selected option of an enum param (0 if missing/unknown).
    pub fn choice(&self, key: &str, options: &[&str]) -> usize {
        let s = self.text(key);
        options.iter().position(|o| *o == s).unwrap_or(0)
    }

    pub fn set_trig(&mut self, i: usize, n: u32) {
        self.outputs[i] = Data::Trigger(n);
    }
    pub fn set_value(&mut self, i: usize, v: f32) {
        self.outputs[i] = Data::Value(v);
    }
    pub fn set_color(&mut self, i: usize, c: Rgb) {
        self.outputs[i] = Data::Color(c);
    }
    /// The output field buffer, resized to the layout and ready to be overwritten.
    pub fn field_out(&mut self, i: usize, len: usize) -> &mut Vec<Rgb> {
        if !matches!(self.outputs[i], Data::Field(_)) {
            self.outputs[i] = Data::Field(Vec::new());
        }
        match &mut self.outputs[i] {
            Data::Field(f) => {
                f.resize(len, [0.0; 3]);
                f
            }
            _ => unreachable!(),
        }
    }
}

pub trait Node: Send {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx);
    /// The UI's button widget was pressed.
    fn poke(&mut self) {}
    /// One status line shown under the node in the UI (e.g. where an output is sending).
    fn status(&self) -> Option<String> {
        None
    }
    /// Output nodes only, after every node has processed and the master stage has been applied:
    /// turn your part of `frame.stage` into bytes and return the sum of all bytes (for the
    /// power limiter).
    fn encode(&mut self, _frame: &OutFrame) -> u64 {
        0
    }
    /// Output nodes only: send the encoded bytes, scaled by the power limiter (1 = unchanged).
    fn send(&mut self, _limit: f32) {}
}

/// The final picture handed to output nodes.
pub struct OutFrame<'a> {
    pub stage: &'a [Rgb],
    pub layout: Layout,
    /// Per tube: data enters at the top.
    pub flip: &'a [bool],
}

/// Test helper: runs one tick of a node and returns its outputs (sized like `outputs`).
#[cfg(test)]
pub fn run_once(node: &mut dyn Node, inputs: &[Data], params: Json, layout: Layout, dt: f32, time: f64, outputs: usize) -> Vec<Data> {
    let params = params.as_object().cloned().unwrap_or_default();
    let mut outs = vec![Data::Trigger(0); outputs];
    let mut stage = vec![[0.0; 3]; layout.len()];
    let mut ctx = Ctx { dt, time, layout, osc: &[], stage: &mut stage };
    node.process(&mut Io { inputs, params: &params, outputs: &mut outs }, &mut ctx);
    outs
}
