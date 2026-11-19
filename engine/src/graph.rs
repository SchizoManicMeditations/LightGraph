//! The graph document (what the UI edits and the project file stores) and the runtime that
//! compiles it into an evaluation order and runs one tick at a time.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use crate::master::{OutputMode, OutputSettings, Power};
use crate::node::{Ctx, Default, Io, Node, NodeDef, OutFrame};
use crate::nodes;
use crate::nodes::effects::parse_tubes;
use crate::types::{Data, Layout, OscMsg, Rgb, SocketType};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GraphDoc {
    pub nodes: Vec<NodeDoc>,
    pub links: Vec<LinkDoc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NodeDoc {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    /// Param values and inline input values, by key.
    #[serde(default)]
    pub params: Map<String, Json>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDoc {
    pub from: String,
    pub from_socket: String,
    pub to: String,
    pub to_socket: String,
}

enum Source {
    Link { inst: usize, output: usize },
    Inline,
}

struct Inst {
    id: String,
    def: &'static NodeDef,
    node: Box<dyn Node>,
    params: Map<String, Json>,
    sources: Vec<Source>,
    inputs: Vec<Data>,
    outputs: Vec<Data>,
    /// Trigger fires per output since the monitor was last read.
    fired: Vec<u32>,
}

pub struct Runtime {
    insts: Vec<Inst>,
    pub stage: Vec<Rgb>,
    pub warnings: Vec<String>,
    /// Master output settings and mode, applied after the graph (see `master.rs`).
    pub output: OutputSettings,
    pub mode: OutputMode,
    /// What the power limiter saw on the last tick.
    pub power: Power,
}

impl Runtime {
    pub fn new() -> Runtime {
        Runtime {
            insts: Vec::new(),
            stage: Vec::new(),
            warnings: Vec::new(),
            output: OutputSettings::default(),
            mode: OutputMode::Live,
            power: Power { amps: 0.0, scale: 1.0 },
        }
    }

    /// Rebuilds from a document. Nodes whose id and type are unchanged keep their running state.
    pub fn load(&mut self, doc: &GraphDoc, layout: Layout) {
        let mut old: HashMap<String, Inst> = self.insts.drain(..).map(|i| (i.id.clone(), i)).collect();
        let mut warnings = Vec::new();

        // Instances, in document order for now.
        let mut insts: Vec<Inst> = Vec::new();
        for nd in &doc.nodes {
            let Some(def) = nodes::find(&nd.kind) else {
                warnings.push(format!("unknown node type '{}' ({})", nd.kind, nd.id));
                continue;
            };
            if insts.iter().any(|i| i.id == nd.id) {
                warnings.push(format!("duplicate node id {}", nd.id));
                continue;
            }
            let node = match old.remove(&nd.id) {
                Some(prev) if prev.def.kind == def.kind => prev.node,
                _ => (def.make)(),
            };
            insts.push(Inst {
                id: nd.id.clone(),
                def,
                node,
                params: with_defaults(def, &nd.params),
                sources: def.inputs.iter().map(|_| Source::Inline).collect(),
                inputs: Vec::new(),
                outputs: def.outputs.iter().map(|o| Data::empty(o.ty, layout)).collect(),
                fired: vec![0; def.outputs.len()],
            });
        }

        // Valid links -> edges (src inst, src output, dst inst, dst input).
        let index: HashMap<&str, usize> = insts.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
        let mut edges = Vec::new();
        for l in &doc.links {
            let (Some(&s), Some(&d)) = (index.get(l.from.as_str()), index.get(l.to.as_str())) else {
                continue;
            };
            let (Some(o), Some(i)) = (insts[s].def.output_index(&l.from_socket), insts[d].def.input_index(&l.to_socket))
            else {
                warnings.push(format!("link {}.{} -> {}.{}: no such socket", l.from, l.from_socket, l.to, l.to_socket));
                continue;
            };
            if insts[s].def.outputs[o].ty != insts[d].def.inputs[i].ty {
                warnings.push(format!("link {}.{} -> {}.{}: type mismatch", l.from, l.from_socket, l.to, l.to_socket));
                continue;
            }
            // One wire per input: the last one wins.
            edges.retain(|e: &(usize, usize, usize, usize)| !(e.2 == d && e.3 == i));
            edges.push((s, o, d, i));
        }

        // Topological order (Kahn). Nodes left over sit on a cycle and are dropped.
        let n = insts.len();
        let mut indegree = vec![0usize; n];
        for e in &edges {
            indegree[e.2] += 1;
        }
        let mut order: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
        let mut k = 0;
        while k < order.len() {
            let s = order[k];
            for e in edges.iter().filter(|e| e.0 == s) {
                indegree[e.2] -= 1;
                if indegree[e.2] == 0 {
                    order.push(e.2);
                }
            }
            k += 1;
        }
        if order.len() < n {
            for i in (0..n).filter(|i| !order.contains(i)) {
                warnings.push(format!("node {} is part of a cycle and was skipped", insts[i].id));
            }
        }
        let mut position = vec![usize::MAX; n];
        for (p, &i) in order.iter().enumerate() {
            position[i] = p;
        }
        for &(s, o, d, i) in &edges {
            if position[s] != usize::MAX && position[d] != usize::MAX {
                insts[d].sources[i] = Source::Link { inst: position[s], output: o };
            }
        }
        let mut slots: Vec<Option<Inst>> = insts.into_iter().map(Some).collect();
        self.insts = order.iter().map(|&i| slots[i].take().unwrap()).collect();
        self.warnings = warnings;
    }

    pub fn set_param(&mut self, node: &str, key: &str, value: Json) {
        if let Some(inst) = self.insts.iter_mut().find(|i| i.id == node) {
            inst.params.insert(key.to_string(), value);
        }
    }

    pub fn poke(&mut self, node: &str) {
        if let Some(inst) = self.insts.iter_mut().find(|i| i.id == node) {
            inst.node.poke();
        }
    }

    /// Runs every node once, in order. Output nodes write what the tubes show into `stage`.
    pub fn tick(&mut self, dt: f32, time: f64, layout: Layout, osc: &[OscMsg]) {
        self.stage.clear();
        self.stage.resize(layout.len(), [0.0; 3]);
        for k in 0..self.insts.len() {
            let (done, rest) = self.insts.split_at_mut(k);
            let inst = &mut rest[0];
            inst.inputs.clear();
            for (i, src) in inst.sources.iter().enumerate() {
                let def = &inst.def.inputs[i];
                let data = match src {
                    Source::Link { inst: s, output } => done[*s].outputs[*output].clone(),
                    Source::Inline => inline_value(def.ty, def.default, inst.params.get(def.key), layout),
                };
                inst.inputs.push(data);
            }
            let mut ctx = Ctx { dt, time, layout, osc, stage: &mut self.stage };
            let mut io = Io { inputs: &inst.inputs, params: &inst.params, outputs: &mut inst.outputs };
            inst.node.process(&mut io, &mut ctx);
            for (o, data) in inst.outputs.iter().enumerate() {
                if let Data::Trigger(n) = data {
                    inst.fired[o] += n;
                }
            }
        }
        self.finish(layout);
    }

    /// Master stage: brightness / white balance / blackout, then encode, limit and send.
    fn finish(&mut self, layout: Layout) {
        let gain = self.output.gain(self.mode);
        if gain != [1.0; 3] {
            for px in &mut self.stage {
                for c in 0..3 {
                    px[c] *= gain[c];
                }
            }
        }
        let flip = parse_tubes(&self.output.flip, layout.tubes);
        let frame = OutFrame { stage: &self.stage, layout, flip: &flip };
        let bytes: u64 = self.insts.iter_mut().map(|i| i.node.encode(&frame)).sum();
        self.power = self.output.limit(bytes);
        let limit = self.power.scale;
        if limit < 1.0 {
            // Outputs scale their PWM bytes linearly; show the preview roughly as bright as that.
            let k = limit.powf(1.0 / 2.2);
            self.stage.iter_mut().for_each(|px| *px = px.map(|v| v * k));
        }
        if self.mode != OutputMode::Release {
            for inst in &mut self.insts {
                inst.node.send(limit);
            }
        }
    }

    /// Live values for the UI: {node id: {"out": {socket: value}, "status": "..."}}.
    /// Trigger outputs report how many times they fired since the last call.
    pub fn monitor(&mut self) -> Json {
        let mut all = Map::new();
        for inst in &mut self.insts {
            let mut outs = Map::new();
            for (o, def) in inst.def.outputs.iter().enumerate() {
                let v = match &inst.outputs[o] {
                    Data::Trigger(_) => json!(std::mem::take(&mut inst.fired[o])),
                    Data::Value(v) => json!((v * 1000.0).round() / 1000.0),
                    Data::Color(c) => json!(c),
                    Data::Field(_) => continue,
                };
                outs.insert(def.key.to_string(), v);
            }
            let mut entry = json!({ "out": outs });
            if let Some(s) = inst.node.status() {
                entry["status"] = json!(s);
            }
            all.insert(inst.id.clone(), entry);
        }
        Json::Object(all)
    }
}

/// The node's stored params with every missing param / inline input filled from the def.
fn with_defaults(def: &NodeDef, stored: &Map<String, Json>) -> Map<String, Json> {
    let mut m = stored.clone();
    for p in &def.params {
        m.entry(p.key).or_insert_with(|| p.default.clone());
    }
    for i in &def.inputs {
        match i.default {
            Default::Value { v, .. } => {
                m.entry(i.key).or_insert(json!(v));
            }
            Default::Color(c) => {
                m.entry(i.key).or_insert(json!(c));
            }
            Default::None => {}
        }
    }
    m
}

fn inline_value(ty: SocketType, default: Default, stored: Option<&Json>, layout: Layout) -> Data {
    match ty {
        SocketType::Value => {
            let fallback = if let Default::Value { v, .. } = default { v } else { 0.0 };
            Data::Value(stored.and_then(Json::as_f64).map(|v| v as f32).unwrap_or(fallback))
        }
        SocketType::Color => {
            let fallback = if let Default::Color(c) = default { c } else { [0.0; 3] };
            let c = stored
                .and_then(Json::as_array)
                .filter(|a| a.len() == 3)
                .map(|a| [0, 1, 2].map(|k| a[k].as_f64().unwrap_or(0.0) as f32))
                .unwrap_or(fallback);
            Data::Color(c)
        }
        other => Data::empty(other, layout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, kind: &str) -> NodeDoc {
        NodeDoc { id: id.into(), kind: kind.into(), x: 0.0, y: 0.0, params: Map::new() }
    }
    fn link(a: &str, ao: &str, b: &str, bi: &str) -> LinkDoc {
        LinkDoc { from: a.into(), from_socket: ao.into(), to: b.into(), to_socket: bi.into() }
    }

    #[test]
    fn button_drives_strobe_into_stage() {
        let layout = Layout { tubes: 2, pixels_per_tube: 4 };
        let doc = GraphDoc {
            // Deliberately out of order: the output first.
            nodes: vec![node("out", "wled_out"), node("s", "strobe"), node("b", "button")],
            links: vec![link("b", "pulse", "s", "pulse"), link("s", "light", "out", "light")],
        };
        let mut rt = Runtime::new();
        rt.load(&doc, layout);
        assert!(rt.warnings.is_empty(), "{:?}", rt.warnings);
        rt.set_param("out", "host", json!(""));
        rt.tick(0.01, 0.0, layout, &[]);
        assert_eq!(rt.stage[0], [0.0; 3]);
        rt.poke("b");
        rt.tick(0.01, 0.01, layout, &[]);
        assert_eq!(rt.stage[7], [1.0; 3]);
        let mon = rt.monitor();
        assert_eq!(mon["b"]["out"]["pulse"], json!(1));
        assert_eq!(rt.monitor()["b"]["out"]["pulse"], json!(0));
    }

    #[test]
    fn osc_hit_reaches_strobe() {
        let layout = Layout { tubes: 1, pixels_per_tube: 2 };
        let doc = GraphDoc {
            nodes: vec![node("a", "ableton_in"), node("s", "strobe"), node("o", "wled_out")],
            links: vec![link("a", "low_hit", "s", "pulse"), link("s", "light", "o", "light")],
        };
        let mut rt = Runtime::new();
        rt.load(&doc, layout);
        rt.set_param("o", "host", json!(""));
        let osc = [OscMsg { addr: "/lg/1/hit/low".into(), args: vec![0.8] }];
        rt.tick(0.01, 0.0, layout, &osc);
        assert_eq!(rt.stage[0], [1.0; 3]);
        // Let the 40 ms flash run out (it shows on the tick after the hit, then stops).
        rt.tick(0.1, 0.1, layout, &[]);
        rt.tick(0.1, 0.2, layout, &[]);
        assert_eq!(rt.stage[0], [0.0; 3]);
        // A hit on another channel is ignored.
        let osc = [OscMsg { addr: "/lg/2/hit/low".into(), args: vec![0.8] }];
        rt.tick(0.01, 0.21, layout, &osc);
        assert_eq!(rt.stage[0], [0.0; 3]);
    }

    #[test]
    fn cycles_and_bad_links_are_reported() {
        let layout = Layout::default();
        let doc = GraphDoc {
            nodes: vec![node("m1", "mix"), node("m2", "mix"), node("c", "color")],
            links: vec![
                link("m1", "light", "m2", "a"),
                link("m2", "light", "m1", "a"),
                link("c", "color", "m1", "b"),
            ],
        };
        let mut rt = Runtime::new();
        rt.load(&doc, layout);
        assert_eq!(rt.warnings.len(), 3, "{:?}", rt.warnings);
        rt.tick(0.01, 0.0, layout, &[]);
    }

    #[test]
    fn state_survives_reload() {
        let layout = Layout { tubes: 1, pixels_per_tube: 1 };
        let doc = GraphDoc {
            nodes: vec![node("b", "button"), node("s", "strobe"), node("o", "wled_out")],
            links: vec![link("b", "pulse", "s", "pulse"), link("s", "light", "o", "light")],
        };
        let mut rt = Runtime::new();
        rt.load(&doc, layout);
        rt.set_param("s", "mode", json!("Toggle"));
        rt.set_param("o", "host", json!(""));
        rt.poke("b");
        rt.tick(0.01, 0.0, layout, &[]);
        let mut doc2 = doc.clone();
        doc2.nodes[1].params.insert("mode".into(), json!("Toggle"));
        doc2.nodes[2].params.insert("host".into(), json!(""));
        rt.load(&doc2, layout);
        rt.tick(0.01, 0.01, layout, &[]);
        assert_eq!(rt.stage[0], [1.0; 3], "toggle state was lost on reload");
    }

    #[test]
    fn master_stage_limits_and_blacks_out() {
        let layout = Layout { tubes: 1, pixels_per_tube: 10 };
        let doc = GraphDoc {
            nodes: vec![node("s", "solid"), node("o", "wled_out")],
            links: vec![link("s", "light", "o", "light")],
        };
        let mut rt = Runtime::new();
        rt.load(&doc, layout);
        rt.set_param("o", "host", json!(""));
        rt.set_param("s", "color", json!([1.0, 1.0, 1.0]));
        rt.output.ma_per_pixel = 20.0;
        rt.tick(0.01, 0.0, layout, &[]);
        assert!((rt.power.amps - 0.2).abs() < 1e-4, "{:?}", rt.power);
        assert_eq!(rt.power.scale, 1.0);

        rt.output.max_amps = 0.1;
        rt.tick(0.01, 0.01, layout, &[]);
        assert!((rt.power.scale - 0.5).abs() < 1e-4);
        assert!(rt.stage[0][0] < 1.0, "preview should show the limited output");

        rt.output.max_amps = 0.0;
        rt.output.master = 0.5;
        rt.output.white = [1.0, 1.0, 0.0];
        rt.tick(0.01, 0.02, layout, &[]);
        assert_eq!(rt.stage[0], [0.5, 0.5, 0.0]);

        rt.mode = OutputMode::Blackout;
        rt.tick(0.01, 0.03, layout, &[]);
        assert_eq!(rt.stage[0], [0.0; 3]);
        assert_eq!(rt.power.amps, 0.0);
    }
}
