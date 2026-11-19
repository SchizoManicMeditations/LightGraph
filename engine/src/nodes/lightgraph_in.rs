//! "Ableton" input group: everything the Lightgraph Send M4L device sends.
//!
//! OSC contract (max4live/devices_src/lightgraph_send.py, tools/fake_m4l.py):
//!     /lg/<ch>/hit/{low,mid,high}       <velocity 0-1>
//!     /lg/<ch>/env/{low,mid,high,full}  <level 0-1>

use crate::node::*;
use crate::types::SocketType::*;

const BANDS: [&str; 3] = ["low", "mid", "high"];
/// Envelopes fall back to 0 when the device stops sending (it heartbeats every 250 ms).
const ENV_TIMEOUT: f64 = 1.0;

pub fn def() -> NodeDef {
    NodeDef {
        kind: "ableton_in",
        label: "Ableton In",
        category: "Inputs",
        description: "Transients and band levels from the Lightgraph Send Max for Live device (match its Channel).",
        inputs: vec![],
        outputs: vec![
            out("low_hit", "Low Hit", Trigger),
            out("mid_hit", "Mid Hit", Trigger),
            out("high_hit", "High Hit", Trigger),
            out("low_vel", "Low Velocity", Value),
            out("mid_vel", "Mid Velocity", Value),
            out("high_vel", "High Velocity", Value),
            out("low_env", "Low Level", Value),
            out("mid_env", "Mid Level", Value),
            out("high_env", "High Level", Value),
            out("full_env", "Full Level", Value),
        ],
        params: vec![num_param("channel", "Channel", 1.0, 1.0, 16.0, 1.0)],
        widgets: &[],
        make: || Box::new(AbletonIn::default()),
    }
}

#[derive(Default)]
struct AbletonIn {
    vel: [f32; 3],
    env: [f32; 4],
    env_time: [f64; 4],
}

/// Parses "/lg/<ch>/<kind>/<band>" into (ch, kind, band).
pub fn parse(addr: &str) -> Option<(u32, &str, &str)> {
    let mut parts = addr.strip_prefix("/lg/")?.split('/');
    let ch = parts.next()?.parse().ok()?;
    let kind = parts.next()?;
    let band = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some((ch, kind, band))
}

impl Node for AbletonIn {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let channel = io.num("channel").round() as u32;
        let mut hits = [0u32; 3];
        for m in ctx.osc {
            let Some((ch, kind, band)) = parse(&m.addr) else { continue };
            if ch != channel {
                continue;
            }
            let v = m.args.first().copied().unwrap_or(1.0).clamp(0.0, 1.0);
            match kind {
                "hit" => {
                    if let Some(b) = BANDS.iter().position(|x| *x == band) {
                        hits[b] += 1;
                        self.vel[b] = v;
                    }
                }
                "env" => {
                    let b = match band {
                        "full" => Some(3),
                        _ => BANDS.iter().position(|x| *x == band),
                    };
                    if let Some(b) = b {
                        self.env[b] = v;
                        self.env_time[b] = ctx.time;
                    }
                }
                _ => {}
            }
        }
        for b in 0..4 {
            if ctx.time - self.env_time[b] > ENV_TIMEOUT {
                self.env[b] = 0.0;
            }
        }
        for b in 0..3 {
            io.set_trig(b, hits[b]);
            io.set_value(3 + b, self.vel[b]);
        }
        for b in 0..4 {
            io.set_value(6 + b, self.env[b]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn parses_device_addresses() {
        assert_eq!(parse("/lg/1/hit/low"), Some((1, "hit", "low")));
        assert_eq!(parse("/lg/12/env/full"), Some((12, "env", "full")));
        assert_eq!(parse("/lg/x/hit/low"), None);
        assert_eq!(parse("/lg/1/hit/low/extra"), None);
        assert_eq!(parse("/ue/hit"), None);
    }
}
