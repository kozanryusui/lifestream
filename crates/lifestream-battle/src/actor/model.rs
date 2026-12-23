//! Converts split packages into actor geometry, skeletons, programs and motion banks.
//!
//! Package loaders own CPU assets until registration. Polygon groups bind to
//! descriptor joints; source gaps remain part of the skeleton. Unsupported initial
//! motions or material inputs return loading errors.

use super::{
    animation::{self, PreparedAnimation},
    appearance::{DisappearanceMode, ModelAppearance},
    geometry, limit_banks, motion,
    placement::{ActorExtent, ActorRole, MarkerHeights},
    points::ActorAttachments,
};
use crate::{
    camera::actor::{self as camera_actor, ActorCamera},
    catalog::{
        assets::{ModelPackage, ModelSection},
        BATTLE_SCALE,
    },
    quirks,
    shadow::ShadowShape,
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    skeleton::Skeleton,
    texture::{image_from_tex_with_sentinel_alpha, IndexedTexture},
    ModelMaterial,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    battle::{
        ActorScriptLayout, ActorScriptMetadata, ActorScripts, ActorShadowOffset, ModelClass,
        ModelDescriptor, MotionBank,
    },
    TEX,
};
use log::error;

/// Holds actor assets awaiting registration.
pub(crate) struct ActorModel {
    /// Package kind used by model-preview facing rules.
    pub role: ActorRole,
    /// Descriptor-owned source joint forest in Bevy model-local units.
    pub skeleton: Skeleton,
    /// Package textures in descriptor order, owned until registration.
    pub textures: Vec<Image>,
    /// Palette data per entry of [`ActorModel::textures`]; absent for direct-color textures.
    pub palettes: Vec<Option<IndexedTexture>>,
    /// Mesh groups attached to source joints.
    pub parts: Vec<ActorPart>,
    /// Package-owned program and converted 15 Hz motion slots.
    pub(super) animation: PreparedAnimation,
    /// Package-owned presentation metadata; absence means no actor metadata.
    pub(super) metadata: Option<ActorMetadata>,
    /// Motion joint of a symmetric ring, see [`MotionJoint::ring`](super::motion::MotionJoint::ring).
    pub(super) ring_joint: Option<usize>,
}

/// Supplies actor presentation values converted from its model metadata.
pub(super) struct ActorMetadata {
    /// Package-owned camera offset factors and relative anchor records.
    pub camera: ActorCamera,
    /// Package-owned shadow dimensions in normalized axis scale and Bevy world units.
    pub shadow: ShadowShape,
    /// Package-owned model-point selectors; absent entries have no model point.
    pub attachments: ActorAttachments,
    /// Package-owned approach and radial distance in Bevy world units.
    pub extent: ActorExtent,
    /// Package-owned selection pointer and status marker heights in Bevy world units.
    pub markers: MarkerHeights,
    /// Package-selected disappearance behavior for model instances.
    pub appearance: ModelAppearance,
    /// Shows the selected weapon member after the body; without it, no weapon displays.
    pub draws_weapon: bool,
    /// Keeps the displayed facing when a hit would turn the actor toward its attacker.
    ///
    /// The model flag sets it; a nonzero class word sets it for enemy models.
    pub keeps_facing: bool,
    /// Party class `0`: weapon member 15 takes its red and green from Cloud's HP.
    pub hp_weapon_color: bool,
}

/// Supplies a polygon group attached to a source joint.
pub(crate) struct ActorPart {
    /// Zero-based descriptor joint; absence selects the implicit animation root.
    pub joint: Option<usize>,
    /// Triangle geometry in Bevy model-local battle units.
    pub mesh: Mesh,
    /// Source material awaiting its package texture handle.
    pub material: ModelMaterial,
    /// Texture index checked against the prepared package.
    pub texture: Option<usize>,
}

/// Model of Joker and Death Dealer, whose cards turn as a ring.
const CARD_RING_MODEL: u16 = 323;

