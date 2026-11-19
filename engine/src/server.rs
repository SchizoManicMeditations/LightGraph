//! HTTP + WebSocket server for the editor UI (localhost only).
//!
//! Client -> server (JSON text):
//!   {"type":"graph","graph":{nodes,links}}        whole graph after a structural edit
//!   {"type":"param","node":id,"key":k,"value":v}  one param / inline input changed
//!   {"type":"poke","node":id}                     a node's button was pressed
//!   {"type":"layout","layout":{tubes,pixelsPerTube}}
//!   {"type":"fps","fps":100}
//!   {"type":"output","output":{master,white,maxAmps,maPerPixel,flip}}  master stage settings
//!   {"type":"mode","mode":"live"|"blackout"|"release"}                   not saved
//!   {"type":"view","view":{x,y,zoom}}             editor pan/zoom (saved with the project)
//! Server -> client: "hello" (registry + project) once, then "monitor"/"status" JSON and binary
//! preview frames (see engine::Out).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use futures_util::{SinkExt, StreamExt};
use rust_embed::RustEmbed;
use serde_json::{json, Value as Json};
use tokio::sync::broadcast;

use crate::engine::{Cmd, Out};
use crate::graph::GraphDoc;
use crate::master::{OutputMode, OutputSettings};
use crate::nodes;
use crate::project::Project;
use crate::types::Layout;

/// In debug builds rust-embed reads these from disk on every request, so UI edits only need a
/// browser refresh. Release builds embed them in the executable.
#[derive(RustEmbed)]
#[folder = "../ui/"]
struct Ui;

#[derive(Clone)]
pub struct AppState {
    pub project: Arc<Mutex<Project>>,
    pub cmds: Arc<Mutex<Sender<Cmd>>>,
    pub out: broadcast::Sender<Out>,
    pub dirty: Arc<AtomicBool>,
}

pub async fn serve(state: AppState, port: u16, project_path: PathBuf) -> std::io::Result<()> {
    // Autosave at most once a second.
    {
        let state = state.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(1));
            loop {
                every.tick().await;
                if state.dirty.swap(false, Ordering::Relaxed) {
                    let p = state.project.lock().unwrap().clone();
                    if let Err(e) = p.save(&project_path) {
                        eprintln!("! autosave to {} failed: {e}", project_path.display());
                    }
                }
            }
        });
    }

    let app = Router::new().route("/ws", get(ws_upgrade)).fallback(static_file).with_state(state);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    axum::serve(listener, app).await
}

async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match Ui::get(path) {
        Some(file) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            ([(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, "no-store".into())], file.data)
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

async fn ws_upgrade(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| client(socket, state))
}

async fn client(socket: WebSocket, state: AppState) {
    let (mut tx, mut rx) = socket.split();
    let registry: Vec<Json> = nodes::all().iter().map(|d| d.to_json()).collect();
    let project = state.project.lock().unwrap().clone();
    let hello = json!({
        "type": "hello", "registry": registry, "templates": crate::templates::all(), "project": project,
    });
    if tx.send(Message::Text(hello.to_string().into())).await.is_err() {
        return;
    }

    let mut sub = state.out.subscribe();
    let pump = tokio::spawn(async move {
        loop {
            let msg = match sub.recv().await {
                Ok(Out::Frame(bytes)) => Message::Binary(bytes.to_vec().into()),
                Ok(Out::Text(text)) => Message::Text(text.to_string().into()),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            };
            if tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = rx.next().await {
        if let Message::Text(text) = msg {
            if let Err(e) = handle(&state, text.as_str()) {
                eprintln!("! bad message from UI: {e}");
            }
        }
    }
    pump.abort();
}

fn handle(state: &AppState, text: &str) -> Result<(), String> {
    let msg: Json = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let send = |cmd: Cmd| {
        let _ = state.cmds.lock().unwrap().send(cmd);
    };
    let mut project = state.project.lock().unwrap();
    match msg["type"].as_str().unwrap_or("") {
        "graph" => {
            let graph: GraphDoc = serde_json::from_value(msg["graph"].clone()).map_err(|e| e.to_string())?;
            project.graph = graph.clone();
            send(Cmd::Graph(graph));
        }
        "param" => {
            let node = msg["node"].as_str().ok_or("param: missing node")?.to_string();
            let key = msg["key"].as_str().ok_or("param: missing key")?.to_string();
            let value = msg["value"].clone();
            if let Some(n) = project.graph.nodes.iter_mut().find(|n| n.id == node) {
                n.params.insert(key.clone(), value.clone());
            }
            send(Cmd::Param { node, key, value });
        }
        "poke" => {
            let node = msg["node"].as_str().ok_or("poke: missing node")?.to_string();
            send(Cmd::Poke(node));
            return Ok(()); // nothing to save
        }
        "layout" => {
            let layout: Layout = serde_json::from_value(msg["layout"].clone()).map_err(|e| e.to_string())?;
            project.layout = layout.clamped();
            send(Cmd::Layout(project.layout));
        }
        "fps" => {
            let fps = msg["fps"].as_f64().ok_or("fps: not a number")? as f32;
            project.fps = fps.clamp(10.0, 240.0);
            send(Cmd::Fps(project.fps));
        }
        "output" => {
            let output: OutputSettings = serde_json::from_value(msg["output"].clone()).map_err(|e| e.to_string())?;
            project.output = output.clone();
            send(Cmd::Output(output));
        }
        "mode" => {
            let mode: OutputMode = serde_json::from_value(msg["mode"].clone()).map_err(|e| e.to_string())?;
            send(Cmd::Mode(mode));
            return Ok(()); // runtime only: every launch starts Live
        }
        "view" => project.view = msg["view"].clone(),
        other => return Err(format!("unknown message type '{other}'")),
    }
    state.dirty.store(true, Ordering::Relaxed);
    Ok(())
}
