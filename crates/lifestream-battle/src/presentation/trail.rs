//! Starts actor-selected color trails behind a model point.
//!
//! Actor execution creates a scope-owned request. The next fixed pass samples
//! the actor's model point and starts an effect trail beneath the action scope.
//! The trail follows the live point while its sections fade on its own clock,
//! so the scope stays alive until the tail drains.
//!
//! # Geometry and color
//!
//! - Each section pairs the model point with a point `projection` native units
//!   along the point's local -Z axis. Selector `0xff` selects point zero, the root.
//! - The stream packs its three color bytes as `(a << 10) | (b << 5) | c` and
//!   uses the result as a 24-bit RGB word with red in the low byte. Flash's
//!   bytes `(254, 254, 0)` therefore give packed value `0x3ffc0`, RGB `(0xc0, 0xff, 0x03)`.
//! - Sections fade linearly to black over `decay` updates under additive blending.
//!   The game subtracts a packed per-lane decrement whose borrows can leave
//!   residual color; Lifestream fades every lane to zero.
//! - The game moves the first endpoint 1/8 toward the second on each update.
//!   Lifestream narrows each section about its midpoint by the same factor.
//! - The game projects sections to the screen when they are emitted. Lifestream
//!   keeps them in world space, so a moving camera shifts the trail with the scene.
//!   Sections draw as an overlay without depth testing, like the screen-space quads.

use crate::{
    actor::{
        program::{ActorProgram, ProgramId},
        ModelPoints, PointPose,
    },
    catalog::BATTLE_SCALE,
    effect::{
        position::PositionBinding,
        recipe::{EffectAnchor, TrailProfile, TrailRecipe, TrailSource},
        trail::{self, TrailInput},
    },
    presentation::action::ActionPlayback,
};
use lifestream_render::model::{ModelDepth, ModelMaterial};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use log::error;

/// Retains an actor-selected trail until the next fixed pass can bind its model point.
#[derive(Component)]
pub(crate) struct TrailRequest {
    /// Actor-owned invocation whose model point the trail follows.
    pub owner: ProgramId,
    /// Model point index, including the motion root at zero.
    pub point: usize,
    /// Point-local offset of the second edge, in Bevy units that scale with the point.
    pub local: Vec3,
    /// Emission count, section lifetime and colors derived from the stream operands.
    pub recipe: TrailRecipe,
}

/// Schedules [`ActorPresentation::ColorTrail`] under the executing action scope.
///
/// Other presentation operations return false for their own scheduling adapter.
/// A zero or oversized decay, or fewer than two points, fails the invocation.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
) -> Result<bool> {
    let ActorPresentation::ColorTrail {
        attachment,
        projection,
        red,
        green,
        blue,
        decay,
        points,
    } = operation
    else {
        return Ok(false);
    };
    ensure!(
        (1..64).contains(decay) && *points >= 2,
        "actor color trail decay or point count is invalid"
    );
    let packed = (u32::from(*red) << 10) | (u32::from(*green) << 5) | u32::from(*blue);
    let lane = |shift: u32| ((packed >> shift) & 0xff) as f32 / 255.0;
    let mut recipe = TrailRecipe::new(
        u16::from(*points),
        // Each section lasts its decay updates plus the terminal black update.
        u16::from(*decay) + 1,
        TrailSource::Edges {
            left: EffectAnchor::INVOCATION,
            right: EffectAnchor::INVOCATION,
        },
    );
    recipe.profile = TrailProfile {
        width: Vec2::new(0.875_f32.powi(i32::from(*decay)), 1.0),
        tail: Vec4::ZERO,
        head: Vec4::new(lane(0), lane(8), lane(16), 1.0),
    };
    recipe.depth = ModelDepth::Overlay;
    commands.spawn((
        TrailRequest {
            owner: *owner,
            point: attachment.map_or(0, usize::from),
            // Joint frames use Bevy-converted axes, so the native local Z word becomes a Bevy -Z offset.
            local: Vec3::new(0.0, 0.0, -f32::from(*projection as i16) * BATTLE_SCALE),
            recipe,
        },
        ChildOf(scope),
    ));
    Ok(true)
}

/// Starts requested trails in [`FixedUpdate`] after actor point publication.
///
/// Requests whose scope or invocation ended are discarded. A missing model point
/// logs and discards the request so the action can complete without its trail.
pub(crate) fn start(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    actors: Query<(&ActorProgram, &ModelPoints)>,
    requests: Query<(Entity, &TrailRequest, &ChildOf)>,
) {
    for (entity, request, parent) in &requests {
        commands.entity(entity).despawn();
        let scope = parent.parent();
        let Ok(root) = scopes.get(scope) else {
            continue;
        };
        let Ok((program, points)) = actors.get(request.owner.actor) else {
            continue;
        };
        if program.id != request.owner {
            continue;
        }
        let point = request.point;
        let prepared = (|| -> Result<_> {
            let pose = points
                .fixed
                .as_ref()
                .and_then(|points| points.get(point))
                .context("trail model point is absent")?;
            let initial = [pose.translation(), pose.transform_point(request.local)];
            ensure!(
                initial.iter().all(|edge| edge.is_finite()),
                "trail model point is non-finite"
            );
            Ok(initial)
        })();
        let initial = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                error!("Battle actor trail skipped: {error:#}");
                continue;
            }
        };
        let binding = |local: Vec3| PositionBinding::Actor {
            entity: request.owner.actor,
            point: PointPose::Joint(point),
            local,
            ground: false,
        };
        trail::spawn(
            &mut commands,
            &mut meshes,
            &mut materials,
            root.parent(),
            scope,
            request.recipe.clone(),
            TrailInput::Edges {
                left: binding(Vec3::ZERO),
                right: binding(request.local),
            },
            initial,
        );
    }
}