/// Motion joint of the card ring in [`CARD_RING_MODEL`].
const CARD_RING_JOINT: usize = 23;

/// Loads an actor package with the caller-selected initial body motion.
///
/// Party packages also load the motion banks of `limit_effects`.
pub(super) fn prepare(
    vfs: &VFS,
    number: u16,
    slot: u16,
    limit_effects: &[u8],
) -> Result<ActorModel> {
    let layout = match number {
        460..=480 => ActorScriptLayout::Party,
        365..=369 => ActorScriptLayout::UnusedEnemyTail,
        _ => ActorScriptLayout::Enemy,
    };
    let role = if matches!(number, 460..=480) {
        ActorRole::Party
    } else {
        ActorRole::Enemy
    };
    let mut model = load(
        vfs,
        ModelPackage::actor(number)?,
        layout,
        role,
        slot,
        limit_effects,
    )?;
    model.ring_joint = (number == CARD_RING_MODEL).then_some(CARD_RING_JOINT);
    Ok(model)
}

/// Loads a named auxiliary package with its eight-slot actor script layout.
pub(super) fn auxiliary(vfs: &VFS, prefix: &str) -> Result<ActorModel> {
    load(
        vfs,
        ModelPackage::Named {
            prefix: prefix.to_owned(),
        },
        ActorScriptLayout::Auxiliary,
        ActorRole::Enemy,
        0,
        &[],
    )
}

/// Decodes Vincent's low-HP and dead motions on his own skeleton for Sephiroth's model.
fn donor_poses(vfs: &VFS) -> Result<quirks::sephiroth::DonorPoses> {
    let package = ModelPackage::actor(quirks::sephiroth::DONOR)?;
    let descriptor: ModelDescriptor =
        vfs.get_parsed(&package.member(vfs, ModelSection::Descriptor)?)?;
    let bank: MotionBank = vfs.get_parsed(&package.member(vfs, ModelSection::Motion)?)?;
    let decode = |slot: usize| {
        let record = bank
            .records
            .get(slot)
            .with_context(|| format!("Vincent's motion {slot} is absent"))?;
        motion::prepare(record, descriptor.joints.len())
    };
    Ok(quirks::sephiroth::DonorPoses {
        weak: decode(quirks::sephiroth::DONOR_WEAK)?,
        dead: decode(quirks::sephiroth::DONOR_DEAD)?,
    })
}

