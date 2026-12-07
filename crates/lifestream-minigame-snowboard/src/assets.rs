//! Loads the snowboard models, textures and materials.
//!
//! The scene loads everything from `ff7/data/minigame/snowboard` when it
//! starts and drops it when it ends. The models come from `for_ev.tmd`
//! (story run) or `for_gs.tmd` (Gold Saucer); each TMD object becomes a list
//! of colored and textured triangles. A textured triangle selects its
//! texture slot from its texture page word and its first texture
//! coordinate.
//!
//! # Coordinate space
//!
//! Model vertices stay in model units with Y pointing down.

use crate::data;

use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores},
    texture::blend,
    ModelDepth, ModelLightingMode, ModelMaterial,
};

use anyhow::Result;
use bevy::{
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
};
use lifestream_formats::{MaterialBlendMode, TexturePage, TmdPrimitive, TMD};
use lifestream_vfs::{Language, VFS};

/// Archive directory of the snowboard members.
const DIRECTORY: &str = "ff7/data/minigame/snowboard";
/// First texture slot of the balloon textures.
const BALLOON_SLOTS: usize = 12;
/// Texture slot of the tree texture that the Gold Saucer mirrors.
const MIRRORED_SLOT: usize = 10;

/// Holds a colored triangle of a model.
#[derive(Debug, Clone)]
pub(crate) struct ColorTriangle {
    /// Vertices in model units, in draw order.
    pub vertices: [Vec3; 3],
    /// Vertex colors: red, green, blue.
    pub colors: [[u8; 3]; 3],
}

/// Holds a textured triangle of a model.
#[derive(Debug, Clone)]
pub(crate) struct TexturedTriangle {
    /// Vertices in model units, in draw order.
    pub vertices: [Vec3; 3],
    /// Normalized texture coordinates.
    pub uvs: [[f32; 2]; 3],
    /// Texture slot.
    pub slot: usize,
}

/// Holds the triangles of a TMD object.
#[derive(Debug, Clone, Default)]
pub(crate) struct ModelTriangles {
    /// Colored triangles.
    pub colored: Vec<ColorTriangle>,
    /// Textured triangles.
    pub textured: Vec<TexturedTriangle>,
}

/// Holds the loaded snowboard assets.
#[derive(Resource)]
pub(crate) struct SnowboardAssets {
    /// Triangles per TMD object.
    pub models: Vec<ModelTriangles>,
    /// Material of opaque vertex-colored triangles.
    pub opaque: Handle<ModelMaterial>,
    /// Material of translucent vertex-colored triangles: the ghost.
    pub translucent: Handle<ModelMaterial>,
    /// Material of the shadow, drawn in front of the scene.
    pub shadow: Handle<ModelMaterial>,
    /// Material per texture slot.
    pub slots: Vec<Handle<ModelMaterial>>,
    /// Font texture.
    pub font: Handle<Image>,
    /// Window frame texture.
    pub window: Handle<Image>,
    /// Banner textures `time1` and `time2`.
    pub banners: [Handle<Image>; 2],
    /// Stamp textures `estamp0` and `estamp1`.
    pub stamps: [Handle<Image>; 2],
    /// Story sky tiles `bg0a..=bg0h`.
    pub sky: Vec<Handle<Image>>,
    /// Spray texture.
    pub smoke: Handle<Image>,
}

/// Returns the texture slot of a textured triangle, or `None`.
fn find_slot(page: &TexturePage, uv: [u8; 2]) -> Option<usize> {
    data::TEXTURE_SLOTS.iter().position(|slot| {
        let u = u16::from(uv[0]);
        let v = u16::from(uv[1]);
        page.depth == slot.depth
            && page.x == slot.page_x
            && page.y == slot.page_y
            && slot.origin[0] <= u
            && u < slot.origin[0] + slot.size[0]
            && slot.origin[1] <= v
            && v < slot.origin[1] + slot.size[1]
    })
}

