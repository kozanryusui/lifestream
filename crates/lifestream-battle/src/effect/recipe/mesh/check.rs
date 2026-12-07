//! Checks mesh recipes before fixed samples or scene bindings are created.
//!
//! Operation start validates numeric inputs and motion durations here.
//! Scene-dependent assets and actor sizes remain invocation inputs.

use super::{
    MeshAnimation, MeshBirthPosition, MeshMotion, MeshRecipe, MeshSample, MeshSizing, ScreenOrigin,
};
use crate::effect::recipe::ParticleResponse;

use anyhow::{ensure, Context, Result};
use bevy::prelude::Vec4;

impl MeshRecipe {
    /// Checks finite poses, animation bounds and compatible placement controls.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        ensure!(self.spin.is_finite(), "effect mesh spin is non-finite");
        self.anchor
            .check()
            .context("effect mesh anchor is invalid")?;
        match &self.animation {
            MeshAnimation::Keyframes { ticks, frames } => {
                ensure!(
                    (2..=4096).contains(ticks) && (2..=4096).contains(&frames.len()),
                    "effect mesh curve bounds are invalid"
                );
                ensure!(
                    frames.first().is_some_and(|frame| frame.tick == 0)
                        && frames.last().is_some_and(|frame| frame.tick == ticks - 1)
                        && frames
                            .iter()
                            .zip(frames.iter().skip(1))
                            .all(|(from, to)| from.tick < to.tick),
                    "effect mesh curve ages must increase from zero through its last tick"
                );
                // Interpolation between checked samples stays finite and within the
                // checked ranges, so the expanded clip needs no second check.
                for frame in frames.iter() {
                    check_mesh_sample(&frame.sample)?;
                }
            }
            MeshAnimation::Samples(samples) => {
                ensure!(
                    !samples.is_empty() && samples.len() <= 4096,
                    "effect mesh requires 1..=4096 samples"
                );
                for sample in samples.iter() {
                    check_mesh_sample(sample)?;
                }
            }
            MeshAnimation::Tween {
                ticks,
                color_delay,
                from,
                to,
            } => {
                ensure!(
                    (2..=4096).contains(ticks) && *color_delay < ticks - 1,
                    "effect mesh tween duration is invalid"
                );
                // Rotation interpolation requires unit quaternions before it samples either endpoint.
                check_mesh_sample(from)?;
                check_mesh_sample(to)?;
            }
        }
        if let Some(alternate) = &self.alternate {
            ensure!(
                !alternate.ages.is_empty()
                    && usize::from(alternate.ages.end) <= self.animation.len(),
                "effect mesh alternate ages are empty or exceed the clip"
            );
        }
        if let MeshSizing::ActorExtent { limit } = &self.sizing {
            ensure!(
                limit.is_finite() && *limit > 0.0,
                "effect mesh size limit is invalid"
            );
        }
        if let Some(scatter) = &self.scatter {
            scatter.check()?;
            ensure!(
                !matches!(self.motion, Some(MeshMotion::Span(_) | MeshMotion::Aim(_)))
                    && !(matches!(
                        self.motion,
                        Some(
                            MeshMotion::Camera
                                | MeshMotion::Ray
                                | MeshMotion::Eye
                                | MeshMotion::EyeLeft
                                | MeshMotion::EyeFrame
                                | MeshMotion::Backdrop(_)
                                | MeshMotion::ViewDepth(_)
                                | MeshMotion::Screen(_)
                                | MeshMotion::Point(_)
                        )
                    ) && matches!(scatter.position, MeshBirthPosition::Vertices { .. })),
                "effect mesh scatter requires anchor-axis placement"
            );
        }
        if let Some(motion) = &self.motion {
            match motion {
                MeshMotion::Ballistic {
                    velocity,
                    acceleration,
                    response,
                    ..
                } => {
                    velocity.check()?;
                    ensure!(
                        acceleration.is_finite(),
                        "effect mesh ballistic acceleration is non-finite"
                    );
                    if let ParticleResponse::Plane {
                        height,
                        restitution,
                    } = response
                    {
                        ensure!(
                            height.is_finite()
                                && restitution.is_finite()
                                && (0.0..=1.0).contains(restitution),
                            "effect mesh contact plane is invalid"
                        );
                    }
                    ensure!(
                        !matches!(response, ParticleResponse::Retire { .. }),
                        "effect mesh ballistic motion cannot retire below a plane"
                    );
                    Ok(())
                }
                MeshMotion::Rotation(path) => {
                    ensure!(
                        path.check()? == self.animation.len(),
                        "effect rotation duration differs from its mesh clip"
                    );
                    Ok(())
                }
                MeshMotion::Travel(path) => {
                    ensure!(
                        path.check()? == self.animation.len(),
                        "effect motion duration differs from its mesh clip"
                    );
                    Ok(())
                }
                MeshMotion::Backdrop(backdrop) => {
                    ensure!(
                        self.visual.is_none(),
                        "effect camera mesh cannot publish a precomputed visual path"
                    );
                    ensure!(
                        backdrop.depth.is_finite() && (0.0..1.0).contains(&backdrop.depth),
                        "effect backdrop mesh depth is invalid"
                    );
                    ensure!(
                        backdrop.projection.as_ref().is_none_or(|projection| {
                            projection.center.is_finite()
                                && projection.focal.is_finite()
                                && projection.focal > 0.0
                        }),
                        "effect backdrop mesh projection is invalid"
                    );
                    Ok(())
                }
                MeshMotion::Point(_) => {
                    ensure!(
                        self.visual.is_none(),
                        "effect point mesh cannot publish a precomputed visual path"
                    );
                    Ok(())
                }
                MeshMotion::Camera
                | MeshMotion::Eye
                | MeshMotion::EyeLeft
                | MeshMotion::EyeFrame
                | MeshMotion::Ray => {
                    ensure!(
                        self.visual.is_none(),
                        "effect camera mesh cannot publish a precomputed visual path"
                    );
                    Ok(())
                }
                MeshMotion::ViewDepth(depth) => {
                    ensure!(
                        depth.is_finite() && *depth > 0.0,
                        "effect view-depth mesh depth is invalid"
                    );
                    ensure!(
                        self.visual.is_none(),
                        "effect camera mesh cannot publish a precomputed visual path"
                    );
                    Ok(())
                }
                MeshMotion::Screen(origin) => {
                    match origin {
                        ScreenOrigin::Fixed(origin) => {
                            ensure!(origin.is_finite(), "effect screen origin is non-finite")
                        }
                        ScreenOrigin::Capture(_) | ScreenOrigin::Cover => {}
                        ScreenOrigin::Projected { point, follow } => {
                            point.check()?;
                            ensure!(
                                follow.is_finite(),
                                "effect screen origin follow is non-finite"
                            );
                        }
                    }
                    ensure!(
                        self.visual.is_none(),
                        "effect screen mesh cannot publish a world visual path"
                    );
                    Ok(())
                }
                MeshMotion::Span(span) => {
                    ensure!(
                        self.visual.is_none(),
                        "effect span cannot publish a precomputed visual path"
                    );
                    span.check()
                }
                MeshMotion::Aim(aim) => {
                    ensure!(
                        self.visual.is_none(),
                        "effect aimed mesh cannot publish a precomputed visual path"
                    );
                    aim.check()
                }
            }
            .context("effect mesh motion is invalid")?;
        }
        Ok(())
    }
}

/// Checks mesh pose, UV, color and shape inputs before interpolation or publication.
fn check_mesh_sample(sample: &MeshSample) -> Result<()> {
    let transform = &sample.transform;
    ensure!(
        transform.translation.is_finite()
            && transform.scale.is_finite()
            && transform.rotation.is_finite()
            && (transform.rotation.length_squared() - 1.0).abs() <= 0.0001
            && sample.texture_offset.is_finite()
            && sample.radial.is_finite()
            && sample.shape.is_finite()
            && sample.phase.is_finite()
            && sample.opacity.is_finite()
            && sample.linear.is_finite()
            && (0.0..=1.0).contains(&sample.opacity)
            && sample.display_mix.is_finite()
            && sample.display_mix.cmpge(Vec4::ZERO).all()
            && sample.display_mix.cmple(Vec4::ONE).all(),
        "effect mesh sample is invalid"
    );
    Ok(())
}