/// Converts a split model with the caller-selected script layout and initial motion.
fn load(
    vfs: &VFS,
    package: ModelPackage,
    layout: ActorScriptLayout,
    role: ActorRole,
    slot: u16,
    limit_effects: &[u8],
) -> Result<ActorModel> {
    let descriptor: ModelDescriptor =
        vfs.get_parsed(&package.member(vfs, ModelSection::Descriptor)?)?;
    ensure!(descriptor.has_actor_parts, "model has no actor hierarchy");
    let program = if descriptor.has_scripts {
        let bytes = vfs.get(&package.member(vfs, ModelSection::Companion)?)?;
        Some(ActorScripts::from_bytes(&bytes, &layout)?)
    } else {
        None
    };
    let metadata = if let Some(ActorScriptMetadata::Actor { model, camera, .. }) =
        program.as_ref().map(|scripts| &scripts.metadata)
    {
        // Shadow widths are unsigned Q12; the offset is along native Z, so Bevy Z is negated.
        let shadow = ShadowShape {
            scale: Vec2::new(
                f32::from(model.shadow.scale_x),
                f32::from(model.shadow.scale_z),
            ) / 4096.0,
            offset: match model.shadow.offset {
                ActorShadowOffset::Origin => None,
                ActorShadowOffset::Offset(offset) => Some(-f32::from(offset) * BATTLE_SCALE),
            },
        };
        // Party members use the red disappearance.
        let disappearance = match role {
            ActorRole::Party => DisappearanceMode::Red,
            _ => DisappearanceMode::from_model(&model.disappearance),
        };
        Some(ActorMetadata {
            camera: camera_actor::prepare(camera),
            shadow,
            attachments: ActorAttachments {
                selectors: model.attachments.map(|point| point.map(usize::from)),
            },
            extent: ActorExtent {
                distance: f32::from(model.extent) * BATTLE_SCALE,
            },
            // Native Y points down, so Bevy Y negates the heights.
            markers: MarkerHeights {
                pointer: -f32::from(model.pointer_y) * BATTLE_SCALE,
                party_status: -f32::from(model.status_y) * BATTLE_SCALE,
            },
            appearance: ModelAppearance { disappearance },
            draws_weapon: model.draws_weapon,
            keeps_facing: model.keeps_facing
                || (matches!(role, ActorRole::Enemy) && model.class != ModelClass::Standard),
            hp_weapon_color: matches!(role, ActorRole::Party)
                && model.class == ModelClass::Standard,
        })
    } else {
        None
    };
    let skeleton = Skeleton::prepare_battle(&descriptor, BATTLE_SCALE)?;
    let bank: MotionBank = vfs.get_parsed(&package.member(vfs, ModelSection::Motion)?)?;
    let mut animation = animation::prepare(
        bank,
        usize::try_from(descriptor.base_motion_count)?,
        skeleton.joints.len(),
        usize::from(slot),
        program,
    )?;
    if matches!(&package, ModelPackage::Converted { number, .. } if *number == quirks::sephiroth::PACKAGE)
    {
        // Without the borrowed poses, Sephiroth stands while weak or dead.
        if let Err(failure) = donor_poses(vfs).and_then(|donor| {
            quirks::sephiroth::borrow_poses(
                &skeleton,
                &donor,
                animation.program.as_mut(),
                &mut animation.motions,
            )
        }) {
            error!("Sephiroth's borrowed poses failed: {failure:#}");
        }
        // Without the rewrites, his cut passes strike in his idle stance and
        // his item sounds stop each other.
        if let Err(failure) = quirks::sephiroth::rewrite_streams(animation.program.as_mut()) {
            error!("Sephiroth's stream rewrites failed: {failure:#}");
        }
    }
    animation.limits = limit_banks::load(vfs, limit_effects, skeleton.joints.len());
    let mut sources = Vec::new();
    for index in 0..descriptor.texture_count {
        let path = package.member(
            vfs,
            ModelSection::Texture {
                index: u16::try_from(index)?,
            },
        )?;
        let tex: TEX = vfs.get_parsed(&path)?;
        sources.push((path, tex));
    }
    let mut sentinels = vec![None; sources.len()];
    let members: Vec<_> = if descriptor.joints.is_empty() {
        vec![(0, None)]
    } else {
        descriptor
            .joints
            .iter()
            .enumerate()
            .filter(|(_, joint)| joint.has_geometry)
            .map(|(index, _)| (index, Some(index)))
            .collect()
    };
    let mut parts = Vec::new();
    for (index, joint) in members {
        let path = package.member(
            vfs,
            ModelSection::Part {
                index: u16::try_from(index)?,
            },
        )?;
        parts.extend(geometry::prepare(vfs, &path, joint, &mut sentinels)?);
    }
    let mut textures = Vec::new();
    let mut palettes = Vec::new();
    for ((path, tex), sentinel) in sources.iter().zip(&sentinels) {
        // Textures without a bound material keep their 0xfe texels.
        let alpha = sentinel.unwrap_or(0xfe);
        let image = image_from_tex_with_sentinel_alpha(tex, alpha)
            .with_context(|| format!("actor texture {path}"))?;
        textures.push(image);
        palettes.push(IndexedTexture::from_tex(tex, alpha));
    }
    Ok(ActorModel {
        role,
        skeleton,
        textures,
        palettes,
        parts,
        animation,
        metadata,
        ring_joint: None,
    })
}