/// Returns the normalized texture coordinate of a texel coordinate in a slot.
///
/// Balloon slots map each corner texel to a texture corner; the Gold
/// Saucer mirrors the tree slot.
fn slot_uv(slot: usize, uv: [u8; 2], story: bool) -> [f32; 2] {
    let Some(table) = data::TEXTURE_SLOTS.get(slot) else {
        return [0.0; 2];
    };
    if (BALLOON_SLOTS..BALLOON_SLOTS + 4).contains(&slot) {
        let u = u32::from(uv[0]);
        let mut corner = 0;
        if u != 0 && (u == 0x9f || (u + 1) % 0x28 != 0) {
            corner = 2;
        }
        if uv[1] & 0x7f != 0 {
            corner += 1;
        }
        return data::BALLOON_UVS[corner];
    }
    let mut u = (f32::from(uv[0]) - f32::from(table.origin[0])) / f32::from(table.size[0]);
    if !story && slot == MIRRORED_SLOT {
        u = 1.0 - u;
    }
    let v = (f32::from(uv[1]) - f32::from(table.origin[1])) / f32::from(table.size[1]);
    [u, v]
}

/// Returns the triangles of the TMD objects.
fn model_triangles(tmd: &TMD, story: bool) -> Vec<ModelTriangles> {
    tmd.objects
        .iter()
        .map(|object| {
            let vertex = |index: u16| {
                object
                    .vertices
                    .get(usize::from(index))
                    .map_or(Vec3::ZERO, |v| {
                        Vec3::new(f32::from(v[0]), f32::from(v[1]), f32::from(v[2]))
                    })
            };
            let mut triangles = ModelTriangles::default();
            for primitive in &object.primitives {
                match primitive {
                    // The game draws vertices 0, 2 and 1.
                    TmdPrimitive::GouraudTriangle { vertices, colors } => {
                        triangles.colored.push(ColorTriangle {
                            vertices: [
                                vertex(vertices[0]),
                                vertex(vertices[2]),
                                vertex(vertices[1]),
                            ],
                            colors: [colors[0], colors[2], colors[1]],
                        });
                    }
                    TmdPrimitive::FlatTexturedTriangle {
                        vertices,
                        uvs,
                        page,
                        ..
                    } => {
                        let Some(slot) = find_slot(page, uvs[0]) else {
                            continue;
                        };
                        triangles.textured.push(TexturedTriangle {
                            vertices: [
                                vertex(vertices[0]),
                                vertex(vertices[2]),
                                vertex(vertices[1]),
                            ],
                            uvs: [
                                slot_uv(slot, uvs[0], story),
                                slot_uv(slot, uvs[2], story),
                                slot_uv(slot, uvs[1], story),
                            ],
                            slot,
                        });
                    }
                }
            }
            triangles
        })
        .collect()
}

