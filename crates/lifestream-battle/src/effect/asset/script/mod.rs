//! Loads asset sources declared alongside effect animation entries.
//!
//! Runtime starts file decoding on the IO pool. The scene cache constructs
//! Bevy asset handles after decoding finishes and retains them through playback.
//! Declarations use VFS paths, native sprite groups and positive mesh multipliers.

mod atlas;
mod sprite;
mod texture;
/// Supplies standalone texture declarations and registered bindings.
pub use texture::{EffectTexture, PaletteTextureSource, TextureSource};

/// Supplies the blend declarations of effect assets.
pub use super::blend::{EffectBlend, MeshBlend};

use self::atlas::AtlasBank;
use self::sprite::SpriteBank;
/// Supplies jointed geometry declarations for shard pools.
pub use super::joints::JointSource;
/// Supplies generated ring and fan declarations.
pub use super::mesh::annulus::AnnulusSource;
/// Supplies generated closed debris declarations.
pub use super::mesh::bipyramid::BipyramidSource;
/// Supplies generated quads with per-frame vertices.
pub use super::mesh::frames::{FrameMesh, FrameQuad, FrameVertices, FramesSource};
/// Supplies loose geometry sources and their deformation inputs.
pub use super::mesh::lmd::{LmdGeometry, ShapeSource};
/// Supplies generated ground receiver declarations.
pub use super::mesh::patch::PatchSource;
/// Supplies generated image receiver declarations.
pub use super::mesh::quad::{QuadSource, QuadWave};
/// Supplies generated radial receiver declarations.
pub use super::mesh::radial::{RadialRing, RadialSource};
/// Supplies the shape morph declarations of meshes.
pub use super::mesh::shape::MeshMorph;
/// Supplies generated tube declarations.
pub use super::mesh::tube::TubeSource;
use super::{
    joints::{self, JointGeometry},
    mesh::{self, MeshAssets, MeshMaterialPolicy},
    table::SpriteQuad,
};
/// Supplies the face reveal rules of clip shapes.
pub use crate::effect::geometry::clip::ClipRule;
use crate::{
    actor::{auxiliary::AuxiliaryAssets, ActorMotion},
    effect::{
        recipe::{JointAssetId, MeshAssetId, ModelAssetId, SpriteAssetId, TextureAssetId},
        runtime::invocation::EffectBindings,
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{ModelDepth, ModelMaterial};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::{collections::BTreeMap, sync::Arc};

/// Binds sprite source pages to texture paths.
#[derive(Debug)]
pub enum SpriteTextures {
    /// Uses a texture for the table's source page.
    Single(
        /// Script-owned VFS texture path.
        &'static str,
    ),
    /// Resolves signed source page keys to textures.
    Pages(
        /// Script-owned page keys and VFS paths in material order.
        &'static [(i16, &'static str)],
    ),
}

/// Selects source groups in fixed-clock display order.
#[derive(Debug)]
pub enum SpriteFrames {
    /// Displays consecutive zero-based source groups.
    Range {
        /// Inclusive source group index.
        start: usize,
        /// Exclusive source group index; the range must contain 1..=4096 groups.
        end: usize,
    },
    /// Displays explicit source groups, including repetitions.
    Indices(
        /// Script-owned group indices, with 1..=4096 elements.
        &'static [usize],
    ),
    /// Displays every group of the source table, then every group of each appended table.
    ///
    /// Appended tables draw from the source's textures, each with its own
    /// palette row. The bank binds under the source palette row.
    Appended(
        /// Script-owned table sources and zero-based palette rows, in display order.
        &'static [(SpriteTableSource, u8)],
    ),
}

/// Selects the bytes of a sprite table.
#[derive(Debug)]
pub enum SpriteTableSource {
    /// Reads the table from a VFS path.
    File(
        /// Script-owned VFS sprite table path.
        &'static str,
    ),
    /// Uses typed quad groups that the definition declares.
    Table(
        /// Script-owned quad groups in selection order.
        &'static [&'static [SpriteQuad]],
    ),
}

/// Returns the palette row that a packed CLUT word selects: `(clut >> 6) - 480`.
///
/// Packed CLUT words name a palette by its VRAM row; effect textures place
/// their palettes from row 480. Words below row 480 give row 0.
pub const fn palette_row(clut: u16) -> u8 {
    ((clut >> 6).saturating_sub(480)) as u8
}

