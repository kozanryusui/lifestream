//! Converts loose geometry and paired shape inputs into effect mesh assets.
//!
//! Definitions supply VFS geometry paths or geometry tables and texture
//! pixel dimensions. Loading expands faces and preserves a map back to source
//! vertices. Shape targets may use different face topology; corresponding vertex
//! positions define the deformation.

use super::{
    super::table::{self, ColoredFace, MeshTable, TexturedFace},
    shape::ShapeBuilder,
    MeshAssets, MeshGroup, MeshMaterialPolicy,
};
use crate::{
    catalog::BATTLE_SCALE,
    effect::{
        asset::blend::{EffectBlend, MeshBlend},
        geometry::{
            clip::{ClipFace, ClipGeometry, ClipRule},
            shade::DepthShade,
            ShapeDeformation, ShapeGeometry,
        },
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{geometry::Geometry, texture::image_from_tex_palette};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    battle::{DirectStage, LmdDisplacement, LmdMesh},
    TEX,
};
use std::{io::Cursor, sync::Arc};

/// Selects the source of layout-zero loose geometry.
#[derive(Debug)]
pub enum LmdGeometry {
    /// Reads geometry from a VFS path.
    File(
        /// Definition-owned VFS path for layout-zero geometry.
        &'static str,
    ),
    /// Reads a mesh section of a direct stage package from a VFS path.
    Package {
        /// Definition-owned VFS path of a direct `STAGEnn.DAT` package.
        path: &'static str,
        /// Definition-owned package section index of an LMD mesh, from 1 through the section count minus 2.
        section: usize,
    },
    /// Uses a geometry table that the definition declares.
    Table(
        /// Definition-owned geometry in source units.
        &'static MeshTable,
    ),
}

/// Selects vertex correspondence for loose geometry deformation.
#[derive(Debug)]
pub enum ShapeSource {
    /// Uses another LMD's positions as weight-one targets with matching vertex order.
    Morph(
        /// Definition-owned VFS path for layout-zero geometry.
        &'static str,
    ),
    /// Adds headerless vectors to source positions at weight one.
    Displacement(
        /// Definition-owned VFS path for headerless displacement vectors.
        &'static str,
    ),
    /// Moves every source vertex to an authored position at weight one.
    Positions(
        /// Definition-owned native positions in geometry vertex order.
        ///
        /// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` with the geometry's scale.
        &'static [[i16; 3]],
    ),
    /// Cycles through authored native positions, one list per integer shape weight.
    ///
    /// Weight `w` blends list `floor(w)` toward the next list by `fract(w)`; both
    /// indices wrap modulo the list count. Native `(x, y, z)` converts to Bevy
    /// `(x, -y, -z)` with the geometry's scale.
    Cycle(
        /// Definition-owned position lists in geometry vertex order, with 1..=4096 lists.
        &'static [&'static [[i16; 3]]],
    ),
    /// Cycles through shapes that a definition function computes from the source positions at load.
    ///
    /// The original recomputes some shapes from the mesh's earlier mutable
    /// positions on every update; the function replays that recurrence once.
    /// Weights select shapes as for [`ShapeSource::Cycle`].
    Computed(
        /// Definition-owned function that receives the source positions in Bevy
        /// mesh-local units after the geometry scale and returns 1..=4096 shapes
        /// of the same length.
        ShapeBuilder,
    ),
    /// Cycles through native positions as [`ShapeSource::Cycle`] and darkens faces by depth.
    ///
    /// Each shape write mixes a face's loaded colors toward black by `depth / span`,
    /// limited to 1, where `depth` is the native depth below native Y zero of
    /// the face's highest corner among its first three source corners. Native
    /// Y points down, so the depth is the native Y value.
    ShadedCycle {
        /// Definition-owned position lists in geometry vertex order, with 1..=4096 lists.
        shapes: &'static [&'static [[i16; 3]]],
        /// Definition-owned positive native depth at which a face turns black.
        span: u16,
    },
    /// Clips the source faces against the shape weight as a limit in mesh-local units.
    ///
    /// The faces keep their source corner order, so the rule can address
    /// triangle apexes and quad corner pairs.
    Clip(
        /// Definition-owned reveal rule.
        ClipRule,
    ),
}