impl SnowboardAssets {
    /// Loads the models of the run and the textures.
    pub(crate) fn load(vfs: &VFS, story: bool, stores: &mut ArchiveStores<'_>) -> Result<Self> {
        let mut loader = ArchiveLoader::new(vfs, DIRECTORY);
        let tmd: TMD = loader.parsed(if story { "for_ev.tmd" } else { "for_gs.tmd" })?;
        let models = model_triangles(&tmd, story);
        let mut material = |mode: MaterialBlendMode, texture: Option<Handle<Image>>| {
            let (alpha_mode, _, bias) = blend(&mode).unwrap_or((AlphaMode::Opaque, 1.0, 0.0));
            // The eye triangles lie exactly on the face triangles. Untextured
            // streams take no depth bias, so the textured slots win the depth tie.
            let bias = if texture.is_some() { bias } else { 0.0 };
            // The streams blend with the vertex alpha; the material keeps full
            // alpha.
            let mut material = ModelMaterial::new(alpha_mode, 1.0, bias, texture);
            material.set_lighting_mode(ModelLightingMode::Unlit);
            stores.materials.add(material)
        };
        let opaque = material(MaterialBlendMode::Disabled, None);
        let translucent = material(MaterialBlendMode::AlphaHalf, None);
        let mut slots = Vec::with_capacity(data::TEXTURE_SLOTS.len());
        for slot in &data::TEXTURE_SLOTS {
            let name = member_name(&vfs.language, slot.name);
            let texture = loader.texture(&name, &mut stores.images)?;
            let mode = match slot.blend {
                1 => MaterialBlendMode::AddHalf,
                0 => MaterialBlendMode::AlphaHalf,
                _ => MaterialBlendMode::Disabled,
            };
            slots.push(material(mode, Some(texture)));
        }
        let shadow = {
            let mut shadow = ModelMaterial::new(AlphaMode::Blend, 1.0, 0.0, None);
            shadow.set_lighting_mode(ModelLightingMode::Unlit);
            // The shadow vertices sit at depth 0: in front of the scene.
            shadow.depth = ModelDepth::Overlay;
            stores.materials.add(shadow)
        };
        // Every texture is sampled with clamped edges. The sprite sheets
        // (font, window, banners, stamps, smoke frames) pack their cells
        // edge to edge, so they also sample the nearest texel and keep
        // neighbouring cells out of the cell borders. The sky tiles also
        // sample the nearest texel: rows 96 to 127 of each sky texture are
        // transparent black, and linear filtering mixes them into the opaque
        // row 95, which shows a gray line at the bottom of the sky. Clamping
        // keeps the opposite texture edge out of the border columns where two
        // sky textures meet.
        let mut texture = |name: &str, filter: ImageFilterMode| -> Result<Handle<Image>> {
            let handle = loader.texture(&member_name(&vfs.language, name), &mut stores.images)?;
            if let Some(mut image) = stores.images.get_mut(&handle) {
                image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                    address_mode_u: ImageAddressMode::ClampToEdge,
                    address_mode_v: ImageAddressMode::ClampToEdge,
                    mag_filter: filter,
                    min_filter: filter,
                    ..default()
                });
            }
            Ok(handle)
        };
        let sky = if story {
            [
                "bg0a", "bg0b", "bg0c", "bg0d", "bg0e", "bg0f", "bg0g", "bg0h",
            ]
            .iter()
            .map(|name| texture(&format!("{name}.tex"), ImageFilterMode::Nearest))
            .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        };
        let nearest = ImageFilterMode::Nearest;
        Ok(Self {
            models,
            opaque,
            translucent,
            shadow,
            slots,
            font: texture("cfont.tex", nearest)?,
            window: texture("waku.tex", nearest)?,
            banners: [
                texture("time1.tex", nearest)?,
                texture("time2.tex", nearest)?,
            ],
            stamps: [
                texture("estamp0.tex", nearest)?,
                texture("estamp1.tex", nearest)?,
            ],
            sky,
            smoke: texture("smoke.tex", nearest)?,
        })
    }
}

/// Returns the archive member of the English name `name` in the archive of `language`.
///
/// The translated archives rename their text textures. Other members keep their names.
fn member_name(language: &Language, name: &str) -> String {
    let letter = match language {
        Language::En | Language::Ja => return name.to_string(),
        Language::Fr => "f",
        Language::De => "g",
        Language::Es => "s",
    };
    match name {
        "ea_k.tex" | "eb_k.tex" | "ec_k.tex" | "eg_k.tex" => {
            format!("{letter}{}.tex", name.get(1..2).unwrap_or_default())
        }
        // French drops only the `e`; German and Spanish add their letter before it.
        "eita_k.tex" if *language == Language::Fr => "fita_k.tex".to_string(),
        "eita_k.tex" => format!("{letter}eita_k.tex"),
        "estamp0.tex" | "estamp1.tex" => format!("{letter}{}", name.get(1..).unwrap_or_default()),
        "time1.tex" | "time2.tex" => format!("{letter}{name}"),
        _ => name.to_string(),
    }
}
