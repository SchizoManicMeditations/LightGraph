//! Generic OSC input: fires on every message to one address (or address prefix ending in `*`).

use crate::node::*;
use crate::types::SocketType::*;

pub fn def() -> NodeDef {
    NodeDef {
        kind: "osc_in",
        label: "OSC In",
        category: "Inputs",
        description: "Fires on each OSC message to Address (end with * to match a prefix). \
                      Value holds the first argument.",
        inputs: vec![],
        outputs: vec![out("pulse", "Pulse", Trigger), out("value", "Value", Value)],
        params: vec![text_param("address", "Address", "/strobe")],
        widgets: &[],
        make: || Box::new(OscIn { value: 0.0 }),
    }
}

struct OscIn {
    value: f32,
}

pub fn matches(pattern: &str, addr: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => addr.starts_with(prefix),
        None => addr == pattern,
    }
}

impl Node for OscIn {
    fn process(&mut self, io: &mut Io, ctx: &mut Ctx) {
        let pattern = io.text("address").trim().to_string();
        let mut n = 0;
        if !pattern.is_empty() {
            for m in ctx.osc.iter().filter(|m| matches(&pattern, &m.addr)) {
                n += 1;
                self.value = m.args.first().copied().unwrap_or(1.0);
            }
        }
        io.set_trig(0, n);
        io.set_value(1, self.value);
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn exact_and_prefix() {
        assert!(matches("/strobe", "/strobe"));
        assert!(!matches("/strobe", "/strobe/2"));
        assert!(matches("/lg/1/hit/*", "/lg/1/hit/low"));
        assert!(!matches("/lg/1/hit/*", "/lg/2/hit/low"));
    }
}