/// Declares a texture-bound sprite sequence.
#[derive(Debug)]
pub struct SpriteSource {
    /// Script-local bank identity, unique among sprite sources.
    pub asset: SpriteAssetId,
    /// Script-owned sprite table source.
    pub table: SpriteTableSource,
    /// Script-owned source-page texture bindings.
    pub textures: SpriteTextures,
    /// Script-owned zero-based source groups in 15 Hz display order.
    pub frames: SpriteFrames,
    /// Script-owned texture palette row bound by animation recipes.
    pub palette: u8,
    /// Script-owned blend of every frame, from the descriptor mode.
    pub blend: EffectBlend,
    /// Script-owned palette color cycle; absence binds the single row [`SpriteSource::palette`].
    pub cycle: Option<PaletteCycle>,
    /// Script-owned depth policy of every frame; the constructors select [`ModelDepth::Automatic`].
    pub depth: ModelDepth,
}

/// Derives further palette rows of a sprite bank by rotating a range of palette entries.
///
/// This is the original's color cycling, which writes rotated colors into a
/// texture palette on every frame. The bank binds palette keys `0..count`
/// instead of [`SpriteSource::palette`]: key `k` decodes base row
/// [`SpriteSource::palette`] with entry `first + m` taking base entry
/// `first + (m - k) mod count`, so the colors move forward by `k` entries.
/// The `cleared` entries become transparent black under every key. Recipes
/// select a key per birth, so definitions cycle colors with a birth per frame.
#[derive(Debug)]
pub struct PaletteCycle {
    /// Script-owned first rotated palette entry.
    pub first: u8,
    /// Script-owned positive number of rotated entries and of bound keys.
    pub count: u8,
    /// Script-owned palette entries replaced by transparent black under every key.
    pub cleared: &'static [u8],
}

impl SpriteSource {
    /// Declares a sprite table bound to its textures with palette row zero.
    pub const fn new(
        asset: usize,
        table: &'static str,
        textures: SpriteTextures,
        frames: SpriteFrames,
        blend: EffectBlend,
    ) -> Self {
        Self {
            asset: SpriteAssetId(asset),
            table: SpriteTableSource::File(table),
            textures,
            frames,
            palette: 0,
            blend,
            cycle: None,
            depth: ModelDepth::Automatic,
        }
    }

    /// Declares typed quad groups bound to their textures with palette row zero.
    pub const fn table(
        asset: usize,
        table: &'static [&'static [SpriteQuad]],
        textures: SpriteTextures,
        frames: SpriteFrames,
        blend: EffectBlend,
    ) -> Self {
        Self {
            asset: SpriteAssetId(asset),
            table: SpriteTableSource::Table(table),
            textures,
            frames,
            palette: 0,
            blend,
            cycle: None,
            depth: ModelDepth::Automatic,
        }
    }
}

/// Declares a camera-facing quad animated through texture rectangles.
#[derive(Debug)]
pub struct AtlasSource {
    /// Script-owned VFS texture path.
    pub texture: &'static str,
    /// Script-owned blend of every atlas variant, from the descriptor mode.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy for every atlas variant.
    pub depth: ModelDepth,
    /// Script-owned top-left corner in Bevy camera-plane world units, positive Y upward.
    pub origin: Vec2,
    /// Script-owned positive width and height in Bevy world units.
    pub size: Vec2,
    /// Script-owned positive UV width and height in source texture pixels.
    pub uv_size: Vec2,
    /// Script-owned bank identities and UV sequences, with 1..=256 variants.
    pub variants: &'static [AtlasVariant],
    /// Script-owned palette rows loaded for every variant, with 1..=256 distinct entries.
    pub palettes: &'static [u8],
}

/// Declares a display sequence within an atlas source.
#[derive(Debug)]
pub struct AtlasVariant {
    /// Script-local sprite bank identity, unique for each palette binding.
    pub asset: SpriteAssetId,
    /// Script-owned top-left UV coordinates in texture pixels, in 15 Hz display order.
    ///
    /// Conversion adds half a pixel to each origin. There must be 1..=4096 frames.
    pub frames: &'static [[u16; 2]],
}

