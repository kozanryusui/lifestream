//! Plays sprite frames containing ordered material-bound mesh parts.
//!
//! Asset owners supply immutable frame handles. The sequence owns part entities
//! beneath its visual scope, advances frame selection at 15 Hz, and retires every
//! part on exhaustion. Billboard presentation places active parts every render.

use super::{
    tint::{SpriteModulation, SpriteTint},
    Billboard,
};
use crate::effect::runtime::result::LastSample;
use crate::{
    effect::recipe::SpriteColor, presentation::action::PlaybackFault, turn::clock::TimerHolds,
};
use lifestream_render::layer::SceneLayer;
use lifestream_render::model::ModelMaterial;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use log::error;
use std::sync::Arc;

/// Retains a sprite frame's mesh and material parts in authored drawing order.
pub(crate) struct SpriteFrame {
    /// Catalog-owned parts selected together during this 15 Hz frame.
    pub parts: Vec<SpriteFramePart>,
}

/// Binds a sprite mesh run to the material prepared for its texture page.
pub(crate) struct SpriteFramePart {
    /// Catalog-owned mesh handle in Bevy camera-plane battle units.
    pub mesh: Handle<Mesh>,
    /// Catalog-owned material whose texture matches this part's normalized UVs.
    pub material: Handle<ModelMaterial>,
}

/// Holds a part's frame selection gate until the next fixed sequence update.
#[derive(Component)]
pub(crate) struct SpriteFrameVisibility {
    /// Sequence-owned flag consumed by billboard presentation on every render.
    pub visible: bool,
}

/// Owns a finite sprite sequence and its material-bound visual parts.
#[derive(Component)]
pub(crate) struct SpriteSequence {
    /// Scene root supplying pause and playback-fault state until sequence retirement.
    pub root: Entity,
    /// Immutable catalog source frames in bank order, bounded to 1..=4096.
    pub frames: Arc<[SpriteFrame]>,
    /// Birth-selected frame progression, authoritative until sequence retirement.
    pub display: SpriteDisplay,
    /// Zero-based display age in battle frames, held until the next unpaused update.
    pub frame: usize,
    /// Definition-owned camera-local Z angular rate in radians per second until retirement.
    pub rotation_speed: f32,
    /// Sequence-owned part entities in drawing order, bounded to 64 concurrent parts.
    pub parts: Vec<Entity>,
}

/// Retains a birth-selected display schedule without copying the bank's frames.
#[derive(Clone, Debug)]
pub(crate) enum SpriteDisplay {
    /// Displays the bank once, using its frame count as the lifetime.
    Bank,
    /// Holds a selected source frame for a finite duration.
    Hold {
        /// Birth-selected zero-based source-frame index within the bound bank.
        frame: usize,
        /// Definition-owned duration in battle frames, in 1..=4096.
        ticks: u16,
    },
    /// Cycles through the bank for a finite duration.
    Cycle {
        /// Definition-owned duration in battle frames, in 1..=4096.
        ticks: u16,
    },
}

impl SpriteDisplay {
    /// Resolves a source frame for a display age, returning no frame after exhaustion.
    ///
    /// `frames` is the bound bank's frame count. An empty bank supplies no frame.
    pub(crate) fn index_at(&self, age: usize, frames: usize) -> Option<usize> {
        if frames == 0 {
            return None;
        }
        match self {
            Self::Bank => (age < frames).then_some(age),
            Self::Hold { frame, ticks } => (age < usize::from(*ticks)).then_some(*frame),
            Self::Cycle { ticks } => (age < usize::from(*ticks)).then_some(age % frames),
        }
    }
}

