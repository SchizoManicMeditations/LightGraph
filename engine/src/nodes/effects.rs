//! Field generators and compositors: solid, fill (level meter), tube step (chase), mix, tube mask.

use crate::node::*;
use crate::types::{scale, Rgb, SocketType::*};

// ---------------------------------------------------------------- Solid

pub fn solid_def() -> NodeDef {
    NodeDef {
        kind: "solid",
        label: "Solid",
        category: "Effects",
        description: "Every pixel one color.",
        inputs: vec![
            color_in("color", "Color", [0.2, 0.4, 1.0]),
            value_in("brightness", "Brightness", 1.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![],
        widgets: &[],
        make: || Box::new(Solid),
    }
}

struct Solid;

impl Node for Solid {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let c = scale(io.color(0), io.value(1).max(0.0));
        io.field_out(0, ctx.layout.len()).fill(c);
    }
}

// ---------------------------------------------------------------- Fill

const ORIGINS: &[&str] = &["Bottom", "Top", "Center"];

pub fn fill_def() -> NodeDef {
    NodeDef {
        kind: "fill",
        label: "Fill",
        category: "Effects",
        description: "Fills every tube up to Level, like a VU meter. Wire a band level into it.",
        inputs: vec![
            value_in("level", "Level", 0.5, 0.0, 1.0, ""),
            color_in("color", "Color", [1.0, 0.25, 0.1]),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![enum_param("origin", "Origin", ORIGINS)],
        widgets: &[],
        make: || Box::new(Fill),
    }
}

struct Fill;

impl Node for Fill {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let level = io.value(0).clamp(0.0, 1.0);
        let color = io.color(1);
        let origin = io.choice("origin", ORIGINS);
        let ppt = ctx.layout.pixels_per_tube;
        let f = io.field_out(0, ctx.layout.len());
        for (i, px) in f.iter_mut().enumerate() {
            let pos = i % ppt;
            // Distance (in pixels, from the origin) of this pixel's centre.
            let d = match origin {
                0 => pos as f32 + 0.5,
                1 => (ppt - pos) as f32 - 0.5,
                _ => 2.0 * ((pos as f32 + 0.5) - ppt as f32 / 2.0).abs(),
            };
            // Anti-aliased edge: the pixel at the boundary is partly lit.
            let lit = (level * ppt as f32 - d + 0.5).clamp(0.0, 1.0);
            *px = scale(color, lit);
        }
    }
}

// ---------------------------------------------------------------- Tube Step

const ORDERS: &[&str] = &["Forward", "Backward", "Bounce", "Random"];

pub fn tube_step_def() -> NodeDef {
    NodeDef {
        kind: "tube_step",
        label: "Tube Step",
        category: "Effects",
        description: "Each step lights the next tube, which then fades over Decay ms.",
        inputs: vec![
            trig_in("step", "Step"),
            color_in("color", "Color", [1.0, 1.0, 1.0]),
            value_in("decay", "Decay", 250.0, 10.0, 3000.0, "ms"),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![enum_param("order", "Order", ORDERS)],
        widgets: &[],
        make: || Box::new(TubeStep { levels: vec![], current: None, dir: 1, rng: 0x9E37_79B9 }),
    }
}

struct TubeStep {
    levels: Vec<f32>,
    current: Option<usize>,
    dir: i32,
    rng: u32,
}

impl TubeStep {
    fn next(&mut self, order: usize, tubes: usize) -> usize {
        let cur = self.current;
        match order {
            0 => cur.map_or(0, |c| (c + 1) % tubes),
            1 => cur.map_or(tubes - 1, |c| (c + tubes - 1) % tubes),
            2 => {
                let Some(c) = cur else { return 0 };
                if tubes == 1 {
                    return 0;
                }
                let n = c as i32 + self.dir;
                if n < 0 || n >= tubes as i32 {
                    self.dir = -self.dir;
                }
                (c as i32 + self.dir) as usize
            }
            _ => {
                // xorshift; never repeat the same tube twice in a row.
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                let mut n = self.rng as usize % tubes;
                if tubes > 1 && Some(n) == cur {
                    n = (n + 1) % tubes;
                }
                n
            }
        }
    }
}

impl Node for TubeStep {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let tubes = ctx.layout.tubes;
        self.levels.resize(tubes, 0.0);
        if self.current.is_some_and(|c| c >= tubes) {
            self.current = None;
        }
        let k = (-4.6 * ctx.dt / (io.value(2).max(10.0) / 1000.0)).exp();
        self.levels.iter_mut().for_each(|l| *l *= k);
        let order = io.choice("order", ORDERS);
        for _ in 0..io.trig(0) {
            let n = self.next(order, tubes);
            self.current = Some(n);
            self.levels[n] = 1.0;
        }
        let color = io.color(1);
        let ppt = ctx.layout.pixels_per_tube;
        let levels = self.levels.clone();
        let f = io.field_out(0, ctx.layout.len());
        for (i, px) in f.iter_mut().enumerate() {
            *px = scale(color, levels[i / ppt]);
        }
    }
}

// ---------------------------------------------------------------- Mix

const BLENDS: &[&str] = &["Add", "Max", "Screen", "Multiply", "Crossfade"];

pub fn mix_def() -> NodeDef {
    NodeDef {
        kind: "mix",
        label: "Mix",
        category: "Compose",
        description: "Blends two lights. Amount scales B (Crossfade: 0 = A, 1 = B).",
        inputs: vec![
            field_in("a", "A"),
            field_in("b", "B"),
            value_in("amount", "Amount", 1.0, 0.0, 1.0, ""),
        ],
        outputs: vec![out("light", "Light", Field)],
        params: vec![enum_param("mode", "Mode", BLENDS)],
        widgets: &[],
        make: || Box::new(Mix),
    }
}

struct Mix;

fn blend(mode: usize, a: Rgb, b: Rgb, t: f32) -> Rgb {
    let mut o = [0.0; 3];
    for c in 0..3 {
        let (x, y) = (a[c], b[c]);
        o[c] = match mode {
            0 => x + y * t,
            1 => x.max(y * t),
            2 => 1.0 - (1.0 - x.min(1.0)) * (1.0 - (y * t).min(1.0)),
            3 => x * (1.0 - t + y * t),
            _ => x + (y - x) * t,
        };
    }
    o
}

impl Node for Mix {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let len = ctx.layout.len();
        let mode = io.choice("mode", BLENDS);
        let t = io.value(2).clamp(0.0, 1.0);
        let mut buf = vec![[0.0; 3]; len];
        {
            let (a, b) = (io.field(0), io.field(1));
            for (i, px) in buf.iter_mut().enumerate() {
                let x = a.get(i).copied().unwrap_or([0.0; 3]);
                let y = b.get(i).copied().unwrap_or([0.0; 3]);
                *px = blend(mode, x, y, t);
            }
        }
        *io.field_out(0, len) = buf;
    }
}