/// Declares descriptor-bound static geometry.
#[derive(Debug)]
pub struct MeshSource {
    /// Script-local mesh identity, unique among mesh sources.
    pub asset: MeshAssetId,
    /// Script-owned VFS descriptor path; members resolve beside this descriptor.
    pub descriptor: &'static str,
    /// Script-owned VFS geometry directory; absence uses the descriptor's directory.
    pub geometry_directory: Option<&'static str>,
    /// Script-owned VFS texture directory; absence uses the descriptor's directory.
    pub texture_directory: Option<&'static str>,
    /// Positive multiplier applied to native geometry before world-unit conversion.
    pub scale: f32,
    /// Definition-owned weight-one shape target; absence retains static geometry.
    pub morph: Option<mesh::shape::MeshMorph>,
    /// Script-owned blend of every group, from the descriptor mode.
    pub blend: MeshBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
    /// Script-owned zero-based texture palette row.
    pub palette: usize,
    /// Script-owned V mirror: each normalized texture V becomes `pivot - v`; absence keeps the source UVs.
    pub mirror: Option<f32>,
    /// Script-owned back-face culling of every group.
    ///
    /// The battle frame culls back faces unless the effect descriptor sets
    /// flag `0x4000`, and source materials never change that. Sources default
    /// to culling; descriptors with flag `0x4000` declare `false`. Culling
    /// follows the screen winding, so a placement mirrored by a negative scale
    /// culls the opposite side, as the original does.
    pub cull: bool,
}

impl MeshSource {
    /// Declares unscaled geometry with descriptor-relative members, automatic depth, palette row zero and back-face culling.
    pub const fn new(asset: usize, descriptor: &'static str, blend: MeshBlend) -> Self {
        Self {
            asset: MeshAssetId(asset),
            descriptor,
            geometry_directory: None,
            texture_directory: None,
            scale: 1.0,
            morph: None,
            blend,
            depth: ModelDepth::Automatic,
            palette: 0,
            mirror: None,
            cull: true,
        }
    }
}

/// Declares loose geometry with explicit texture and shape inputs.
#[derive(Debug)]
pub struct LmdSource {
    /// Script-local mesh identity, unique among all mesh sources.
    pub asset: MeshAssetId,
    /// Script-owned layout-zero geometry file or geometry table.
    pub mesh: LmdGeometry,
    /// Script-owned positive UV width and height in pixels; absence uses the loaded image size.
    ///
    /// An explicit size permits image binding at mesh birth, including captured images.
    pub uv_size: Option<UVec2>,
    /// Script-owned count of final textured quads that draw the UVs of the quad before them.
    ///
    /// Zero keeps every quad's own UVs. A nonzero count must leave at least one earlier quad.
    pub held_quads: u16,
    /// Script-owned VFS texture path; textured geometry requires this binding.
    pub texture: Option<&'static str>,
    /// Script-owned source of weight-one deformation, matching geometry vertex order.
    pub shape: Option<ShapeSource>,
    /// Positive dimensionless multiplier applied before world-unit conversion.
    pub scale: f32,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
    /// Script-owned zero-based texture palette row.
    pub palette: usize,
}

/// Declares a named auxiliary package loaded before entry execution.
#[derive(Debug)]
pub struct ModelSource {
    /// Script-owned package identity, unique among named model sources.
    pub asset: ModelAssetId,
    /// Script-owned VFS prefix without a member suffix.
    pub prefix: &'static str,
}

