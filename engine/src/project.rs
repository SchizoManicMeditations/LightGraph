//! The project file: layout, frame rate, the graph and the editor view. Autosaved as JSON.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};

use crate::graph::{GraphDoc, LinkDoc, NodeDoc};
use crate::master::OutputSettings;
use crate::types::Layout;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(default = "version")]
    pub version: u32,
    #[serde(default)]
    pub layout: Layout,
    #[serde(default = "fps")]
    pub fps: f32,
    /// Master brightness, power limiter, white balance, flipped tubes.
    #[serde(default)]
    pub output: OutputSettings,
    #[serde(default)]
    pub graph: GraphDoc,
    /// Editor pan/zoom; opaque to the engine.
    #[serde(default)]
    pub view: Json,
}

fn version() -> u32 {
    1
}
fn fps() -> f32 {
    100.0
}

impl Project {
    /// Loads `path`, or creates the demo project there if it doesn't exist. A file that fails to
    /// parse is kept as `<path>.broken` and replaced by the demo.
    pub fn load_or_create(path: &Path) -> Project {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Project>(&text) {
                Ok(p) => return p,
                Err(e) => {
                    let backup = path.with_extension("json.broken");
                    eprintln!("! {} is not a valid project ({e}); moved it to {}", path.display(), backup.display());
                    let _ = std::fs::rename(path, &backup);
                }
            },
            Err(_) => println!("  creating demo project at {}", path.display()),
        }
        let p = Project::demo();
        if let Err(e) = p.save(path) {
            eprintln!("! could not write {}: {e}", path.display());
        }
        p
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap())?;
        std::fs::rename(&tmp, path)
    }

    /// Kick -> strobe, hats -> tube chase, overall level -> color-cycling fill, all mixed out.
    pub fn demo() -> Project {
        fn n(id: &str, kind: &str, x: f32, y: f32, params: Json) -> NodeDoc {
            let params: Map<String, Json> = params.as_object().cloned().unwrap_or_default();
            NodeDoc { id: id.into(), kind: kind.into(), x, y, params }
        }
        fn l(a: &str, ao: &str, b: &str, bi: &str) -> LinkDoc {
            LinkDoc { from: a.into(), from_socket: ao.into(), to: b.into(), to_socket: bi.into() }
        }
        let nodes = vec![
            n("ableton", "ableton_in", -780.0, -230.0, json!({ "channel": 1 })),
            n("lfo", "lfo", -780.0, 170.0, json!({ "rate": 0.05, "shape": "Saw" })),
            n("hue", "color", -470.0, 170.0, json!({ "saturation": 0.85 })),
            n("strobe", "strobe", -470.0, -400.0, json!({ "length": 35 })),
            n("chase", "tube_step", -470.0, -130.0, json!({ "color": [0.1, 0.8, 1.0], "decay": 220 })),
            n("fill", "fill", -150.0, 130.0, json!({ "origin": "Bottom" })),
            n("mix1", "mix", 150.0, -10.0, json!({ "mode": "Add", "amount": 0.8 })),
            n("mix2", "mix", 430.0, -170.0, json!({ "mode": "Max" })),
            n("out", "wled_out", 710.0, -170.0, json!({ "host": "127.0.0.1" })),
        ];
        let links = vec![
            l("ableton", "low_hit", "strobe", "pulse"),
            l("ableton", "high_hit", "chase", "step"),
            l("ableton", "low_env", "fill", "level"),
            l("lfo", "value", "hue", "hue"),
            l("hue", "color", "fill", "color"),
            l("fill", "light", "mix1", "a"),
            l("chase", "light", "mix1", "b"),
            l("mix1", "light", "mix2", "a"),
            l("strobe", "light", "mix2", "b"),
            l("mix2", "light", "out", "light"),
        ];
        Project {
            version: 1,
            layout: Layout::default(),
            fps: fps(),
            output: OutputSettings::default(),
            graph: GraphDoc { nodes, links },
            view: Json::Null, // the editor frames everything on first open
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Runtime;

    #[test]
    fn demo_project_loads_without_warnings() {
        let p = Project::demo();
        let mut rt = Runtime::new();
        rt.load(&p.graph, p.layout);
        assert!(rt.warnings.is_empty(), "{:?}", rt.warnings);
    }

    #[test]
    fn roundtrips_through_json() {
        let p = Project::demo();
        let text = serde_json::to_string(&p).unwrap();
        let q: Project = serde_json::from_str(&text).unwrap();
        assert_eq!(q.graph.nodes.len(), p.graph.nodes.len());
        assert_eq!(q.graph.links, p.graph.links);
    }
}
