//! Splits shape snapshots into finite material-bound triangle or quad clips.
//!
//! Birth execution reads immutable mesh templates, copies face attributes and
//! samples launch, spin and release from the invocation. Each face owns geometry
//! and material handles through ordinary mesh playback. Templates stay unchanged.
//! Faces whose path selects [`FragmentBlend::Additive`] on some frames carry
//! [`FragmentBlends`]; [`blend`] switches their material blend per sample.

use super::{MeshAlpha, MeshPart, MeshPlacement, MeshSequence, MeshVisual, ScreenCenter};
use crate::catalog::BATTLE_RATE;
use crate::effect::recipe::{
    FragmentBlend, FragmentDraw, FragmentFace, FragmentFaces, FragmentFade, FragmentFloor,
    FragmentLaunch, FragmentRecipe, FragmentSnapshot, FragmentSource, MeshSample,
};
use lifestream_render::model::ModelMaterial;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Maximum independently moving triangle or quad faces accepted by a mesh split.
const MAX_FACES: usize = 1024;
/// Maximum fixed pose samples allocated by a mesh split.
const MAX_SAMPLES: usize = 65536;

/// Holds a face's private geometry and finite playback before entity submission.
pub(crate) struct FragmentBirth {
    /// Birth-owned centered triangle or quad in Bevy world units or logical pixels, selected by snapshot.
    pub mesh: Mesh,
    /// Birth-owned material retaining the selected image and source depth behavior.
    pub material: ModelMaterial,
    /// Birth-captured face centroid in Bevy world units or logical pixels, selected by snapshot.
    pub anchor: Vec3,
    /// Birth-owned fixed poses and opacity in 15 Hz display order.
    pub samples: Arc<[MeshSample]>,
    /// Birth-owned screen basis; absence preserves world placement.
    pub placement: Option<MeshPlacement>,
    /// Birth-owned blend per sample; absence draws every sample with the birth material's blend.
    pub blends: Option<FragmentBlends>,
    /// Definition-owned choice to zoom the face with [`super::ViewCover`].
    pub cover: bool,
}

/// Selects a fragment face's material blend for each of its samples.
///
/// The invocation inserts this beside the face's [`MeshSequence`] when its
/// path selects [`FragmentBlend::Additive`] on a frame. [`blend`] applies the
/// selection of the current sample on every render update. The face's
/// material belongs to the birth, so despawning the clip on exhaustion or
/// cancellation removes the selection without restoring shared state.
#[derive(Component)]
pub(crate) struct FragmentBlends {
    /// Birth material's alpha mode, drawn on [`FragmentBlend::Material`] samples.
    material: AlphaMode,
    /// Path-owned blend per sample in 15 Hz display order, as long as the samples.
    frames: Arc<[FragmentBlend]>,
}

/// Sets each blended fragment face's material blend to its current sample's selection.
///
/// Runs in [`PostUpdate`] with the mesh presenters. Mesh playback selects the
/// sample in the fixed update; scene pause holds it. Missing selections keep
/// the last blend. The face's blend belongs to this system: it clears the
/// cutout of [`MeshAlpha`], so that [`super::present`] does not set the
/// cutout mode back over an additive sample.
pub(crate) fn blend(
    sequences: Query<(&MeshSequence, &FragmentBlends, &Children)>,
    mut parts: Query<(&MeshMaterial3d<ModelMaterial>, &mut MeshAlpha), With<MeshVisual>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (sequence, blends, children) in &sequences {
        let mode = match blends.frames.get(sequence.frame) {
            Some(FragmentBlend::Material) => blends.material,
            Some(FragmentBlend::Additive) => AlphaMode::Add,
            None => continue,
        };
        for child in children.iter() {
            let Ok((handle, mut alpha)) = parts.get_mut(child) else {
                continue;
            };
            if alpha.cutout.is_some() {
                alpha.cutout = None;
            }
            // Writes only on a change, so unchanged materials keep their prepared pipelines.
            if materials
                .get(&handle.0)
                .is_some_and(|material| material.alpha_mode != mode)
            {
                if let Some(mut material) = materials.get_mut(&handle.0) {
                    material.set_alpha_mode(mode);
                }
            }
        }
    }
}

