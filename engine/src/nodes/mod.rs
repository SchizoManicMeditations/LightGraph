//! The node library. Every node type is registered in [`all`].

use std::sync::OnceLock;

use crate::node::NodeDef;

pub mod basic;
pub mod effects;
pub mod lightgraph_in;
pub mod logic;
pub mod osc_in;
pub mod palette;
pub mod particles;
pub mod strobe;
pub mod temporal;
pub mod wled_out;

pub fn all() -> &'static [NodeDef] {
    static REGISTRY: OnceLock<Vec<NodeDef>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        vec![
            // Inputs
            lightgraph_in::def(),
            osc_in::def(),
            basic::button_def(),
            // Time
            basic::clock_def(),
            basic::lfo_def(),
            basic::envelope_def(),
            // Logic
            logic::chance_def(),
            logic::threshold_def(),
            logic::drop_detector_def(),
            // Values
            basic::math_def(),
            basic::color_def(),
            palette::def(),
            // Effects
            strobe::def(),
            effects::solid_def(),
            effects::fill_def(),
            effects::tube_step_def(),
            particles::rain_def(),
            particles::shimmer_def(),
            particles::lightning_def(),
            // Compose
            effects::mix_def(),
            effects::tube_mask_def(),
            temporal::trails_def(),
            temporal::tube_delay_def(),
            // Output
            wled_out::def(),
        ]
    })
}

pub fn find(kind: &str) -> Option<&'static NodeDef> {
    all().iter().find(|d| d.kind == kind)
}
