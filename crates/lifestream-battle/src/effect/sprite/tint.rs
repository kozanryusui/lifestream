//! Presents sprite display colors through birth-owned material instances.
//!
//! Frame selection supplies immutable material templates. Each colored sprite
//! part owns an instance and interpolates its color between fixed ages. Template
//! changes preserve texture, blending and depth while replacing the instance's
//! baseline opacity. Teardown drops the instance's handles with its part.

use super::{SpriteFrameVisibility, SpriteSequence};
use crate::{effect::recipe::SpriteColor, turn::clock::TimerHolds};
use lifestream_render::model::{update_model_uniform, ModelMaterial};

use crate::clock::BattleTime;

use bevy::prelude::*;
use log::error;

/// Retains fixed RGBA multipliers from a sprite controller's local animation.
///
/// Controller birth supplies equal samples. Particle phases update them before
/// render presentation. [`present`] multiplies the sprite's definition color by
/// their interpolation until sequence retirement; scene pause selects the current sample.
#[derive(Component)]
pub(crate) struct SpriteModulation {
    /// Controller-owned preceding normalized RGBA multiplier, in `0..=1` per channel.
    pub previous: Vec4,
    /// Controller-owned current normalized RGBA multiplier, in `0..=1` per channel.
    pub current: Vec4,
}

impl SpriteModulation {
    /// Supplies an unmodified display color before a controller's first update.
    pub(crate) const WHITE: Self = Self {
        previous: Vec4::ONE,
        current: Vec4::ONE,
    };
}

/// Retains frame-template binding and birth color for a sprite part's material instance.
///
/// Sprite birth produces this component. Fixed frame selection replaces its
/// source; [`present`] updates its material through the sequence's last display tick.
#[derive(Component)]
pub(crate) struct SpriteTint {
    /// Frame-selected immutable material template, authoritative until the next frame change.
    pub(super) source: Handle<ModelMaterial>,
    /// Last template copied into the part's material; absence requires copying before presentation.
    pub(super) applied: Option<Handle<ModelMaterial>>,
    /// Birth-owned normalized display color and opacity curve.
    pub(super) color: SpriteColor,
    /// Template-owned normalized opacity latched when its source changes.
    pub(super) alpha: f32,
}

/// Presents sprite color after fixed frame selection and before render extraction.
///
/// Pause holds the current sample. Missing templates or material instances log
/// and retire the sequence so its completion can drain. Immutable bank materials
/// retain their colors while simultaneous births animate independently.
pub(crate) fn present(
    mut commands: Commands,
    time: BattleTime,
    holds: Query<&TimerHolds>,
    sequences: Query<(&SpriteSequence, Option<&SpriteModulation>)>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    mut parts: Query<(
        &ChildOf,
        &SpriteFrameVisibility,
        &MeshMaterial3d<ModelMaterial>,
        &mut SpriteTint,
    )>,
) {
    for (parent, frame, material, mut tint) in &mut parts {
        if !frame.visible {
            continue;
        }
        let entity = parent.parent();
        let Ok((sequence, modulation)) = sequences.get(entity) else {
            continue;
        };
        if tint.applied.as_ref() != Some(&tint.source) {
            let Some(template) = materials.get(&tint.source).cloned() else {
                error!("Battle sprite color aborted: material template is absent");
                commands.entity(entity).despawn();
                continue;
            };
            let Some(mut instance) = materials.get_mut(&material.0) else {
                error!("Battle sprite color aborted: material instance is absent");
                commands.entity(entity).despawn();
                continue;
            };
            tint.alpha = template.uniform.params.x;
            *instance = template;
            tint.applied = Some(tint.source.clone());
        }
        let fraction = if holds.get(sequence.root).is_ok_and(|holds| holds.paused) {
            1.0
        } else {
            time.overstep_fraction()
        };
        let mut color = tint
            .color
            .sample(sequence.frame.saturating_sub(1))
            .lerp(tint.color.sample(sequence.frame), fraction);
        if let Some(modulation) = modulation {
            color *= modulation.previous.lerp(modulation.current, fraction);
        }
        // Sprite geometry has white vertices; display RGB applies before texture modulation.
        let found = update_model_uniform(&mut materials, &material.0, |uniform| {
            uniform.display_mix = color.truncate().extend(1.0);
            uniform.params.x = tint.alpha * color.w;
        });
        if !found {
            error!("Battle sprite color aborted: material instance is absent");
            commands.entity(entity).despawn();
        }
    }
}