/// Snapshots a mesh's shape and expands its triangles into bounded finite clips.
///
/// Geometry uses triangle-list topology, XYZ positions, RGBA colors and optional
/// UV coordinates. Indexed and expanded triangles retain render order. Normals
/// drive signed launch speeds; spin rotates around each face's centroid. The
/// split accepts at most 1024 triangle or quad faces and 65536 fixed samples before submission.
/// `anchor` supplies a world origin; screen snapshots use a logical pixel basis.
/// `snapshot` supplies the mesh-local pose,
/// shape weight, phase and material controls captured from the definition or visual slot.
/// `sources` holds the recipe's birth-sampled points for its path.
/// Callers supply recipes accepted by [`crate::effect::recipe::EffectOperation::check`].
pub(crate) fn prepare(
    recipe: &FragmentRecipe,
    parts: &[MeshPart],
    anchor: Vec3,
    snapshot: &MeshSample,
    meshes: &Assets<Mesh>,
    sources: &[FragmentSource],
    random: &mut SmallRng,
) -> Result<Vec<FragmentBirth>> {
    ensure!(anchor.is_finite(), "fragment anchor is non-finite");
    let mut births = Vec::new();
    let mut faces = Vec::new();
    let mut sample_count = 0;
    let face_vertices = match recipe.faces {
        FragmentFaces::Triangles => 3,
        FragmentFaces::Quads => 6,
    };
    for part in parts {
        let mut source = meshes
            .get(&part.mesh)
            .context("fragment mesh template is absent")?
            .clone();
        ensure!(
            source.primitive_topology() == PrimitiveTopology::TriangleList,
            "fragment source requires triangle-list geometry"
        );
        if let Some(shape) = &part.shape {
            shape.write(&mut source, snapshot.shape, snapshot.phase)?;
        } else {
            ensure!(
                snapshot.shape == 0.0,
                "fragment shape weight requires shape inputs"
            );
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            source.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            bail!("fragment source requires XYZ positions");
        };
        let normal_positions = match &recipe.motion.launch {
            FragmentLaunch::Normal {
                shape: Some(weight),
                ..
            }
            | FragmentLaunch::Centroid {
                shape: Some(weight),
                ..
            } => {
                let mut normal_source = source.clone();
                part.shape
                    .as_ref()
                    .context("fragment launch-normal shape requires shape inputs")?
                    .write(&mut normal_source, *weight, snapshot.phase)?;
                let Some(VertexAttributeValues::Float32x3(positions)) =
                    normal_source.attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    bail!("fragment launch-normal source requires XYZ positions");
                };
                Cow::Owned(positions.clone())
            }
            _ => Cow::Borrowed(positions.as_slice()),
        };
        let Some(VertexAttributeValues::Float32x4(colors)) =
            source.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            bail!("fragment source requires RGBA colors");
        };
        let uvs = match source.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(uvs)) => Some(uvs),
            None => None,
            _ => bail!("fragment source UV format is unsupported"),
        };
        let indices = match source.indices() {
            Some(indices) => indices.iter().collect::<Vec<_>>(),
            None => (0..positions.len()).collect(),
        };
        ensure!(
            indices.len() % face_vertices == 0
                && births.len() + indices.len() / face_vertices <= MAX_FACES,
            "fragment face count exceeds its bound or contains an incomplete triangle"
        );
        for indices in indices.chunks_exact(face_vertices) {
            let mut vertices = Vec::with_capacity(face_vertices);
            let mut face_colors = Vec::with_capacity(face_vertices);
            let mut face_uvs = Vec::with_capacity(face_vertices);
            for index in indices {
                let position =
                    Vec3::from_array(*positions.get(*index).context("fragment vertex is absent")?);
                let color = *colors
                    .get(*index)
                    .context("fragment vertex color is absent")?;
                ensure!(
                    position.is_finite() && color.iter().all(|channel| channel.is_finite()),
                    "fragment vertex or color is non-finite"
                );
                vertices.push(position);
                face_colors.push(color);
                if let Some(uvs) = uvs {
                    let uv = *uvs.get(*index).context("fragment UV is absent")?;
                    ensure!(
                        uv.iter().all(|coordinate| coordinate.is_finite()),
                        "fragment UV is non-finite"
                    );
                    face_uvs.push(uv);
                }
            }
            let [a, b, c, ..] = vertices.as_slice() else {
                bail!("fragment triangle is incomplete");
            };
            let center = match recipe.faces {
                FragmentFaces::Triangles => *a / 3.0 + *b / 3.0 + *c / 3.0,
                FragmentFaces::Quads => {
                    // Expanded triangles repeat their diagonal endpoints; each corner contributes once.
                    let mut corners = Vec::with_capacity(4);
                    for vertex in &vertices {
                        if !corners.contains(vertex) {
                            corners.push(*vertex);
                        }
                    }
                    ensure!(
                        corners.len() == 4,
                        "fragment triangle pair does not contain four quad corners"
                    );
                    corners.iter().map(|corner| *corner / 4.0).sum::<Vec3>()
                }
            };
            let normal = (*b - *a).cross(*c - *a).normalize_or_zero();
            let mut launch_vertices = Vec::with_capacity(3);
            for index in indices {
                launch_vertices.push(Vec3::from_array(
                    *normal_positions
                        .get(*index)
                        .context("fragment launch-normal vertex is absent")?,
                ));
            }
            let [launch_a, launch_b, launch_c, ..] = launch_vertices.as_slice() else {
                bail!("fragment launch triangle is incomplete");
            };
            let launch_normal = ((*launch_b - *launch_a) * snapshot.transform.scale)
                .cross((*launch_c - *launch_a) * snapshot.transform.scale)
                .normalize_or_zero();
            let world_normal = snapshot.transform.rotation * launch_normal;
            let world_center = snapshot.transform.rotation * (center * snapshot.transform.scale);
            ensure!(
                center.is_finite() && normal.is_finite() && launch_normal.is_finite(),
                "fragment centroid or normal is non-finite"
            );
            let samples = match &recipe.motion.path {
                // Path poses replace these samples after every face is known.
                Some(_) => {
                    faces.push(FragmentFace {
                        centroid: center,
                        corners: vertices.clone(),
                    });
                    Arc::from([])
                }
                None => {
                    let delay = (births.len() % usize::from(recipe.release.groups)) as u16
                        * recipe.release.interval;
                    let duration = recipe.ticks.min(delay + recipe.release.fade);
                    sample_count += usize::from(duration);
                    ensure!(
                        sample_count <= MAX_SAMPLES,
                        "fragment pose count exceeds {MAX_SAMPLES}"
                    );
                    let spin = Vec3::new(
                        random.random_range(recipe.motion.spin_min.x..=recipe.motion.spin_max.x),
                        random.random_range(recipe.motion.spin_min.y..=recipe.motion.spin_max.y),
                        random.random_range(recipe.motion.spin_min.z..=recipe.motion.spin_max.z),
                    );
                    let velocity = match &recipe.motion.launch {
                        FragmentLaunch::Normal { speed, .. } => world_normal * *speed,
                        FragmentLaunch::Radial { rate, vertical } => Vec3::new(
                            world_center.x * *rate,
                            random.random_range(vertical.x..=vertical.y),
                            world_center.z * *rate,
                        ),
                        FragmentLaunch::Centroid { rate, min, max, .. } => {
                            // The launch centroid uses the launch shape; each corner contributes once.
                            let mut corners: Vec<Vec3> = Vec::with_capacity(4);
                            for vertex in &launch_vertices {
                                if !corners.contains(vertex) {
                                    corners.push(*vertex);
                                }
                            }
                            let launch_center =
                                corners.iter().sum::<Vec3>() / corners.len().max(1) as f32;
                            let world_launch = snapshot.transform.rotation
                                * (launch_center * snapshot.transform.scale);
                            let amount =
                                Vec3::new(random.random(), random.random(), random.random());
                            (world_launch + snapshot.transform.translation) * rate
                                + min * (Vec3::ONE - amount)
                                + max * amount
                        }
                    };
                    motion(
                        recipe,
                        snapshot,
                        world_center.y,
                        velocity,
                        spin,
                        delay,
                        duration,
                    )?
                }
            };
            let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
            let centered = vertices
                .iter()
                .map(|point| *point - center)
                .collect::<Vec<_>>();
            ensure!(
                centered.iter().all(|point| point.is_finite()),
                "fragment centered geometry is non-finite"
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_POSITION,
                centered
                    .iter()
                    .map(|point| point.to_array())
                    .collect::<Vec<_>>(),
            );
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_NORMAL,
                vec![normal.to_array(); face_vertices],
            );
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, face_colors);
            if uvs.is_some() {
                mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, face_uvs);
            }
            let mut material = part.material.clone();
            match &recipe.release.mode {
                FragmentFade::Opacity => material.set_alpha_mode(AlphaMode::Blend),
                FragmentFade::Additive(_) => material.set_alpha_mode(AlphaMode::Add),
                FragmentFade::Constant | FragmentFade::Switched { .. } => {}
            }
            let blends = match &recipe.release.mode {
                FragmentFade::Switched { additive, .. } if recipe.motion.path.is_none() => {
                    Some(FragmentBlends {
                        material: material.alpha_mode,
                        frames: (0..samples.len())
                            .map(|age| {
                                if age >= usize::from(*additive) {
                                    FragmentBlend::Additive
                                } else {
                                    FragmentBlend::Material
                                }
                            })
                            .collect(),
                    })
                }
                _ => None,
            };
            births.push(FragmentBirth {
                mesh,
                material,
                anchor: anchor + snapshot.transform.transform_point(center),
                samples,
                blends,
                cover: recipe.cover,
                placement: match &recipe.snapshot {
                    FragmentSnapshot::Screen { origin, units, .. } => Some(MeshPlacement::Screen(
                        ScreenCenter::Fixed(*origin),
                        Some(*units),
                    )),
                    FragmentSnapshot::Geometry { .. } | FragmentSnapshot::Visual { .. } => None,
                },
            });
        }
    }
    ensure!(!births.is_empty(), "fragment source has no faces");
    ensure!(
        births.iter().all(|birth| birth.anchor.is_finite()),
        "fragment world centroid is non-finite"
    );
    if let Some(path) = &recipe.motion.path {
        let draws = path.draws(&faces, recipe.sources.as_ref().map(|_| sources), random)?;
        ensure!(
            draws.len() == births.len(),
            "fragment path returned poses for a different face count"
        );
        for (birth, draws) in births.iter_mut().zip(draws) {
            ensure!(
                (1..=usize::from(recipe.ticks)).contains(&draws.len()),
                "fragment path pose count is invalid"
            );
            sample_count += draws.len();
            ensure!(
                sample_count <= MAX_SAMPLES,
                "fragment pose count exceeds {MAX_SAMPLES}"
            );
            birth.samples = placed(recipe, snapshot, &draws)?;
            if draws
                .iter()
                .any(|draw| draw.blend == FragmentBlend::Additive)
            {
                birth.blends = Some(FragmentBlends {
                    material: birth.material.alpha_mode,
                    frames: draws.into_iter().map(|draw| draw.blend).collect(),
                });
            }
        }
        if let Some(colors) = path.colors(&faces)? {
            ensure!(
                colors.len() == births.len()
                    && colors.iter().all(|color| {
                        color.is_finite()
                            && color.cmpge(Vec3::ZERO).all()
                            && color.cmple(Vec3::ONE).all()
                    }),
                "fragment path colors are invalid"
            );
            for (birth, color) in births.iter_mut().zip(colors) {
                // The face color replaces vertex RGB and keeps the source alpha.
                let Some(VertexAttributeValues::Float32x4(vertices)) =
                    birth.mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
                else {
                    bail!("fragment face requires RGBA colors");
                };
                for vertex in vertices.iter_mut() {
                    vertex[0] = color.x;
                    vertex[1] = color.y;
                    vertex[2] = color.z;
                }
            }
        }
    }
    Ok(births)
}

