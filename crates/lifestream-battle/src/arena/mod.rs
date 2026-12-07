//! Prepares split arena geometry before scene ownership changes.
//!
//! Preparation owns CPU meshes, texture images and material inputs. The viewer
//! registers these assets after acceptance. Layout construction selects mesh
//! instances and fixed-clock transform tracks before loading finishes.

pub(crate) mod carry;
pub(crate) mod fade;
mod layout;
pub(crate) mod motion;
mod spawn;
pub(crate) mod wipe;

pub(super) use motion::advance;
pub(super) use spawn::spawn;

use layout::StageLayout;

use super::catalog::{
    assets::{ModelPackage, ModelSection},
    FormationView, BATTLE_SCALE,
};
use crate::{camera::scene::CameraSetup, shadow};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    geometry::Geometry, texture::image_from_tex_with_edge_colors, ModelDepth, ModelLightingMode,
    ModelMaterial,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    battle::{ModelDescriptor, StagePresentation},
    BattleLayout, MaterialBlendMode, MaterialShading, P, TEX,
};

/// Marks a battle scene whose stage style draws auxiliary models through stage track 1.
///
/// Stage spawning inserts it on the scene root for the scrolling-pairs style
/// (style 2, stage 18) and it stays until the scene root is removed. Effect
/// contexts report it, so that definitions can keep auxiliary models turning
/// with the stage where the original does.
#[derive(Component)]
pub(crate) struct AuxiliaryStageParent;

/// Holds stage assets ready for registration after battle acceptance.
pub(super) struct PreparedStage {
    /// Formation-owned camera bank and initial pose in Bevy battle world units.
    pub camera: CameraSetup,
    /// Initial camera transform in Bevy battle world units, built from the initial pose.
    ///
    /// Preparation fails when the pose has no valid view, so an accepted battle
    /// always constructs its cameras.
    pub view: Transform,
    /// Formation arrangement retained for actor-facing rules throughout the scene.
    pub arrangement: BattleLayout,
    /// Formation flag `0x04`: the party can escape this battle.
    pub escapable: bool,
    /// Formation flag `0x08`: a victory plays the party poses, fanfare and result camera.
    pub victory_pose: bool,
    /// Decoded textures in package order, owned until asset registration.
    pub textures: Vec<Image>,
    /// Polygon groups and their material state in stage submission order.
    pub parts: Vec<StagePart>,
    /// Checked mesh instances and transform tracks selected by the stage companion.
    pub layout: StageLayout,
    /// Common source shadow geometry in Bevy model-local battle units.
    pub shadow: Mesh,
    /// Ground-shadow Y in Bevy battle world units, selected by the stage depth rule.
    pub ground: f32,
}

/// Holds a stage polygon group with resolved material inputs.
pub(super) struct StagePart {
    /// Zero-based source polygon member index, authoritative for stage mesh selection.
    pub member: usize,
    /// Triangle mesh in Bevy battle world units.
    pub mesh: Mesh,
    /// Unlit material awaiting its package texture handle.
    pub material: ModelMaterial,
    /// Texture index checked against the prepared texture list.
    pub texture: Option<usize>,
    /// Whether the first-mesh override places this group in the background pass.
    pub background: bool,
}

/// Owns stage asset handles for the lifetime of the viewer scene root.
///
/// Scene construction produces this component. Mesh instances and stage captures
/// use its groups; despawning the root releases unused source members too.
#[derive(Component)]
pub(super) struct StageGeometry {
    /// Source groups in member order, authoritative until the scene root is removed.
    pub groups: Vec<StageGroup>,
    /// Parent of every stage mesh instance; backdrop leases hide it.
    pub instances: Entity,
    /// Drawn stage mesh instances that mesh-hiding leases select, in draw order.
    pub meshes: Vec<StageInstance>,
    /// Backdrop quad beneath the background camera, hidden while no backdrop lease lives.
    pub backdrop: Entity,
    /// Backdrop-owned material whose display mix supplies the backdrop color.
    pub backdrop_material: Handle<ModelMaterial>,
    /// Depth-tested backdrop quad beneath the battle camera, hidden while no depth backdrop lease lives.
    pub screen: Entity,
    /// Screen-owned material whose display mix supplies the depth backdrop color.
    pub screen_material: Handle<ModelMaterial>,
}

/// Identifies a drawn stage mesh instance for mesh-hiding leases.
pub(super) struct StageInstance {
    /// Zero-based source polygon member index of the instance.
    pub member: usize,
    /// Style-owned sky membership: sky-hiding leases hide this instance.
    pub sky: bool,
    /// Instance entity beneath its transform track.
    pub entity: Entity,
}

/// Lists a battle scene's arena transform tracks in track order.
///
/// Stage spawning inserts it on the scene root; it stays until the root is
/// removed. Effect contexts read the tracks' phases through it, so that
/// definitions can follow or wait for the arena animation.
#[derive(Component)]
pub(crate) struct StageTracks(
    /// Track entities that carry [`motion::StageMotion`], indexed by track number.
    pub Vec<Entity>,
);