// ---------------------------------------------------------------- Tube Mask

pub fn tube_mask_def() -> NodeDef {
    NodeDef {
        kind: "tube_mask",
        label: "Tube Mask",
        category: "Compose",
        description: "Keeps only the listed tubes, e.g. \"1,3,5\" or \"2-4\".",
        inputs: vec![field_in("light", "Light")],
        outputs: vec![out("light", "Light", Field)],
        params: vec![text_param("tubes", "Tubes", "1-5")],
        widgets: &[],
        make: || Box::new(TubeMask),
    }
}

struct TubeMask;

/// Parses "1,3-5" into a set of zero-based tube indices.
pub fn parse_tubes(spec: &str, tubes: usize) -> Vec<bool> {
    let mut on = vec![false; tubes];
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim().parse::<usize>(), b.trim().parse::<usize>()),
            None => (part.parse::<usize>(), part.parse::<usize>()),
        };
        if let (Ok(a), Ok(b)) = (a, b) {
            for t in a.min(b)..=a.max(b) {
                if t >= 1 && t <= tubes {
                    on[t - 1] = true;
                }
            }
        }
    }
    on
}

impl Node for TubeMask {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let len = ctx.layout.len();
        let ppt = ctx.layout.pixels_per_tube;
        let on = parse_tubes(io.text("tubes"), ctx.layout.tubes);
        let src: Vec<Rgb> = (0..len).map(|i| io.field(0).get(i).copied().unwrap_or([0.0; 3])).collect();
        let f = io.field_out(0, len);
        for (i, px) in f.iter_mut().enumerate() {
            *px = if on[i / ppt] { src[i] } else { [0.0; 3] };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_tubes;

    #[test]
    fn tube_spec() {
        assert_eq!(parse_tubes("1,3", 5), vec![true, false, true, false, false]);
        assert_eq!(parse_tubes("4-2", 5), vec![false, true, true, true, false]);
        assert_eq!(parse_tubes("0, 9, x", 5), vec![false; 5]);
    }
}
