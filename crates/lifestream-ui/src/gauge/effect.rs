//! Real-time gauge material effects live here.
//!
//! Gauge drawing attaches [`UiGaugeColorCycle`] to materials that change after
//! spawning. The shared [`Update`] system derives every marked material from
//! the same real-time phase without requiring menu-owned frame counters.

use super::{material::UiGaugeMaterial, UiGaugeFill};
use crate::gradient::argb_channels;

use bevy::prelude::*;
use std::time::Duration;

/// Full-Limit color phase duration in real time.
const LIMIT_FULL_PHASE_DURATION: Duration = Duration::from_nanos(33_333_333);
/// Full-Limit fill colors in `0xAARRGGBB` cycle order.
pub const LIMIT_FULL_COLORS: [u32; 8] = [
    0x90000080, 0x90800080, 0x90800000, 0x90804000, 0x90808000, 0x90408000, 0x90008000, 0x90008080,
];

/// Marks a gauge material that follows the shared full-Limit color cycle.
#[derive(Component, Debug)]
pub(super) struct UiGaugeColorCycle;

/// Advances full-Limit gauge colors during runtime [`Update`].
pub(super) fn ui_update_gauge_color_cycles(
    time: Res<Time<Real>>,
    gauges: Query<&MeshMaterial2d<UiGaugeMaterial>, With<UiGaugeColorCycle>>,
    mut materials: ResMut<Assets<UiGaugeMaterial>>,
) {
    let phase = (time.elapsed().as_nanos() / LIMIT_FULL_PHASE_DURATION.as_nanos())
        % LIMIT_FULL_COLORS.len() as u128;
    let Some(argb) = LIMIT_FULL_COLORS.get(phase as usize) else {
        return;
    };
    let fill_color = Vec4::from_array(argb_channels(*argb));
    for material_handle in &gauges {
        let Some(mut material) = materials.get_mut(&material_handle.0) else {
            continue;
        };
        // The color changes once per phase; other frames leave the material unchanged.
        if material.fill_color != fill_color {
            material.fill_color = fill_color;
        }
    }
}

/// Publishes changed logical gauge fills to their material during [`Update`].
///
/// Caller presentation runs before this system. Width converts into native menu
/// texture pixels once here; the shader performs display-space composition.
pub fn ui_update_gauge_fills(
    gauges: Query<(&UiGaugeFill, &MeshMaterial2d<UiGaugeMaterial>), Changed<UiGaugeFill>>,
    mut materials: ResMut<Assets<UiGaugeMaterial>>,
) {
    for (fill, handle) in &gauges {
        let Some(mut material) = materials.get_mut(&handle.0) else {
            continue;
        };
        if !fill.width.is_finite() {
            continue;
        }
        material.geometry.y = (fill.width.max(0.0) * material.native_scale)
            .min((material.frame_rect.z - material.geometry.z).max(0.0));
        material.fill_color = Vec4::from_array(argb_channels(fill.argb));
    }
}