/// Loads loose geometry with explicit material bindings and optional shape inputs.
///
/// Source native axes become Bevy mesh-local `(x,-y,-z)`; the positive scale
/// multiplies [`BATTLE_SCALE`]. Texture UVs address the selected image in pixels.
/// Textured groups require a texture or explicit pixel dimensions for later image binding.
/// `uv_size` overrides image dimensions and must be positive. The last
/// `held_quads` textured quads draw the UVs of the quad before them and must
/// leave at least that quad. Palette and blend come from the caller's policy;
/// packed source selectors remain available in the format parser.
#[allow(clippy::too_many_arguments)]
pub(crate) fn load(
    vfs: &VFS,
    data: &LmdGeometry,
    texture: Option<&str>,
    shape: Option<&ShapeSource>,
    uv_size: Option<UVec2>,
    held_quads: u16,
    scale: f32,
    policy: MeshMaterialPolicy,
) -> Result<MeshAssets> {
    ensure!(
        scale.is_finite() && scale > 0.0,
        "LMD geometry scale is invalid"
    );
    let file: LmdMesh;
    let converted: (Vec<TexturedFace>, Vec<ColoredFace>);
    let (vertices, textured, colored): (&[[i16; 3]], &[TexturedFace], &[ColoredFace]) = match data {
        LmdGeometry::File(path) => {
            file = vfs.get_parsed(path)?;
            converted = table::mesh_faces(&file)?;
            (&file.vertices, &converted.0, &converted.1)
        }
        LmdGeometry::Package { path, section } => {
            let package: DirectStage = vfs.get_parsed(path)?;
            file = package
                .meshes
                .into_iter()
                .nth(
                    section
                        .checked_sub(1)
                        .context("stage package section 0 is no mesh")?,
                )
                .context("stage package mesh section is absent")?;
            converted = table::mesh_faces(&file)?;
            (&file.vertices, &converted.0, &converted.1)
        }
        LmdGeometry::Table(mesh) => (mesh.positions, mesh.textured, mesh.colored),
    };
    let held: Vec<TexturedFace>;
    let textured = if held_quads == 0 {
        textured
    } else {
        let quads = textured
            .iter()
            .filter(|face| matches!(face, TexturedFace::Quad { .. }))
            .count();
        ensure!(
            usize::from(held_quads) < quads,
            "LMD held quads leave no source quad"
        );
        let first_held = quads - usize::from(held_quads);
        let source = textured
            .iter()
            .filter_map(|face| match face {
                TexturedFace::Quad { uv, .. } => Some(*uv),
                TexturedFace::Triangle { .. } => None,
            })
            .nth(first_held - 1)
            .context("LMD held quad source is absent")?;
        let mut quad = 0;
        held = textured
            .iter()
            .map(|face| match face {
                TexturedFace::Quad {
                    vertices,
                    brightness,
                    ..
                } => {
                    quad += 1;
                    if quad > first_held {
                        TexturedFace::Quad {
                            vertices: *vertices,
                            uv: source,
                            brightness: *brightness,
                        }
                    } else {
                        face.clone()
                    }
                }
                TexturedFace::Triangle { .. } => face.clone(),
            })
            .collect();
        &held
    };
    let scale = scale * BATTLE_SCALE;
    let positions: Arc<[Vec3]> = vertices
        .iter()
        .map(|[x, y, z]| Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * scale)
        .collect::<Vec<_>>()
        .into();
    ensure!(
        positions.iter().all(|position| position.is_finite()),
        "LMD positions are non-finite"
    );
    let displacement = match shape {
        Some(ShapeSource::Morph(data)) => {
            let target: LmdMesh = vfs.get_parsed(data)?;
            ensure!(
                target.vertices.len() == positions.len(),
                "LMD morph vertex count differs from source"
            );
            Some(
                target
                    .vertices
                    .iter()
                    .zip(positions.iter())
                    .map(|([x, y, z], source)| {
                        Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * scale - *source
                    })
                    .collect::<Vec<_>>(),
            )
        }
        Some(ShapeSource::Positions(targets)) => {
            ensure!(
                targets.len() == positions.len(),
                "LMD shape positions differ from the source vertex count"
            );
            Some(
                targets
                    .iter()
                    .zip(positions.iter())
                    .map(|([x, y, z], source)| {
                        Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * scale - *source
                    })
                    .collect::<Vec<_>>(),
            )
        }
        Some(ShapeSource::Displacement(data)) => {
            let bytes = vfs.get(data)?;
            let displacement =
                LmdDisplacement::from_reader(&mut Cursor::new(bytes), positions.len())?;
            Some(
                displacement
                    .vertices
                    .iter()
                    .map(|[x, y, z]| {
                        Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * scale
                    })
                    .collect::<Vec<_>>(),
            )
        }
        Some(
            ShapeSource::Cycle(_)
            | ShapeSource::Computed(_)
            | ShapeSource::ShadedCycle { .. }
            | ShapeSource::Clip(_),
        )
        | None => None,
    }
    .map(Arc::<[Vec3]>::from);
    // Native depth converts to mesh-local units with the geometry scale.
    let shade_span = match shape {
        Some(ShapeSource::ShadedCycle { span, .. }) => {
            ensure!(*span > 0, "LMD shaded cycle span is zero");
            Some(f32::from(*span) * scale)
        }
        _ => None,
    };
    let cycle = match shape {
        Some(ShapeSource::Cycle(lists) | ShapeSource::ShadedCycle { shapes: lists, .. }) => {
            ensure!(
                (1..=4096).contains(&lists.len()),
                "LMD shape cycle requires 1..=4096 position lists"
            );
            let mut shapes = Vec::new();
            for list in lists.iter() {
                ensure!(
                    list.len() == positions.len(),
                    "LMD shape cycle positions differ from the source vertex count"
                );
                let shape: Arc<[Vec3]> = list
                    .iter()
                    .map(|[x, y, z]| {
                        Vec3::new(f32::from(*x), -f32::from(*y), -f32::from(*z)) * scale
                    })
                    .collect::<Vec<_>>()
                    .into();
                ensure!(
                    shape.iter().all(|position| position.is_finite()),
                    "LMD shape cycle positions are non-finite"
                );
                shapes.push(shape);
            }
            Some(Arc::<[Arc<[Vec3]>]>::from(shapes))
        }
        Some(ShapeSource::Computed(build)) => {
            let shapes = build(&positions)?;
            ensure!(
                (1..=4096).contains(&shapes.len())
                    && shapes.iter().all(|shape| {
                        shape.len() == positions.len()
                            && shape.iter().all(|position| position.is_finite())
                    }),
                "LMD computed shapes are invalid"
            );
            Some(
                shapes
                    .into_iter()
                    .map(Arc::<[Vec3]>::from)
                    .collect::<Vec<_>>()
                    .into(),
            )
        }
        _ => None,
    };
    ensure!(
        displacement
            .as_ref()
            .is_none_or(|values| values.iter().all(|value| value.is_finite())),
        "LMD displacement is non-finite"
    );
    let has_texture = !textured.is_empty();
    ensure!(
        !has_texture || texture.is_some() || uv_size.is_some(),
        "textured LMD requires an image or UV dimensions for birth binding"
    );
    let image = texture
        .map(|path| -> Result<Image> {
            let texture: TEX = vfs.get_parsed(path)?;
            image_from_tex_palette(&texture, policy.palette)
        })
        .transpose()?;
    ensure!(
        uv_size.is_none_or(|size| size.x > 0 && size.y > 0),
        "LMD UV dimensions are empty"
    );
    let texture_size = uv_size.map(|size| size.as_vec2()).or_else(|| {
        image
            .as_ref()
            .map(|image| Vec2::new(image.width() as f32, image.height() as f32))
    });
    let mut parts = Vec::new();
    for textured_part in [true, false] {
        let mut geometry = Geometry {
            positions: Vec::new(),
            normals: Vec::new(),
            colors: Vec::new(),
            uvs: textured_part.then(Vec::new),
        };
        let mut mapping = Vec::new();
        let mut clip_faces = Vec::new();
        let mut clip_corners = Vec::new();
        let mut face_vertices = Vec::new();
        if textured_part {
            let size = texture_size;
            for face in textured {
                let size = size.context("LMD texture dimensions are absent")?;
                // Source quad corners form a strip; reversed triangles use Bevy winding.
                let (vertices, uv, brightness, order): (&[u16], &[[u8; 2]], u8, &[usize]) =
                    match face {
                        TexturedFace::Triangle {
                            vertices,
                            uv,
                            brightness,
                        } => (vertices, uv, *brightness, &[2, 1, 0]),
                        TexturedFace::Quad {
                            vertices,
                            uv,
                            brightness,
                        } => (vertices, uv, *brightness, &[2, 1, 0, 2, 3, 1]),
                    };
                let face_uv = |[u, v]: &[u8; 2]| {
                    Vec2::new(
                        (f32::from(*u) + 0.5) / size.x,
                        (f32::from(*v) + 0.5) / size.y,
                    )
                };
                clip_faces.push(ClipFace {
                    positions: corner_positions(&positions, vertices)?,
                    uvs: uv.iter().map(face_uv).collect(),
                });
                face_vertices.push(order.len());
                for corner in order {
                    clip_corners.push((clip_faces.len() - 1, *corner));
                    let vertex = vertices.get(*corner).context("LMD face corner is absent")?;
                    let [u, v] = uv.get(*corner).context("LMD face UV is absent")?;
                    mapping.push(usize::from(*vertex));
                    geometry
                        .colors
                        .push([brightness, brightness, brightness, 255]);
                    if let Some(uvs) = &mut geometry.uvs {
                        uvs.push([
                            (f32::from(*u) + 0.5) / size.x,
                            (f32::from(*v) + 0.5) / size.y,
                        ]);
                    }
                }
            }
        } else {
            for face in colored {
                let (vertices, rgb, order): (&[u16], &[[u8; 3]], &[usize]) = match face {
                    ColoredFace::Triangle { vertices, rgb } => (vertices, rgb, &[2, 1, 0]),
                    ColoredFace::Quad { vertices, rgb } => (vertices, rgb, &[2, 1, 0, 2, 3, 1]),
                };
                clip_faces.push(ClipFace {
                    positions: corner_positions(&positions, vertices)?,
                    uvs: Vec::new(),
                });
                face_vertices.push(order.len());
                for corner in order {
                    clip_corners.push((clip_faces.len() - 1, *corner));
                    let vertex = vertices.get(*corner).context("LMD face corner is absent")?;
                    let [r, g, b] = rgb.get(*corner).context("LMD face color is absent")?;
                    mapping.push(usize::from(*vertex));
                    geometry.colors.push([*r, *g, *b, 255]);
                }
            }
        }
        if mapping.is_empty() {
            continue;
        }
        for index in &mapping {
            geometry.positions.push(
                *positions
                    .get(*index)
                    .context("LMD vertex mapping is absent")?,
            );
        }
        for triangle in geometry.positions.chunks_exact(3) {
            let [a, b, c] = triangle else {
                bail!("LMD expanded triangle is incomplete");
            };
            let normal = (*b - *a).cross(*c - *a).normalize_or_zero();
            ensure!(normal.is_finite(), "LMD face normal is non-finite");
            geometry.normals.extend([normal; 3]);
        }
        let shade = shade_span.map(|span| DepthShade {
            faces: face_vertices.into(),
            colors: geometry
                .colors
                .iter()
                .map(|color| color.map(|channel| f32::from(channel) / 255.0))
                .collect::<Vec<_>>()
                .into(),
            span,
        });
        // Loose geometry has no source materials, so it draws opaque.
        let material = match &policy.blend {
            MeshBlend::Fixed(blend) => blend.material(None, &policy.depth),
            MeshBlend::Source => EffectBlend::Opaque.material(None, &policy.depth),
        };
        parts.push(MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: (textured_part && image.is_some()).then_some(0),
            shape: match (&displacement, &cycle, shape) {
                (Some(displacement), _, _) => Some(ShapeDeformation::Linear(displacement.clone())),
                (None, Some(cycle), _) => Some(ShapeDeformation::Cycle(cycle.clone())),
                (None, None, Some(ShapeSource::Clip(rule))) => {
                    Some(ShapeDeformation::Clip(Arc::new(ClipGeometry {
                        faces: clip_faces,
                        corners: clip_corners,
                        rule: *rule,
                    })))
                }
                (None, None, _) => None,
            }
            .map(|deformation| {
                Arc::new(ShapeGeometry {
                    positions: positions.clone(),
                    deformation,
                    mapping: mapping.into(),
                    shade,
                })
            }),
        });
    }
    ensure!(!parts.is_empty(), "LMD effect geometry has no faces");
    Ok(MeshAssets {
        parts,
        textures: vec![image],
    })
}

/// Returns a face's corner positions in mesh-local units, in source corner order.
fn corner_positions(positions: &[Vec3], vertices: &[u16]) -> Result<Vec<Vec3>> {
    vertices
        .iter()
        .map(|vertex| {
            positions
                .get(usize::from(*vertex))
                .cloned()
                .context("LMD face corner is absent")
        })
        .collect()
}