/// Returns the opacity and the black mix weight of the release fade on a frame after release.
fn fade(recipe: &FragmentRecipe, elapsed: u16) -> (f32, f32) {
    let fade = (f32::from(elapsed) / f32::from(recipe.release.fade)).min(1.0);
    match &recipe.release.mode {
        FragmentFade::Constant => (1.0, 0.0),
        FragmentFade::Opacity => (1.0 - fade, 0.0),
        FragmentFade::Additive(intensities) | FragmentFade::Switched { intensities, .. } => {
            let intensity = intensities
                .get(usize::from(elapsed))
                .or(intensities.last())
                .map_or(1.0, |value| *value);
            (1.0, 1.0 - intensity)
        }
    }
}

/// Composes the snapshot tint and a black mix weight into a target RGB and total mix weight.
fn mix(snapshot: &MeshSample, black: f32) -> Vec4 {
    let weight = snapshot.display_mix.w * (1.0 - black) + black;
    let color = if weight > 0.0 {
        snapshot.display_mix.truncate() * (snapshot.display_mix.w * (1.0 - black) / weight)
    } else {
        Vec3::ZERO
    };
    color.extend(weight)
}

/// Samples position-first motion, centroid spin and material fades through finite release ages.
///
/// Displacement uses Bevy world units or screen-local logical pixels. Spin uses Euler radians
/// in the recipe's order. Each sample precedes its position and velocity update; unreleased
/// faces hold identity. `center` is the face centroid's Y relative to the snapshot origin,
/// which [`FragmentFloor::Ground`] tests against.
fn motion(
    recipe: &FragmentRecipe,
    snapshot: &MeshSample,
    center: f32,
    mut velocity: Vec3,
    spin: Vec3,
    delay: u16,
    duration: u16,
) -> Result<Arc<[MeshSample]>> {
    let mut samples = Vec::with_capacity(usize::from(duration));
    let mut position = Vec3::ZERO;
    if recipe.motion.advance_first {
        position += velocity / BATTLE_RATE;
        velocity *= recipe.motion.velocity_scale;
        velocity += recipe.motion.acceleration / BATTLE_RATE;
    }
    for age in 0..duration {
        let elapsed = age.saturating_sub(delay);
        let angles = spin * (f32::from(elapsed) / BATTLE_RATE);
        ensure!(
            position.is_finite() && angles.is_finite(),
            "fragment motion is non-finite"
        );
        let (opacity, black) = fade(recipe, elapsed);
        samples.push(MeshSample {
            transform: Transform {
                translation: position,
                rotation: recipe.motion.spin_order.rotation(angles) * snapshot.transform.rotation,
                scale: snapshot.transform.scale,
            },
            opacity: opacity * snapshot.opacity,
            display_mix: mix(snapshot, black),
            texture_offset: snapshot.texture_offset,
            ..MeshSample::IDENTITY
        });
        if age >= delay {
            position += velocity / BATTLE_RATE;
            velocity *= recipe.motion.velocity_scale;
            velocity += recipe.motion.acceleration / BATTLE_RATE;
            match &recipe.motion.floor {
                Some(FragmentFloor::Ground(height)) if center + position.y < *height => {
                    position.y = *height - center;
                    velocity.x = 0.0;
                    velocity.y = 0.0;
                }
                Some(FragmentFloor::Bounce {
                    height,
                    restitution,
                }) if position.y < *height => {
                    position.y = *height;
                    if velocity.y < 0.0 {
                        velocity.y = -velocity.y * restitution;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(samples.into())
}

/// Places path poses through the snapshot transform and applies the release fade from the first pose.
///
/// A pose maps a centroid-relative vertex `v` to `centroid + translation +
/// rotation * (scale * v)` in mesh-local axes; the snapshot transform then
/// rotates and scales that offset.
fn placed(
    recipe: &FragmentRecipe,
    snapshot: &MeshSample,
    draws: &[FragmentDraw],
) -> Result<Arc<[MeshSample]>> {
    let mut samples = Vec::with_capacity(draws.len());
    for (age, FragmentDraw { pose, .. }) in draws.iter().enumerate() {
        let transform = &snapshot.transform;
        let translation = transform.rotation * (transform.scale * pose.translation);
        ensure!(
            translation.is_finite()
                && pose.rotation.is_finite()
                && pose.scale.is_finite()
                && pose.texture_offset.is_finite(),
            "fragment path pose is non-finite"
        );
        ensure!(
            (0.0..=1.0).contains(&pose.darkness),
            "fragment path darkness is invalid"
        );
        let (opacity, black) = fade(recipe, u16::try_from(age).unwrap_or(u16::MAX));
        // The path darkening and the release fade both mix toward black.
        let black = 1.0 - (1.0 - black) * (1.0 - pose.darkness);
        samples.push(MeshSample {
            transform: Transform {
                translation,
                rotation: transform.rotation * pose.rotation,
                scale: transform.scale * pose.scale,
            },
            opacity: opacity * snapshot.opacity,
            display_mix: mix(snapshot, black),
            texture_offset: snapshot.texture_offset + pose.texture_offset,
            ..MeshSample::IDENTITY
        });
    }
    Ok(samples.into())
}
