//! Core data types that flow along the wires of the graph.

use serde::{Deserialize, Serialize};

/// The type of a socket. Links are only allowed between sockets of the same type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SocketType {
    /// An instant event. Carries how many times it fired during this tick.
    Trigger,
    /// A continuous number, usually 0..1.
    Value,
    /// A linear RGB color, channels 0..1.
    Color,
    /// A full pixel buffer for every tube (the "canvas").
    Field,
}

pub type Rgb = [f32; 3];

/// One value on a wire for one tick.
#[derive(Clone, Debug)]
pub enum Data {
    Trigger(u32),
    Value(f32),
    Color(Rgb),
    Field(Vec<Rgb>),
}

impl Data {
    pub fn empty(ty: SocketType, layout: Layout) -> Data {
        match ty {
            SocketType::Trigger => Data::Trigger(0),
            SocketType::Value => Data::Value(0.0),
            SocketType::Color => Data::Color([0.0; 3]),
            SocketType::Field => Data::Field(vec![[0.0; 3]; layout.len()]),
        }
    }
}

/// Physical layout: `tubes` standing tubes of `pixels_per_tube` LEDs each.
/// Pixel index = tube * pixels_per_tube + position, position 0 = bottom of the tube.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub tubes: usize,
    pub pixels_per_tube: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { tubes: 5, pixels_per_tube: 60 }
    }
}

impl Layout {
    pub fn len(&self) -> usize {
        self.tubes * self.pixels_per_tube
    }

    pub fn clamped(self) -> Layout {
        Layout { tubes: self.tubes.clamp(1, 64), pixels_per_tube: self.pixels_per_tube.clamp(1, 1000) }
    }
}

/// An incoming OSC message, flattened out of bundles. Numeric args only (bools become 0/1).
#[derive(Clone, Debug)]
pub struct OscMsg {
    pub addr: String,
    pub args: Vec<f32>,
}

/// HSV (all 0..1) to linear RGB.
pub fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.max(0.0);
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + m, g + m, b + m]
}

pub fn scale(c: Rgb, k: f32) -> Rgb {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Small, fast xorshift RNG for effects. Each instance gets a different seed.
pub struct Rng(u32);

impl Rng {
    pub fn new() -> Rng {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0x2545_F491);
        let seed = NEXT.fetch_add(0x9E37_79B9, Ordering::Relaxed);
        Rng(seed | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
    /// Uniform in [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    /// Uniform in 0..n (n > 0).
    pub fn below(&mut self, n: usize) -> usize {
        self.next_u32() as usize % n.max(1)
    }
}

impl Default for Rng {
    fn default() -> Rng {
        Rng::new()
    }
}
