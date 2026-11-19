//! Lightgraph: a node-based, audio-reactive light engine for WLED tubes.
//!
//!   lightgraph [--project projects/default.json] [--http-port 7700] [--osc-port 9100] [--no-browser]

mod ddp;
mod engine;
mod graph;
mod master;
mod node;
mod nodes;
mod osc;
mod project;
mod server;
mod templates;
mod types;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, Mutex};

use tokio::sync::broadcast;

struct Args {
    project: PathBuf,
    http_port: u16,
    osc_port: u16,
    browser: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { project: "projects/default.json".into(), http_port: 7700, osc_port: 9100, browser: true };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--project" => a.project = value("--project")?.into(),
            "--http-port" => a.http_port = value("--http-port")?.parse().map_err(|_| "bad --http-port")?,
            "--osc-port" => a.osc_port = value("--osc-port")?.parse().map_err(|_| "bad --osc-port")?,
            "--no-browser" => a.browser = false,
            "-h" | "--help" => {
                println!("lightgraph [--project FILE] [--http-port 7700] [--osc-port 9100] [--no-browser]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other} (try --help)")),
        }
    }
    Ok(a)
}

#[tokio::main]
async fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };

    println!("Lightgraph {}", env!("CARGO_PKG_VERSION"));
    let project = project::Project::load_or_create(&args.project);
    println!("  project   {}", args.project.display());

    let (osc_tx, osc_rx) = mpsc::channel();
    let osc_stats = Arc::new(osc::OscStats::default());
    match osc::spawn(args.osc_port, osc_tx, osc_stats.clone()) {
        Ok(()) => println!("  OSC in    udp://0.0.0.0:{}", args.osc_port),
        Err(e) => eprintln!("! OSC port {} unavailable ({e}); running without OSC input", args.osc_port),
    }

    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (out_tx, _) = broadcast::channel(64);
    engine::spawn(&project, cmd_rx, osc_rx, out_tx.clone(), osc_stats);

    let url = format!("http://127.0.0.1:{}", args.http_port);
    println!("  editor    {url}");
    let state = server::AppState {
        project: Arc::new(Mutex::new(project)),
        cmds: Arc::new(Mutex::new(cmd_tx)),
        out: out_tx,
        dirty: Arc::new(AtomicBool::new(false)),
    };
    if args.browser {
        let _ = open::that(&url);
    }
    if let Err(e) = server::serve(state, args.http_port, args.project).await {
        eprintln!("! editor server failed on port {}: {e}", args.http_port);
        std::process::exit(1);
    }
}
