//! Hardcoded field-model render offsets live here.
//!
//! Field metadata assigns render-only Y and Z displacements that are not
//! represented in FLD data. Model creation consumes these values before
//! facing rotation so logical entity position and script display offsets stay
//! authoritative for gameplay.

use bevy::prelude::Vec3;

/// Returns the per-field model displacement in native field world units.
pub fn model_render_offset(field_name: &str, model_index: usize) -> Vec3 {
    match (field_name, model_index) {
        ("tin_3", 1) => Vec3::new(0.0, 22.0, 0.0),
        ("mds7pb_1", 0) => Vec3::new(0.0, 0.0, 9.0),
        ("mds7pb_1", 1) => Vec3::new(0.0, 0.0, 7.0),
        ("mds7pb_2", 0) => Vec3::new(0.0, 0.0, 9.0),
        ("mktpb", 6 | 7) => Vec3::new(0.0, 11.0, -34.0),
        ("nivl_e1", 0..=3) => Vec3::new(0.0, -10.0, 4.0),
        ("nivl_e2", 0) => Vec3::new(0.0, -10.0, 8.0),
        ("nivl_e2", 1) => Vec3::new(0.0, -12.0, 2.0),
        ("nivl_e2", 2) => Vec3::new(0.0, -10.0, 4.0),
        ("nivl_e2", 3) => Vec3::new(0.0, -10.0, 0.0),
        ("nvmkin1", 4 | 5) => Vec3::new(0.0, 0.0, 25.0),
        ("mtcrl_8", _) => Vec3::new(0.0, 31.0, -16.0),
        ("mkt_s2", _) => Vec3::new(0.0, 0.0, 11.0),
        ("delinn", _) => Vec3::new(0.0, 0.0, 10.0),
        ("nvmkin21" | "nvmkin22", _) => Vec3::new(0.0, 0.0, 12.0),
        ("blin67_2", _) => Vec3::new(0.0, 0.0, 28.0),
        _ => Vec3::ZERO,
    }
}