/// Declares an asset constructed before an effect entry executes.
#[derive(Debug)]
pub enum EffectAsset {
    /// Constructs untextured rings and fans with a color per radius.
    Annulus(
        /// Script-owned radii, segments, colors and material policy.
        AnnulusSource,
    ),
    /// Constructs closed six-face debris geometry.
    Bipyramid(
        /// Script-owned geometry dimensions and material policy.
        BipyramidSource,
    ),
    /// Constructs tessellated ground geometry and a raised shape pose.
    Patch(
        /// Script-owned dimensions, cell counts, deformation and material policy.
        PatchSource,
    ),
    /// Constructs definition-generated quads with per-frame vertex positions and colors.
    Frames(
        /// Script-owned build function and material policy.
        FramesSource,
    ),
    /// Constructs open tube geometry and a pinched shape pose.
    Tube(
        /// Script-owned dimensions, cell counts, image mapping and material policy.
        TubeSource,
    ),
    /// Constructs a radial image receiver with ring grays and ring height poses.
    Radial(
        /// Script-owned rings, segments, image mapping, height rule and material policy.
        RadialSource,
    ),
    /// Constructs texture-ready quad geometry.
    Quad(
        /// Script-owned dimensions and material policy.
        QuadSource,
    ),
    /// Loads a standalone image for generated geometry.
    Texture(
        /// Script-owned texture and palette source.
        TextureSource,
    ),
    /// Loads a standalone image whose pixel indices read another texture's palette row.
    PaletteTexture(
        /// Script-owned pixel, palette and row source.
        PaletteTextureSource,
    ),
    /// Loads loose geometry with explicit texture and optional shape bindings.
    Lmd(
        /// Script-owned geometry, deformation and material source.
        LmdSource,
    ),
    /// Loads a named skeleton, polygon groups, textures, motion bank and actor streams.
    Model(
        /// Script-owned auxiliary package source.
        ModelSource,
    ),
    /// Constructs quad frames from a texture atlas.
    Atlas(
        /// Script-owned geometry, UV frames and texture source.
        AtlasSource,
    ),
    /// Loads a sprite table and its texture bindings.
    Sprite(
        /// Script-owned sprite source.
        SpriteSource,
    ),
    /// Loads a resource descriptor, polygon groups and textures.
    Mesh(
        /// Script-owned mesh source.
        MeshSource,
    ),
    /// Loads the joint meshes of a direct enemy container for shard pools.
    Joints(
        /// Script-owned identity and container path.
        JointSource,
    ),
    /// Loads the stage's ground shadow mesh with its black, alpha-blended vertex colors.
    Shadow(
        /// Script-local mesh identity, unique among mesh sources.
        MeshAssetId,
    ),
}

/// Retains decoded assets until the runtime constructs their Bevy handles.
pub(crate) struct EffectAssets {
    /// Loader-owned images keyed by script-local texture identity.
    textures: Vec<(TextureAssetId, Image)>,
    /// Loader-owned atlas groups retaining geometry across palette variants.
    atlases: Vec<AtlasBank>,
    /// Loader-owned sprite banks in declaration order.
    sprites: Vec<SpriteBank>,
    /// Loader-owned mesh geometry keyed by script-local identity.
    meshes: Vec<(MeshAssetId, MeshAssets)>,
    /// Loader-owned auxiliary packages keyed by script-local identity.
    models: Vec<(ModelAssetId, AuxiliaryAssets)>,
    /// Loader-owned jointed geometry keyed by script-local identity.
    joints: BTreeMap<JointAssetId, Arc<JointGeometry>>,
}

