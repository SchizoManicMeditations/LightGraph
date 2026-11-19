//! WLED output: sends a slice of the canvas (some or all tubes) to one WLED controller over DDP.
//!
//! WLED switches to realtime mode while frames arrive and returns to its own preset ~2.5 s after
//! they stop, so if the engine dies the tubes fall back to whatever WLED was showing.

use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Mutex};

use crate::ddp;
use crate::node::*;

const GAMMA: &[&str] = &["2.2", "Off"];

pub fn def() -> NodeDef {
    NodeDef {
        kind: "wled_out",
        label: "WLED Out",
        category: "Output",
        description: "Sends tubes [Start Tube, Start Tube + Tube Count) to a WLED controller over DDP \
                      (UDP 4048). Tube Count 0 = all remaining tubes.",
        inputs: vec![field_in("light", "Light"), value_in("brightness", "Brightness", 1.0, 0.0, 1.0, "")],
        outputs: vec![],
        params: vec![
            text_param("host", "Host", "127.0.0.1"),
            num_param("start", "Start Tube", 1.0, 1.0, 64.0, 1.0),
            num_param("count", "Tube Count", 0.0, 0.0, 64.0, 1.0),
            enum_param("gamma", "Gamma", GAMMA),
        ],
        widgets: &[],
        make: || Box::new(WledOut::new()),
    }
}

enum Target {
    Resolving,
    Ready(SocketAddr),
    Failed(String),
}

pub struct WledOut {
    socket: Option<UdpSocket>,
    host: String,
    target: Arc<Mutex<Target>>,
    seq: u8,
    bytes: Vec<u8>,
    send_error: Option<String>,
    pixels: usize,
    range: std::ops::Range<usize>,
    gamma: bool,
}

impl WledOut {
    fn new() -> WledOut {
        let socket = UdpSocket::bind("0.0.0.0:0").ok();
        if let Some(s) = &socket {
            let _ = s.set_nonblocking(true);
        }
        WledOut {
            socket,
            host: String::new(),
            target: Arc::new(Mutex::new(Target::Resolving)),
            seq: 0,
            bytes: Vec::new(),
            send_error: None,
            pixels: 0,
            range: 0..0,
            gamma: true,
        }
    }

    /// Resolves the host on a background thread (DNS / mDNS can block for seconds).
    fn set_host(&mut self, host: &str) {
        self.host = host.to_string();
        let target = Arc::new(Mutex::new(Target::Resolving));
        self.target = target.clone();
        let host = host.to_string();
        std::thread::spawn(move || {
            let with_port = if host.contains(':') { host.clone() } else { format!("{host}:{}", ddp::PORT) };
            let result = match with_port.to_socket_addrs() {
                Ok(mut addrs) => match addrs.find(|a| a.is_ipv4()) {
                    Some(a) => Target::Ready(a),
                    None => Target::Failed(format!("no IPv4 address for {host}")),
                },
                Err(e) => Target::Failed(format!("can't resolve {host}: {e}")),
            };
            *target.lock().unwrap() = result;
        });
    }
}

pub fn gamma_byte(v: f32, gamma: bool) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let v = if gamma { v.powf(2.2) } else { v };
    (v * 255.0 + 0.5) as u8
}

impl Node for WledOut {
    /// Writes this output's tubes into the stage; encoding and sending happen after the master
    /// stage (see `encode` / `send`).
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let host = io.text("host").trim().to_string();
        if host != self.host {
            self.set_host(&host);
        }
        let ppt = ctx.layout.pixels_per_tube;
        let start = (io.num("start").round().max(1.0) as usize - 1).min(ctx.layout.tubes);
        let count = io.num("count").round().max(0.0) as usize;
        let end = if count == 0 { ctx.layout.tubes } else { (start + count).min(ctx.layout.tubes) };
        let range = start * ppt..end * ppt;
        let brightness = io.value(1).clamp(0.0, 1.0);
        self.gamma = io.choice("gamma", GAMMA) == 0;
        let field = io.field(0);
        for i in range.clone() {
            let c = field.get(i).copied().unwrap_or([0.0; 3]);
            ctx.stage[i] = [c[0] * brightness, c[1] * brightness, c[2] * brightness];
        }
        self.pixels = range.len();
        self.range = range;
    }

    fn encode(&mut self, frame: &OutFrame) -> u64 {
        let ppt = frame.layout.pixels_per_tube;
        self.bytes.clear();
        for i in self.range.clone() {
            let (tube, pos) = (i / ppt, i % ppt);
            // Flipped tube: the first pixel on the wire is the top of the tube.
            let src = if frame.flip.get(tube).copied().unwrap_or(false) { tube * ppt + ppt - 1 - pos } else { i };
            let c = frame.stage.get(src).copied().unwrap_or([0.0; 3]);
            self.bytes.extend(c.iter().map(|v| gamma_byte(*v, self.gamma)));
        }
        self.bytes.iter().map(|&b| b as u64).sum()
    }

    fn send(&mut self, limit: f32) {
        if limit < 1.0 {
            self.bytes.iter_mut().for_each(|b| *b = (*b as f32 * limit) as u8);
        }
        let Target::Ready(addr) = *self.target.lock().unwrap() else { return };
        let Some(socket) = &self.socket else { return };
        self.seq = self.seq.wrapping_add(1);
        self.send_error = None;
        for p in ddp::packets(&self.bytes, self.seq) {
            if let Err(e) = socket.send_to(&p, addr) {
                // WouldBlock just drops this frame; anything else is worth showing.
                if e.kind() != std::io::ErrorKind::WouldBlock {
                    self.send_error = Some(e.to_string());
                }
            }
        }
    }

    fn status(&self) -> Option<String> {
        if self.socket.is_none() {
            return Some("no UDP socket".into());
        }
        if self.host.is_empty() {
            return Some("set a host".into());
        }
        Some(match &*self.target.lock().unwrap() {
            Target::Resolving => format!("resolving {}…", self.host),
            Target::Failed(e) => e.clone(),
            Target::Ready(a) => match &self.send_error {
                Some(e) => format!("{a}: {e}"),
                None => format!("→ {a} · {} px", self.pixels),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Layout;

    #[test]
    fn flipped_tube_is_sent_top_first_and_limit_scales_bytes() {
        let mut o = WledOut::new();
        o.range = 0..4;
        o.gamma = false;
        let layout = Layout { tubes: 2, pixels_per_tube: 2 };
        let stage = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 1.0]];
        let sum = o.encode(&OutFrame { stage: &stage, layout, flip: &[false, true] });
        assert_eq!(&o.bytes[..6], &[255, 0, 0, 0, 255, 0]);
        assert_eq!(&o.bytes[6..], &[255, 255, 255, 0, 0, 255], "tube 2 should be reversed");
        assert_eq!(sum, 6 * 255);
        o.send(0.5);
        assert_eq!(o.bytes[0], 127);
    }
}
