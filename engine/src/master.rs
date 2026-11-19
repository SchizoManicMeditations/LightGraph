//! The master output stage: global settings applied to everything the graph sends to the tubes,
//! after all nodes have run and before any WLED output encodes its frame.
//!
//! Order per tick: graph writes the stage -> master brightness / white balance / blackout scale
//! it -> every output encodes its bytes (gamma, flipped tubes) and reports its load -> the power
//! limiter picks one scale for all outputs -> outputs send.

use serde::{Deserialize, Serialize};

/// Saved with the project (Setup popover).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputSettings {
    /// Global brightness, 0..1, applied before gamma.
    pub master: f32,
    /// Per-channel trim (0..1) to correct the strip's tint.
    pub white: [f32; 3],
    /// Power limiter: total current budget in amps for all outputs. 0 = off.
    pub max_amps: f32,
    /// Current one pixel draws at full white (255,255,255).
    pub ma_per_pixel: f32,
    /// Tubes whose data enters at the top, e.g. "2,4" (pixel 0 is still the bottom in the graph).
    pub flip: String,
}

impl Default for OutputSettings {
    fn default() -> Self {
        OutputSettings { master: 1.0, white: [1.0; 3], max_amps: 0.0, ma_per_pixel: 25.0, flip: String::new() }
    }
}

/// Live output mode; not saved, the engine always starts Live.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    #[default]
    Live,
    /// Keep sending, but all black (WLED stays in realtime mode, tubes dark).
    Blackout,
    /// Stop sending; WLED returns to its own preset after its realtime timeout.
    Release,
}

/// What the limiter saw on the last tick.
#[derive(Clone, Copy, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Power {
    /// Estimated current before limiting.
    pub amps: f32,
    /// Scale the limiter applied to the output bytes (1 = not limiting).
    pub scale: f32,
}

impl OutputSettings {
    /// Per-channel gain for the stage (master x white balance, or 0 in blackout).
    pub fn gain(&self, mode: OutputMode) -> [f32; 3] {
        if mode == OutputMode::Blackout {
            return [0.0; 3];
        }
        let m = finite01(self.master);
        self.white.map(|w| m * finite01(w))
    }

    /// Converts a sum of output bytes (all channels) into amps and the limiter scale.
    pub fn limit(&self, byte_sum: u64) -> Power {
        let ma = if self.ma_per_pixel.is_finite() { self.ma_per_pixel.max(0.0) } else { 0.0 };
        let amps = byte_sum as f32 / (3.0 * 255.0) * ma / 1000.0;
        let scale = if self.max_amps.is_finite() && self.max_amps > 0.0 && amps > self.max_amps {
            self.max_amps / amps
        } else {
            1.0
        };
        Power { amps, scale }
    }
}

fn finite01(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_math() {
        let s = OutputSettings { max_amps: 5.0, ma_per_pixel: 20.0, ..Default::default() };
        // 600 pixels at full white = 12 A.
        let p = s.limit(600 * 765);
        assert!((p.amps - 12.0).abs() < 1e-3);
        assert!((p.scale - 5.0 / 12.0).abs() < 1e-4);
        assert_eq!(s.limit(10).scale, 1.0);
        let off = OutputSettings { max_amps: 0.0, ..s };
        assert_eq!(off.limit(600 * 765).scale, 1.0);
    }

    #[test]
    fn gain_and_blackout() {
        let s = OutputSettings { master: 0.5, white: [1.0, 0.8, 2.0], ..Default::default() };
        assert_eq!(s.gain(OutputMode::Live), [0.5, 0.4, 0.5]);
        assert_eq!(s.gain(OutputMode::Blackout), [0.0; 3]);
    }

    #[test]
    fn old_projects_get_defaults() {
        let s: OutputSettings = serde_json::from_str(r#"{"master":0.3}"#).unwrap();
        assert_eq!(s.master, 0.3);
        assert_eq!(s.ma_per_pixel, 25.0);
    }
}