/// Binds a source polygon group to its registered render assets.
pub(super) struct StageGroup {
    /// Zero-based source polygon member index used by draw instances.
    pub member: usize,
    /// Mesh asset in Bevy battle world units, owned by the stage scene.
    pub mesh: Handle<Mesh>,
    /// Material asset owned by the stage scene and its visible instances.
    pub material: Handle<ModelMaterial>,
    /// Render layer selected by the first-mesh depth rule.
    pub layer: usize,
}

/// Loads a split stage with checked geometry, texture references and transform tracks.
pub(super) fn prepare(vfs: &VFS, view: &FormationView) -> Result<PreparedStage> {
    ensure!(
        view.stage < 90,
        "stage {} has no split-package mapping",
        view.stage
    );
    let package = ModelPackage::Converted {
        number: 370 + view.stage,
        stem: format!("stage{:02}", view.stage),
    };
    let descriptor: ModelDescriptor =
        vfs.get_parsed(&package.member(vfs, ModelSection::Descriptor)?)?;
    let presentation: StagePresentation =
        vfs.get_parsed(&package.member(vfs, ModelSection::Companion)?)?;
    let count = usize::try_from(descriptor.stage_mesh_count)?;
    let layout = layout::prepare(&presentation, count)?;
    let mut textures = Vec::new();
    for index in 0..descriptor.texture_count {
        let path = package.member(
            vfs,
            ModelSection::Texture {
                index: u16::try_from(index)?,
            },
        )?;
        let tex: TEX = vfs.get_parsed(&path)?;
        textures.push(
            image_from_tex_with_edge_colors(&tex)
                .with_context(|| format!("stage texture {path}"))?,
        );
    }
    let first_mesh_depth = matches!(
        view.stage,
        1 | 10 | 11 | 18 | 27 | 28 | 40 | 68 | 69 | 70 | 71 | 80 | 81 | 85
    );
    let mut parts = Vec::new();
    for index in 0..count {
        let path = package.member(
            vfs,
            ModelSection::Part {
                index: u16::try_from(index)?,
            },
        )?;
        let source: P = vfs.get_parsed(&path)?;
        for (group_index, group) in source.meshes.iter().enumerate() {
            let material = source
                .materials
                .get(group_index)
                .context("missing stage material")?;
            ensure!(
                !matches!(material.shading, MaterialShading::Other(_)),
                "unsupported stage shading mode"
            );
            let mut geometry = Geometry::prepare(&source, group_index, BATTLE_SCALE)
                .with_context(|| format!("stage geometry {path}, group {group_index}"))?;
            if material.shading == MaterialShading::Flat {
                // Reversed winding puts the source triangle's last provoking color first.
                for colors in geometry.colors.chunks_exact_mut(3) {
                    if let Some(color) = colors.first().cloned() {
                        colors.fill(color);
                    }
                }
            }
            let texture = if let Some(texture) = group.texture {
                let texture = usize::try_from(texture)?;
                ensure!(
                    textures.get(texture).is_some(),
                    "missing stage texture {texture}"
                );
                Some(texture)
            } else {
                None
            };
            // Stage draw requests supply opaque vertex alpha; the material controls
            // texture alpha blending. Half blending uses source-alpha factors.
            ensure!(
                matches!(
                    material.blend_mode,
                    MaterialBlendMode::AlphaHalf | MaterialBlendMode::Disabled
                ),
                "unsupported stage blend mode"
            );
            let mut visible = ModelMaterial::new(AlphaMode::Blend, 1.0, 0.0, None);
            visible.set_lighting_mode(ModelLightingMode::Unlit);
            // Stage materials keep the battle renderer's back-face culling.
            visible.cull = true;
            // Stage textures hold only transparent and opaque texels. Filtered edges
            // must not write depth while partly transparent, or farther parts drawn
            // later stay hidden behind a black outline.
            visible.texture_cutout = true;
            let background = index == 0 && !first_mesh_depth;
            visible.depth = if background {
                ModelDepth::Disabled
            } else {
                // The stage draws before effects, which blend over it at any distance.
                ModelDepth::Stage
            };
            parts.push(StagePart {
                member: index,
                mesh: geometry.mesh()?,
                material: visible,
                texture,
                background,
            });
        }
    }
    Ok(PreparedStage {
        arrangement: view.layout,
        escapable: view.escapable,
        victory_pose: view.victory_pose,
        view: view
            .camera
            .initial
            .transform()
            .context("battle camera construction")?,
        camera: view.camera.clone(),
        textures,
        parts,
        layout,
        shadow: shadow::prepare(vfs)?,
        // Native shadow Y -10 or -4 converts through the battle negative-up basis.
        ground: if first_mesh_depth { 10.0 } else { 4.0 } * BATTLE_SCALE,
    })
}
