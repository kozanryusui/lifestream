//! Checks particle distributions and finite motion parameters before execution.
//!
//! Operation start rejects invalid ranges before invocation draws random
//! values. Asset availability and actor placement are checked at birth.

use super::{
    super::SpriteOrientation, LineSpeed, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
    ParticleResponse, MAX_BURST_PARTICLES,
};

use anyhow::{ensure, Context, Result};
use bevy::prelude::Vec3;
use std::f32::consts::PI;

impl ParticleRecipe {
    /// Checks birth bounds, sprite inputs and finite motion parameters.
    pub(in crate::effect::recipe) fn check(&self) -> Result<()> {
        if let Some(facing) = &self.facing {
            facing.check()?;
            ensure!(
                matches!(&self.sprite.orientation, SpriteOrientation::Camera),
                "particle facing requires a camera-facing sprite orientation"
            );
        }
        ensure!(
            self.count <= MAX_BURST_PARTICLES,
            "effect burst exceeds {MAX_BURST_PARTICLES} particles"
        );
        self.sprite
            .check()
            .context("effect particle sprite parameters are invalid")?;
        ensure!(
            self.acceleration.is_finite()
                && self.velocity_scale.is_finite()
                && self.velocity_scale.cmpge(Vec3::ZERO).all(),
            "effect particle parameters are non-finite"
        );
        if let ParticleIntegrator::Path(path) | ParticleIntegrator::AnchorPath(path) =
            &self.integrator
        {
            ensure!(
                (1..=4096).contains(&path.len()) && path.iter().all(|point| point.is_finite()),
                "effect particle path is invalid"
            );
        }
        if let ParticleDistribution::Radial(burst) = &self.distribution {
            for interval in [&burst.radius, &burst.height, &burst.speed, &burst.vertical] {
                ensure!(
                    interval.is_finite() && interval.x <= interval.y,
                    "effect radial burst bounds are invalid"
                );
            }
            ensure!(
                burst.radius.x >= 0.0 && burst.extent.is_finite() && burst.extent >= 0.0,
                "effect radial burst geometry is invalid"
            );
        }
        let spreads = match &self.distribution {
            ParticleDistribution::Independent { position, velocity } => {
                vec![("position", position), ("velocity", velocity)]
            }
            ParticleDistribution::MeshVertices {
                offset,
                jitter,
                velocity,
                ..
            } => {
                ensure!(
                    offset.is_finite() && jitter.is_finite() && jitter.cmpge(Vec3::ZERO).all(),
                    "effect mesh vertex distribution is invalid"
                );
                vec![("velocity", velocity)]
            }
            ParticleDistribution::Radial(_) => Vec::new(),
            ParticleDistribution::Line(launch) => {
                launch.from.check()?;
                let speed = match &launch.speed {
                    LineSpeed::Fixed(speed) | LineSpeed::Distance(speed) => speed,
                };
                ensure!(
                    speed.is_finite()
                        && launch.spread.is_finite()
                        && launch.spread.cmpge(Vec3::ZERO).all()
                        && launch.spread.cmple(Vec3::splat(PI)).all(),
                    "effect particle line launch is invalid"
                );
                Vec::new()
            }
        };
        for (name, spread) in spreads {
            spread
                .check()
                .with_context(|| format!("effect particle {name} is invalid"))?;
        }
        ensure!(
            self.apex_fade
                .is_none_or(|ticks| (1..=4096).contains(&ticks)),
            "effect particle apex fade duration is invalid"
        );
        if let ParticleResponse::Plane {
            height,
            restitution,
        } = &self.response
        {
            ensure!(
                height.is_finite() && restitution.is_finite() && (0.0..=1.0).contains(restitution),
                "effect particle contact plane is invalid"
            );
        }
        ensure!(
            self.velocity_step
                .is_none_or(|step| step.is_finite() && step > 0.0),
            "effect particle velocity step is invalid"
        );
        if let ParticleResponse::Retire { height } = &self.response {
            ensure!(
                height.is_finite(),
                "effect particle retirement plane is invalid"
            );
        }
        Ok(())
    }
}
