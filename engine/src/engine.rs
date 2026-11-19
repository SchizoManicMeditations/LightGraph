//! The engine thread: applies edits, drains OSC, ticks the graph at a fixed rate and publishes
//! preview frames, live socket values and status to the UI.

use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value as Json};
use tokio::sync::broadcast;

use crate::graph::{GraphDoc, Runtime};
use crate::master::{OutputMode, OutputSettings};
use crate::osc::OscStats;
use crate::project::Project;
use crate::types::{Layout, OscMsg};

pub enum Cmd {
    Graph(GraphDoc),
    Param { node: String, key: String, value: Json },
    Poke(String),
    Layout(Layout),
    Fps(f32),
    Output(OutputSettings),
    Mode(OutputMode),
}

/// What the engine publishes. Frames are binary: [1, tubes u16 LE, pixels/tube u16 LE, RGB...].
#[derive(Clone)]
pub enum Out {
    Frame(Arc<Vec<u8>>),
    Text(Arc<str>),
}

const PREVIEW_HZ: f64 = 60.0;
const MONITOR_HZ: f64 = 30.0;
const STATUS_HZ: f64 = 4.0;

pub fn spawn(
    project: &Project,
    cmds: Receiver<Cmd>,
    osc_rx: Receiver<OscMsg>,
    out: broadcast::Sender<Out>,
    osc_stats: Arc<OscStats>,
) {
    let mut layout = project.layout.clamped();
    let mut fps = project.fps.clamp(10.0, 240.0);
    let mut rt = Runtime::new();
    rt.output = project.output.clone();
    rt.load(&project.graph, layout);
    let mut graph = project.graph.clone();

    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || {
            let start = Instant::now();
            let mut last = start;
            let mut next_tick = start;
            let (mut next_preview, mut next_monitor, mut next_status) = (start, start, start);
            let mut osc = Vec::new();
            let mut ticks = 0u64;
            let mut last_osc_count = 0u64;
            let mut status_window = start;

            loop {
                // 1. Edits from the UI.
                while let Ok(cmd) = cmds.try_recv() {
                    match cmd {
                        Cmd::Graph(g) => {
                            rt.load(&g, layout);
                            graph = g;
                        }
                        Cmd::Param { node, key, value } => rt.set_param(&node, &key, value),
                        Cmd::Poke(node) => rt.poke(&node),
                        Cmd::Layout(l) => {
                            layout = l.clamped();
                            rt.load(&graph, layout);
                        }
                        Cmd::Fps(f) => fps = f.clamp(10.0, 240.0),
                        Cmd::Output(o) => rt.output = o,
                        Cmd::Mode(m) => rt.mode = m,
                    }
                }

                // 2. OSC that arrived since the last tick.
                osc.clear();
                while let Ok(m) = osc_rx.try_recv() {
                    osc.push(m);
                }

                // 3. Run the graph.
                let now = Instant::now();
                let dt = (now - last).as_secs_f32().min(0.1);
                last = now;
                rt.tick(dt, (now - start).as_secs_f64(), layout, &osc);
                ticks += 1;

                // 4. Publish (only if someone is listening).
                if out.receiver_count() > 0 {
                    if now >= next_preview {
                        next_preview = now + Duration::from_secs_f64(1.0 / PREVIEW_HZ);
                        let mut frame = Vec::with_capacity(5 + rt.stage.len() * 3);
                        frame.push(1u8);
                        frame.extend_from_slice(&(layout.tubes as u16).to_le_bytes());
                        frame.extend_from_slice(&(layout.pixels_per_tube as u16).to_le_bytes());
                        for c in &rt.stage {
                            frame.extend(c.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8));
                        }
                        let _ = out.send(Out::Frame(Arc::new(frame)));
                    }
                    if now >= next_monitor {
                        next_monitor = now + Duration::from_secs_f64(1.0 / MONITOR_HZ);
                        let msg = json!({ "type": "monitor", "nodes": rt.monitor() });
                        let _ = out.send(Out::Text(msg.to_string().into()));
                    }
                }
                if now >= next_status {
                    next_status = now + Duration::from_secs_f64(1.0 / STATUS_HZ);
                    let secs = (now - status_window).as_secs_f64().max(1e-3);
                    let count = osc_stats.count.load(Ordering::Relaxed);
                    let msg = json!({
                        "type": "status",
                        "fps": (ticks as f64 / secs).round(),
                        "targetFps": fps,
                        "oscRate": ((count - last_osc_count) as f64 / secs).round(),
                        "lastOsc": *osc_stats.last_addr.lock().unwrap(),
                        "warnings": rt.warnings,
                        "layout": layout,
                        "mode": rt.mode,
                        "power": { "amps": (rt.power.amps * 100.0).round() / 100.0, "scale": (rt.power.scale * 1000.0).round() / 1000.0 },
                    });
                    ticks = 0;
                    last_osc_count = count;
                    status_window = now;
                    if out.receiver_count() > 0 {
                        let _ = out.send(Out::Text(msg.to_string().into()));
                    }
                }

                // 5. Wait for the next tick. Don't try to catch up after a stall.
                next_tick += Duration::from_secs_f64(1.0 / fps as f64);
                let now = Instant::now();
                if next_tick > now {
                    std::thread::sleep(next_tick - now);
                } else {
                    next_tick = now;
                }
            }
        })
        .expect("spawn engine thread");
}
