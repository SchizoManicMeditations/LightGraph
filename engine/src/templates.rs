//! Templates: ready-wired groups of nodes the editor inserts from Shift+A → Templates.
//!
//! Each is a small graph in the project's own format plus `output` (the node/socket whose light
//! the editor wires into a free WLED Out, if there is one). Ableton In nodes are reused when the
//! graph already has one on the same channel. Positions are relative; the editor places the
//! group at the cursor.

use std::sync::OnceLock;

use serde_json::{json, Value as Json};

pub fn all() -> &'static [Json] {
    static T: OnceLock<Vec<Json>> = OnceLock::new();
    T.get_or_init(|| {
        vec![
            json!({
                "key": "kick_flash", "label": "Kick Flash",
                "description": "Every kick flashes all tubes in the next palette color.",
                "nodes": [
                    { "id": "ab", "type": "ableton_in", "x": 0, "y": 0, "params": { "channel": 1 } },
                    { "id": "env", "type": "envelope", "x": 320, "y": 0, "params": { "decay": 250 } },
                    { "id": "pal", "type": "palette", "x": 320, "y": 200, "params": { "palette": "Neon", "mode": "Steps" } },
                    { "id": "solid", "type": "solid", "x": 640, "y": 60, "params": {} }
                ],
                "links": [
                    { "from": "ab", "fromSocket": "low_hit", "to": "env", "toSocket": "trigger" },
                    { "from": "ab", "fromSocket": "low_hit", "to": "pal", "toSocket": "step" },
                    { "from": "env", "fromSocket": "value", "to": "solid", "toSocket": "brightness" },
                    { "from": "pal", "fromSocket": "color", "to": "solid", "toSocket": "color" }
                ],
                "output": { "node": "solid", "socket": "light" }
            }),
            json!({
                "key": "rainstorm", "label": "Rainstorm",
                "description": "Hi-hats spawn rain, the bass speeds it up, and one kick in four throws lightning.",
                "nodes": [
                    { "id": "ab", "type": "ableton_in", "x": 0, "y": 0, "params": { "channel": 1 } },
                    { "id": "spd", "type": "math", "x": 320, "y": 220, "params": { "op": "Add", "b": 0.6 } },
                    { "id": "ch", "type": "chance", "x": 320, "y": -40, "params": { "chance": 0.25 } },
                    { "id": "rain", "type": "rain", "x": 640, "y": -60,
                      "params": { "rate": 3, "tail": 12, "color": [0.2, 0.45, 1.0] } },
                    { "id": "lt", "type": "lightning", "x": 640, "y": 330, "params": { "spread": 0.2 } },
                    { "id": "mix", "type": "mix", "x": 960, "y": 100, "params": { "mode": "Add" } },
                    { "id": "tr", "type": "trails", "x": 1240, "y": 100, "params": { "decay": 200 } }
                ],
                "links": [
                    { "from": "ab", "fromSocket": "high_hit", "to": "rain", "toSocket": "spawn" },
                    { "from": "ab", "fromSocket": "low_env", "to": "spd", "toSocket": "a" },
                    { "from": "spd", "fromSocket": "value", "to": "rain", "toSocket": "speed" },
                    { "from": "ab", "fromSocket": "low_hit", "to": "ch", "toSocket": "trigger" },
                    { "from": "ch", "fromSocket": "pass", "to": "lt", "toSocket": "strike" },
                    { "from": "rain", "fromSocket": "light", "to": "mix", "toSocket": "a" },
                    { "from": "lt", "fromSocket": "light", "to": "mix", "toSocket": "b" },
                    { "from": "mix", "fromSocket": "light", "to": "tr", "toSocket": "light" }
                ],
                "output": { "node": "tr", "socket": "light" }
            }),
            json!({
                "key": "hat_sparkle", "label": "Hat Sparkle",
                "description": "Hi-hat level drives a twinkle field that slowly drifts through the Ocean palette.",
                "nodes": [
                    { "id": "ab", "type": "ableton_in", "x": 0, "y": 0, "params": { "channel": 1 } },
                    { "id": "lfo", "type": "lfo", "x": 0, "y": 340, "params": { "rate": 0.03 } },
                    { "id": "pal", "type": "palette", "x": 320, "y": 240, "params": { "palette": "Ocean" } },
                    { "id": "sh", "type": "shimmer", "x": 640, "y": 0,
                      "params": { "style": "Twinkle", "decay": 500, "whiteness": 0.4 } }
                ],
                "links": [
                    { "from": "ab", "fromSocket": "high_env", "to": "sh", "toSocket": "density" },
                    { "from": "lfo", "fromSocket": "value", "to": "pal", "toSocket": "position" },
                    { "from": "pal", "fromSocket": "color", "to": "sh", "toSocket": "color" }
                ],
                "output": { "node": "sh", "socket": "light" }
            }),
            json!({
                "key": "snare_ripple", "label": "Snare Ripple",
                "description": "Most snares send a pink flash rippling out from the center tube.",
                "nodes": [
                    { "id": "ab", "type": "ableton_in", "x": 0, "y": 0, "params": { "channel": 1 } },
                    { "id": "ch", "type": "chance", "x": 320, "y": 0, "params": { "chance": 0.8 } },
                    { "id": "st", "type": "strobe", "x": 640, "y": 0,
                      "params": { "length": 60, "color": [1.0, 0.2, 0.6] } },
                    { "id": "td", "type": "tube_delay", "x": 960, "y": 0, "params": { "order": "Center Out", "delay": 70 } },
                    { "id": "tr", "type": "trails", "x": 1240, "y": 0, "params": { "decay": 250 } }
                ],
                "links": [
                    { "from": "ab", "fromSocket": "mid_hit", "to": "ch", "toSocket": "trigger" },
                    { "from": "ch", "fromSocket": "pass", "to": "st", "toSocket": "pulse" },
                    { "from": "st", "fromSocket": "light", "to": "td", "toSocket": "light" },
                    { "from": "td", "fromSocket": "light", "to": "tr", "toSocket": "light" }
                ],
                "output": { "node": "tr", "socket": "light" }
            }),
            json!({
                "key": "drop_bomb", "label": "Drop Bomb",
                "description": "Sparkle builds through a breakdown; the drop hits with a white flash and a new palette color.",
                "nodes": [
                    { "id": "ab", "type": "ableton_in", "x": 0, "y": 0, "params": { "channel": 1 } },
                    { "id": "dd", "type": "drop_detector", "x": 320, "y": 0, "params": {} },
                    { "id": "st", "type": "strobe", "x": 640, "y": -160, "params": { "length": 500 } },
                    { "id": "pal", "type": "palette", "x": 640, "y": 140, "params": { "palette": "Neon", "mode": "Steps" } },
                    { "id": "sh", "type": "shimmer", "x": 960, "y": 140, "params": { "whiteness": 0.6 } },
                    { "id": "mix", "type": "mix", "x": 1240, "y": 0, "params": { "mode": "Add" } }
                ],
                "links": [
                    { "from": "ab", "fromSocket": "low_env", "to": "dd", "toSocket": "level" },
                    { "from": "dd", "fromSocket": "drop", "to": "st", "toSocket": "pulse" },
                    { "from": "dd", "fromSocket": "drop", "to": "pal", "toSocket": "step" },
                    { "from": "dd", "fromSocket": "breakdown", "to": "sh", "toSocket": "density" },
                    { "from": "pal", "fromSocket": "color", "to": "sh", "toSocket": "color" },
                    { "from": "sh", "fromSocket": "light", "to": "mix", "toSocket": "a" },
                    { "from": "st", "fromSocket": "light", "to": "mix", "toSocket": "b" }
                ],
                "output": { "node": "mix", "socket": "light" }
            }),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{GraphDoc, Runtime};
    use crate::nodes;
    use crate::types::Layout;

    #[test]
    fn every_template_loads_cleanly() {
        for t in all() {
            let name = t["key"].as_str().unwrap();
            let doc: GraphDoc = serde_json::from_value(json!({ "nodes": t["nodes"], "links": t["links"] }))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            for n in &doc.nodes {
                let def = nodes::find(&n.kind).unwrap_or_else(|| panic!("{name}: unknown type {}", n.kind));
                for key in n.params.keys() {
                    let known = def.params.iter().any(|p| p.key == key) || def.inputs.iter().any(|i| i.key == key);
                    assert!(known, "{name}: {} has no param/input '{key}'", n.kind);
                }
            }
            let out = &t["output"];
            let node = doc.nodes.iter().find(|n| n.id == out["node"]).expect("output node");
            assert!(nodes::find(&node.kind).unwrap().output_index(out["socket"].as_str().unwrap()).is_some());

            let mut rt = Runtime::new();
            let layout = Layout::default();
            rt.load(&doc, layout);
            assert!(rt.warnings.is_empty(), "{name}: {:?}", rt.warnings);
            for k in 0..50 {
                rt.tick(0.01, k as f64 * 0.01, layout, &[]);
            }
        }
    }
}
