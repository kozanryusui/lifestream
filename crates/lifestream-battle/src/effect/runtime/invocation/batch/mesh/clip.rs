//! Binds mesh clips and samples their birth transforms and motion.
//!
//! Preparation resolves images, placement and recipient sizing before submission.
//! Captured visual paths stay with the invocation; presentation interpolates clip samples.

use super::super::{
    anchors::{AnchorSampler, CapturedAnchors},
    BatchInputs, PreparedOperation,
};
use super::{ballistic, bind, scatter};
use crate::catalog::BATTLE_RATE;
use crate::effect::{
    mesh::{
        point::MeshPoint,
        span::{MeshCamera, MeshSpan},
        MeshAlternateBinding, MeshPart, MeshPlacement, ScreenCenter, ViewCover,
    },
    motion,
    position::PositionBinding,
    recipe::{
        MeshBackdrop, MeshMotion, MeshRecipe, MeshSizing, PointTracking, ScreenOrigin, SpanRecipe,
        SpanRoll,
    },
    runtime::invocation::anchors::{self, ContinuityPose, ContinuityRecord, VisualAnchor},
};

use lifestream_render::model::ModelDepth;

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Binds mesh clips and samples their birth transforms and motion.
pub(in crate::effect::runtime::invocation::batch) fn prepare(
    recipe: &MeshRecipe,
    sampler: &AnchorSampler,
    saved: &mut CapturedAnchors,
    random: &mut SmallRng,
    birth_index: u16,
    inputs: &BatchInputs,
) -> Result<PreparedOperation> {
    let (bindings, capture_inputs, owner, meshes) = (
        inputs.bindings,
        inputs.capture_inputs,
        inputs.owner,
        inputs.meshes,
    );
    let (actors, results) = (sampler.actors, sampler.results);
    let recipe = recipe.clone();
    let mut parts = bind(
        &recipe.mesh,
        &recipe.texture,
        sampler.recipient,
        owner,
        bindings,
        capture_inputs,
    )?;
    if recipe.overlay_order != 0 {
        parts = parts
            .iter()
            .map(|part| {
                let mut material = part.material.clone();
                if material.depth == ModelDepth::Overlay {
                    material.depth_bias = f32::from(recipe.overlay_order);
                }
                MeshPart {
                    mesh: part.mesh.clone(),
                    material,
                    shape: part.shape.clone(),
                }
            })
            .collect();
    }
    let mut samples = recipe.animation.sample();
    let mut mesh_placement = None;
    let mut anchor = if let Some(MeshMotion::Screen(origin)) = &recipe.motion {
        let origin = match origin {
            ScreenOrigin::Fixed(origin) => ScreenCenter::Fixed(*origin),
            ScreenOrigin::Cover => ScreenCenter::Fixed(Vec2::new(160.0, 120.0)),
            ScreenOrigin::Capture(slot) => ScreenCenter::Fixed(
                capture_inputs
                    .resolve(owner, sampler.recipient, slot)?
                    .center
                    .context("screen receiver capture has no viewport center")?,
            ),
            ScreenOrigin::Projected { point, follow } => ScreenCenter::Projected {
                position: sampler.sample(&point.anchor, saved, random)?.0.anchor,
                bounds: point.bounds,
                follow: *follow,
            },
        };
        mesh_placement = Some(MeshPlacement::Screen(origin, None));
        Vec3::ZERO
    } else if let Some((span_recipe, aim)) = match &recipe.motion {
        Some(MeshMotion::Span(span)) => Some((span.clone(), None)),
        // An aimed clip is a span that keeps its scale and moves by its offset.
        Some(MeshMotion::Aim(aim)) => Some((
            SpanRecipe {
                target: aim.target.clone(),
                axis: aim.axis,
                length: 1.0,
                offset: Vec3::ZERO,
                roll: SpanRoll::Fixed,
            },
            Some(aim.offset),
        )),
        _ => None,
    } {
        let ticks = samples.len() as u16;
        let (source, first) = sampler.bind_position(&recipe.anchor, saved, random, ticks)?;
        let (target, second) = sampler.bind_position(&span_recipe.target, saved, random, ticks)?;
        let initial = [first, second];
        mesh_placement = Some(MeshPlacement::Span(MeshSpan {
            source,
            target,
            recipe: span_recipe,
            aim,
            previous: initial,
            current: initial,
        }));
        first
    } else if let Some(
        MeshMotion::Camera
        | MeshMotion::Eye
        | MeshMotion::EyeLeft
        | MeshMotion::EyeFrame
        | MeshMotion::Ray
        | MeshMotion::Backdrop(_)
        | MeshMotion::ViewDepth(_),
    ) = &recipe.motion
    {
        let (source, first) =
            sampler.bind_position(&recipe.anchor, saved, random, samples.len() as u16)?;
        mesh_placement = Some(MeshPlacement::Camera(MeshCamera {
            source,
            previous: first,
            current: first,
            depth: match &recipe.motion {
                Some(MeshMotion::ViewDepth(depth)) => Some(*depth),
                _ => None,
            },
            eye: matches!(
                recipe.motion,
                Some(
                    MeshMotion::Eye
                        | MeshMotion::EyeLeft
                        | MeshMotion::EyeFrame
                        | MeshMotion::Backdrop(_)
                )
            ),
            left: matches!(recipe.motion, Some(MeshMotion::EyeLeft)),
            ray: matches!(recipe.motion, Some(MeshMotion::Ray)),
            backdrop: match &recipe.motion {
                Some(MeshMotion::Backdrop(backdrop)) => Some(*backdrop),
                _ => None,
            },
            axes: match &recipe.motion {
                Some(MeshMotion::EyeFrame) => Some(anchors::orientation(
                    &recipe.anchor,
                    saved,
                    sampler.recipient,
                )?),
                _ => None,
            },
        }));
        first
    } else if let Some(MeshMotion::Point(tracking)) = &recipe.motion {
        let (source, _) =
            sampler.bind_position(&recipe.anchor, saved, random, samples.len() as u16)?;
        let PositionBinding::Actor {
            entity,
            point,
            local,
            ..
        } = &source
        else {
            bail!("effect point mesh requires a model point anchor");
        };
        let (points, _, _, _) = actors
            .get(*entity)
            .context("effect point mesh actor is absent")?;
        let pose = points
            .fixed_pose(point)
            .context("effect point mesh point is absent")?;
        let (scale, rotation, _) = pose.to_scale_rotation_translation();
        let frame = Transform {
            translation: pose.transform_point(*local),
            rotation,
            scale,
        };
        ensure!(
            frame.translation.is_finite() && frame.rotation.is_finite() && frame.scale.is_finite(),
            "effect point mesh frame is non-finite"
        );
        mesh_placement = Some(MeshPlacement::Point(MeshPoint {
            source: matches!(tracking, PointTracking::Live).then_some(source),
            previous: frame,
            current: frame,
        }));
        Vec3::ZERO
    } else {
        sampler.sample(&recipe.anchor, saved, random)?.0.anchor
    };
    if recipe.spin != Vec3::ZERO {
        for (age, sample) in Arc::make_mut(&mut samples).iter_mut().enumerate() {
            // Convert 15 Hz display age to seconds before local-axis rotation.
            let radians = recipe.spin * (age as f32 / BATTLE_RATE);
            let angle = radians.length();
            ensure!(
                radians.is_finite() && angle.is_finite(),
                "effect mesh spin angle is non-finite"
            );
            if let Some(axis) = radians.try_normalize() {
                sample.transform.rotation *= Quat::from_axis_angle(axis, angle);
            }
        }
    }
    if let Some(MeshMotion::Rotation(path)) = &recipe.motion {
        motion::rotation::apply(
            path,
            Arc::make_mut(&mut samples)
                .iter_mut()
                .map(|sample| &mut sample.transform),
        )?;
    }
    let frame = if matches!(recipe.motion, Some(MeshMotion::Screen(_))) {
        Quat::IDENTITY
    } else {
        anchors::orientation(&recipe.anchor, saved, sampler.recipient)?
    };
    let mut birth = 0.0;
    if let Some(distribution) = &recipe.scatter {
        let scattered = frame
            * scatter(
                distribution,
                Arc::make_mut(&mut samples),
                birth_index,
                bindings,
                meshes,
                random,
            )?;
        anchor += scattered;
        birth = scattered.y;
    }
    if let Some(motion) = &recipe.motion {
        ballistic(
            motion,
            Arc::make_mut(&mut samples),
            birth,
            birth_index,
            random,
        )?;
    }
    if frame != Quat::IDENTITY
        && !matches!(
            &recipe.motion,
            Some(
                MeshMotion::Camera
                    | MeshMotion::Eye
                    | MeshMotion::EyeLeft
                    | MeshMotion::EyeFrame
                    | MeshMotion::Ray
                    | MeshMotion::Backdrop(_)
                    | MeshMotion::ViewDepth(_)
                    | MeshMotion::Point(_)
            )
        )
    {
        for sample in Arc::make_mut(&mut samples).iter_mut() {
            sample.transform.translation = frame * sample.transform.translation;
            sample.transform.rotation = frame * sample.transform.rotation;
        }
    }
    if let Some(MeshMotion::Travel(path)) = &recipe.motion {
        let (target, _) = sampler.sample(&path.target, saved, random)?;
        motion::apply(
            path,
            anchor,
            target.anchor,
            Arc::make_mut(&mut samples)
                .iter_mut()
                .map(|sample| &mut sample.transform),
        )?;
    }
    if let MeshSizing::ActorExtent { limit } = recipe.sizing {
        let entity = *results
            .context("effect mesh recipient bindings are absent")?
            .bindings
            .recipients
            .get(
                sampler
                    .recipient
                    .context("effect mesh sizing requires a recipient branch")?,
            )
            .context("effect mesh recipient is absent")?;
        let (points, extent, _, _) = actors.get(entity).context("effect mesh actor is absent")?;
        let extent = extent.context("effect mesh actor extent is absent")?;
        let factor = extent.world_distance(points)?;
        ensure!(factor >= 0.0, "effect mesh actor size is invalid");
        for sample in Arc::make_mut(&mut samples) {
            sample.transform.scale = (sample.transform.scale * factor).min(Vec3::splat(limit));
        }
    }
    ensure!(
        anchor.is_finite()
            && samples
                .iter()
                .all(|sample| (anchor + sample.transform.translation).is_finite()),
        "effect mesh position is non-finite"
    );
    if let Some(slot) = recipe.visual {
        saved.visuals.insert(
            (sampler.recipient, slot),
            VisualAnchor {
                birth: saved.age,
                origin: anchor,
                samples: samples.clone(),
            },
        );
    }
    // A keyed clip starts from its predecessor's last pose and records its own
    // last pose for the next draw of the same object.
    let mut lead = None;
    if let Some(key) = &recipe.continuity {
        let last = samples.last().context("effect mesh clip is empty")?.clone();
        let shown = u32::try_from(samples.len() - 1)
            .ok()
            .and_then(|ticks| saved.age.checked_add(ticks))
            .context("effect mesh clip end overflows")?;
        let pose = match &mut mesh_placement {
            None => {
                if let Some(ContinuityPose::Mesh(pose)) = saved.continued(sampler.recipient, key) {
                    let mut pose = pose.clone();
                    pose.transform.translation -= anchor;
                    lead = Some(pose);
                }
                let mut pose = last;
                pose.transform.translation += anchor;
                Some(ContinuityPose::Mesh(pose))
            }
            Some(MeshPlacement::Camera(camera)) => {
                if let Some(ContinuityPose::Camera { sample, source }) =
                    saved.continued(sampler.recipient, key)
                {
                    lead = Some(sample.clone());
                    camera.previous = *source;
                }
                Some(ContinuityPose::Camera {
                    sample: last,
                    source: camera.current,
                })
            }
            Some(_) => None,
        };
        let pose =
            pose.context("continued effect meshes require anchor-axis or camera placement")?;
        saved
            .continuity
            .insert((sampler.recipient, *key), ContinuityRecord { shown, pose });
    }
    let alternate = match &recipe.alternate {
        Some(alternate) => Some(MeshAlternateBinding {
            image: bindings
                .textures
                .get(&alternate.texture)
                .context("effect mesh alternate image binding is absent")?
                .image
                .clone(),
            ages: usize::from(alternate.ages.start)..usize::from(alternate.ages.end),
        }),
        None => None,
    };
    Ok(PreparedOperation::Mesh {
        samples,
        parts,
        anchor,
        placement: mesh_placement,
        alternate,
        lead,
        cover: match (&recipe.sizing, &recipe.motion) {
            (MeshSizing::Widen, _) => Some(ViewCover::Widen),
            (MeshSizing::Cover, _)
            | (_, Some(MeshMotion::Screen(ScreenOrigin::Cover)))
            | (_, Some(MeshMotion::Backdrop(MeshBackdrop { cover: true, .. }))) => {
                Some(ViewCover::Zoom)
            }
            _ => None,
        },
    })
}