impl EffectAssets {
    /// Loads declared files and constructs geometry on the runtime's IO worker.
    pub fn load(vfs: &VFS, sources: &[EffectAsset]) -> Result<Self> {
        let mut atlases = Vec::new();
        let mut sprites = Vec::new();
        let mut meshes = Vec::new();
        let mut models = Vec::new();
        let mut textures = Vec::new();
        let mut texture_ids = BTreeMap::new();
        let mut model_ids = BTreeMap::new();
        let mut sprite_ids = BTreeMap::new();
        let mut mesh_ids = BTreeMap::new();
        let mut joint_geometry = BTreeMap::new();
        for source in sources {
            match source {
                EffectAsset::Joints(source) => {
                    ensure!(
                        joint_geometry
                            .insert(source.asset, joints::load(vfs, source)?)
                            .is_none(),
                        "effect declares duplicate jointed geometry"
                    );
                }
                EffectAsset::Patch(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::patch::load(source)?));
                }
                EffectAsset::Bipyramid(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::bipyramid::load(source)?));
                }
                EffectAsset::Frames(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::frames::load(source)?));
                }
                EffectAsset::Tube(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::tube::load(source)?));
                }
                EffectAsset::Annulus(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::annulus::load(source)?));
                }
                EffectAsset::Quad(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::quad::load(source)?));
                }
                EffectAsset::Radial(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((source.asset, mesh::radial::load(source)?));
                }
                EffectAsset::Shadow(asset) => {
                    ensure!(
                        mesh_ids.insert(*asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((*asset, mesh::shadow::load(vfs)?));
                }
                EffectAsset::Texture(source) => {
                    ensure!(
                        texture_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate texture"
                    );
                    textures.push((source.asset, texture::load(vfs, source)?));
                }
                EffectAsset::PaletteTexture(source) => {
                    ensure!(
                        texture_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate texture"
                    );
                    textures.push((source.asset, texture::load_with_palette(vfs, source)?));
                }
                EffectAsset::Lmd(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    meshes.push((
                        source.asset,
                        mesh::lmd::load(
                            vfs,
                            &source.mesh,
                            source.texture,
                            source.shape.as_ref(),
                            source.uv_size,
                            source.held_quads,
                            source.scale,
                            MeshMaterialPolicy {
                                blend: MeshBlend::Fixed(source.blend),
                                depth: source.depth,
                                palette: source.palette,
                                cull: false,
                            },
                        )?,
                    ));
                }
                EffectAsset::Model(source) => {
                    ensure!(
                        model_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate model package"
                    );
                    models.push((source.asset, AuxiliaryAssets::load(vfs, source.prefix)?));
                }
                EffectAsset::Atlas(source) => {
                    ensure!(
                        (1..=256).contains(&source.variants.len())
                            && (1..=256).contains(&source.palettes.len()),
                        "effect atlas requires 1..=256 variants and palette rows"
                    );
                    for variant in source.variants {
                        for palette in source.palettes {
                            ensure!(
                                sprite_ids.insert((variant.asset, *palette), ()).is_none(),
                                "effect declares a duplicate sprite bank and palette"
                            );
                        }
                    }
                    atlases.push(atlas::load(vfs, source)?);
                }
                EffectAsset::Sprite(source) => {
                    let banks = sprite::load(vfs, source)?;
                    for bank in &banks {
                        ensure!(
                            sprite_ids
                                .insert((source.asset, bank.palette), ())
                                .is_none(),
                            "effect declares a duplicate sprite bank and palette"
                        );
                    }
                    sprites.extend(banks);
                }
                EffectAsset::Mesh(source) => {
                    ensure!(
                        mesh_ids.insert(source.asset, ()).is_none(),
                        "effect declares a duplicate mesh"
                    );
                    let (directory, _) = source
                        .descriptor
                        .rsplit_once('/')
                        .context("effect descriptor requires a member directory")?;
                    meshes.push((source.asset, {
                        let mut assets = mesh::load(
                            vfs,
                            source.descriptor,
                            source.geometry_directory.unwrap_or(directory),
                            source.texture_directory.unwrap_or(directory),
                            source.scale,
                            source.morph.as_ref(),
                            MeshMaterialPolicy {
                                blend: source.blend.clone(),
                                depth: source.depth,
                                palette: source.palette,
                                cull: source.cull,
                            },
                        )?;
                        if let Some(pivot) = source.mirror {
                            assets.mirror_v(pivot)?;
                        }
                        assets
                    }));
                }
            }
        }
        Ok(Self {
            textures,
            atlases,
            sprites,
            meshes,
            models,
            joints: joint_geometry,
        })
    }

    /// Constructs runtime bindings on the main thread after file decoding finishes.
    pub fn register(
        self,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ModelMaterial>,
        motions: &mut Assets<ActorMotion>,
    ) -> Result<Arc<EffectBindings>> {
        let mut frames = BTreeMap::new();
        for bank in self.atlases {
            bank.register(images, meshes, materials, &mut frames);
        }
        for bank in self.sprites {
            let key = (bank.asset, bank.palette);
            frames.insert(key, bank.register(images, meshes, materials)?);
        }
        Ok(Arc::new(EffectBindings {
            textures: self
                .textures
                .into_iter()
                .map(|(asset, image)| {
                    let size = UVec2::new(image.width(), image.height());
                    (
                        asset,
                        EffectTexture {
                            image: images.add(image),
                            size,
                        },
                    )
                })
                .collect(),
            frames,
            models: self
                .models
                .into_iter()
                .map(|(asset, model)| (asset, model.register(images, meshes, materials, motions)))
                .collect(),
            meshes: self
                .meshes
                .into_iter()
                .map(|(asset, mesh)| (asset, mesh.register(meshes, images)))
                .collect(),
            joints: self.joints,
        }))
    }
}