/// Starts display age zero under a visual scope after checking source-frame and part limits.
///
/// Call after this tick's [`advance`] barrier so birth displays age zero's source frame.
/// Parts retain captured billboard placement and retire with the sequence or
/// parent scope. Empty frames hide every part while the clock continues.
/// Colored parts own material instances; white births retain the bank's templates.
/// `rotation_speed` uses radians per second around camera-local Z; presentation holds it during pause.
/// `modulation` adds controller-owned normalized RGBA samples and requires private materials.
pub(crate) fn spawn(
    commands: &mut Commands,
    materials: &mut Assets<ModelMaterial>,
    root: Entity,
    scope: Entity,
    frames: Arc<[SpriteFrame]>,
    display: SpriteDisplay,
    color: SpriteColor,
    modulation: Option<SpriteModulation>,
    rotation_speed: f32,
    billboard: &Billboard,
) -> Result<Entity> {
    ensure!(
        !frames.is_empty() && frames.len() <= 4096,
        "sprite sequence requires 1..=4096 frames"
    );
    let count = frames
        .iter()
        .map(|frame| frame.parts.len())
        .max()
        .unwrap_or(0);
    ensure!(count <= 64, "sprite frame exceeds 64 texture runs");
    let fallback = frames.iter().flat_map(|frame| &frame.parts).next();
    let first = frames
        .get(
            display
                .index_at(0, frames.len())
                .context("sprite display has no birth frame")?,
        )
        .context("sprite sequence has no first frame")?;
    // The hierarchy cancels every part when the controller or its visual scope retires.
    let controller = commands
        .spawn((Transform::default(), Visibility::Inherited, ChildOf(scope)))
        .id();
    let mut parts = Vec::new();
    for index in 0..count {
        let current = first.parts.get(index);
        let geometry = current
            .or(fallback)
            .context("sprite sequence geometry is absent")?;
        let tint = if modulation.is_none()
            && matches!(&color, SpriteColor::Fixed { color } if *color == Vec4::ONE)
        {
            None
        } else {
            let template = materials
                .get(&geometry.material)
                .context("sprite color material template is absent")?
                .clone();
            let alpha = template.uniform.params.x;
            Some((
                materials.add(template),
                SpriteTint {
                    source: geometry.material.clone(),
                    applied: Some(geometry.material.clone()),
                    color: color.clone(),
                    alpha,
                },
            ))
        };
        let material = tint.as_ref().map_or_else(
            || geometry.material.clone(),
            |(instance, _)| instance.clone(),
        );
        let part = commands
            .spawn((
                billboard.clone(),
                SpriteFrameVisibility {
                    visible: current.is_some(),
                },
                Mesh3d(geometry.mesh.clone()),
                MeshMaterial3d(material),
                Transform::default(),
                Visibility::Hidden,
                RenderLayers::layer(SceneLayer::Battle.id()),
                ChildOf(controller),
            ))
            .id();
        if let Some((_, tint)) = tint {
            commands.entity(part).insert(tint);
        }
        parts.push(part);
    }
    commands.entity(controller).insert(SpriteSequence {
        root,
        frames,
        display,
        frame: 0,
        rotation_speed,
        parts,
    });
    if let Some(modulation) = modulation {
        commands.entity(controller).insert(modulation);
    }
    Ok(controller)
}

/// Selects existing sequences' next frame before effect births in [`FixedUpdate`].
///
/// Pause and playback faults retain frame selection. Missing scene ownership or
/// exhaustion retires the controller and its part entities together.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    mut sequences: Query<(Entity, &mut SpriteSequence)>,
    mut parts: Query<(
        &mut Mesh3d,
        &mut MeshMaterial3d<ModelMaterial>,
        &mut SpriteFrameVisibility,
        Option<&mut SpriteTint>,
    )>,
) {
    for (entity, mut sequence) in &mut sequences {
        let scene = roots.get(sequence.root);
        if scene
            .as_ref()
            .is_ok_and(|(holds, fault)| fault.is_some() || holds.is_some_and(|holds| holds.paused))
        {
            continue;
        }
        let next = sequence.frame.checked_add(1);
        let source = next.and_then(|next| sequence.display.index_at(next, sequence.frames.len()));
        if scene.is_err() || source.is_none() {
            commands.entity(entity).despawn();
            continue;
        }
        let (Some(next), Some(source)) = (next, source) else {
            continue;
        };
        let Some(frame) = sequence.frames.get(source) else {
            error!("Battle sprite aborted: display frame is absent");
            commands.entity(entity).despawn();
            continue;
        };
        for (index, part) in sequence.parts.iter().enumerate() {
            let Ok((mut mesh, mut material, mut visibility, tint)) = parts.get_mut(*part) else {
                error!("Battle sprite aborted: display part is absent");
                commands.entity(entity).despawn();
                break;
            };
            visibility.visible = false;
            if let Some(current) = frame.parts.get(index) {
                mesh.0 = current.mesh.clone();
                if let Some(mut tint) = tint {
                    tint.source = current.material.clone();
                } else {
                    material.0 = current.material.clone();
                }
                visibility.visible = true;
            }
        }
        sequence.frame = next;
    }
}

impl LastSample for SpriteSequence {
    fn last_sample(&self) -> bool {
        self.display
            .index_at(self.frame.saturating_add(1), self.frames.len())
            .is_none()
    }
}
