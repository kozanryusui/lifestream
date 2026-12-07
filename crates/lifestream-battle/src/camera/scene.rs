//! Prepares scene camera banks and retains authoritative view samples.
//!
//! Formation loading selects the bank and converts four native camera poses.
//! Arena construction transfers the catalog and rig to the battle root. Fixed
//! camera execution writes the rig; render cameras borrow its interpolated pose.

use crate::{catalog::BATTLE_SCALE, presentation::TransformSamples};
use lifestream_app::vfs::VFS;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{battle::CameraBank, BattleLayout, CameraData};
use std::sync::Arc;

/// Supplies eye and look-at coordinates in Bevy battle world space.
#[derive(Clone, Debug)]
pub struct CameraPose {
    /// Producer-owned camera eye in Bevy battle world units.
    pub eye: Vec3,
    /// Producer-owned look-at point in Bevy battle world units.
    pub focus: Vec3,
}

impl CameraPose {
    /// Builds a camera transform after checking finite, distinct eye and focus.
    pub fn transform(&self) -> Result<Transform> {
        ensure!(
            self.eye.is_finite() && self.focus.is_finite(),
            "camera coordinates are non-finite"
        );
        let forward = (self.focus - self.eye)
            .try_normalize()
            .context("camera direction cannot be normalized")?;
        ensure!(
            forward.cross(Vec3::Y).length_squared() > f32::EPSILON,
            "camera forward is parallel to up"
        );
        Ok(Transform::from_translation(self.eye).looking_at(self.focus, Vec3::Y))
    }
}

/// Owns formation poses and typed programs for the battle scene lifetime.
#[derive(Component, Clone, Debug)]
pub(crate) struct CameraCatalog {
    /// Preparation-owned selected file bank retained by the scene and active programs.
    pub bank: Arc<CameraBank>,
    /// Preparation-converted formation poses in Bevy battle world units; selectors require bounds checks.
    pub poses: [CameraPose; 4],
    /// Formation-selected mandatory action view; native stage `0x4e` overrides Fixed camera settings.
    pub always_auto: bool,
}

/// Supplies a scene catalog and initial view before arena registration.
#[derive(Clone, Debug)]
pub(crate) struct CameraSetup {
    /// Caller-selected initial eye and focus in Bevy battle world units.
    pub initial: CameraPose,
    /// Formation pre-battle camera byte; selects the preset that opens the battle.
    pub opening: u8,
    /// Preparation-owned formation poses and bytecode bank.
    pub catalog: CameraCatalog,
}

/// Retains fixed camera publication on the battle root.
#[derive(Component)]
pub(crate) struct CameraRig {
    /// Fixed-owned current eye and focus in Bevy battle world units.
    pub pose: CameraPose,
    /// Fixed-owned preceding eye-to-focus distance in Bevy world units for render interpolation.
    pub previous_distance: f32,
    /// Fixed-owned unit-rotation samples consumed until the next tick by render cameras.
    pub samples: TransformSamples,
    /// Camera-selected formation pose index retained through action boundaries.
    pub formation: usize,
    /// Action scope whose camera selection camera execution applied last; `None` before the first action.
    pub scope: Option<Entity>,
    /// Whether the first unpaused camera tick has run; spawning clears it.
    ///
    /// The first tick snaps both samples to the opening view, so the first battle
    /// frame never interpolates from the scene's initial camera.
    pub entered: bool,
}

/// Marks render cameras consuming the parent scene's view samples.
#[derive(Component)]
pub(crate) struct BattleCamera;

/// Converts native battle XYZ into Bevy world coordinates at the catalog boundary.
pub(crate) fn vector(native: &[i16; 3]) -> Vec3 {
    Vec3::new(
        f32::from(native[0]),
        -f32::from(native[1]),
        -f32::from(native[2]),
    ) * BATTLE_SCALE
}

/// Selects the layout's camera bank and converts its formation poses.
pub(crate) fn prepare(
    vfs: &VFS,
    layout: &BattleLayout,
    data: &CameraData,
    stage: u16,
    opening: u8,
) -> Result<CameraSetup> {
    let bank = match layout {
        BattleLayout::Normal | BattleLayout::Preemptive | BattleLayout::ForcedFrontRow => 0,
        BattleLayout::BackAttack => 1,
        BattleLayout::SideAttack
        | BattleLayout::PincerAttack
        | BattleLayout::PincerAttack2
        | BattleLayout::SideAttack2
        | BattleLayout::SideAttack3 => 2,
        BattleLayout::None => bail!("formation camera layout is absent"),
    };
    let bank = Arc::new(vfs.get_parsed(&format!("ff7/data/lang/battle/camdat{bank}.bin"))?);
    let poses = data.poses.each_ref().map(|pose| CameraPose {
        eye: vector(&[pose.position.x, pose.position.y, pose.position.z]),
        focus: vector(&[pose.focus.x, pose.focus.y, pose.focus.z]),
    });
    let initial = poses
        .first()
        .context("formation idle pose is absent")?
        .clone();
    initial.transform()?;
    Ok(CameraSetup {
        initial,
        opening,
        catalog: CameraCatalog {
            bank,
            poses,
            always_auto: stage == 0x4e,
        },
    })
}
