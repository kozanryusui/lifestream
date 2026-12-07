//! Flies the Satan Slam projectiles: `SATAN_2` heads that pursue their destinations and trail smoke.
//!
//! The emitter starts at receiver phase 3 age 6 and launches the compiled
//! definitions on its ages 0, 1, 5, 7 and 9, one projectile each. Positions,
//! destinations and directions turn by the receiver's facing about native Y
//! and move to the target-mask center.
//!
//! Each update of a projectile, from its birth update on:
//!
//! 1. It turns its Q12 direction toward the destination by the angle between
//!    them, limited to its turn limit, and moves `speed` along it.
//! 2. It appends its position to an eight-slot history that keeps the
//!    newest seven points.
//! 3. The first time it is within 1200 native units of the destination, the
//!    destination becomes the point 1200 units from the projectile toward
//!    the definition's secondary point in X/Z, at the projectile's height,
//!    and the secondary turn limit applies. Afterward the destination rises
//!    by 5 native units per update.
//! 4. It draws `SATAN_2` at scale `0x1b85` with native `-Z` along its
//!    direction and local X horizontal, and a `SMOKE_X` sprite at each
//!    retained point from the oldest, group `2 * index`, scale 8000 and 500
//!    native units toward the camera.
//!
//! It draws ages 0..=55. From age 43 the mesh mixes toward black by
//! `(age - 43) * 0x155` and the smoke's raw gray falls from 64 by 5 per age.

use super::super::along;
use crate::enemy::frames::{continued, SpriteDraw, WORLD};
use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
    SpriteAssetId,
};

use bevy::{math::DQuat, prelude::*};
use std::sync::Arc;

/// Defines the distance at which a projectile takes its secondary destination, in native units.
const THRESHOLD: i32 = 1200;

/// Defines the projectiles' Q12 mesh scale.
const MESH_SCALE: i32 = 0x1b85;

/// Defines the smoke sprites' Q12 scale.
const SMOKE_SCALE: i32 = 8000;

/// Defines the age of a projectile's last draw.
const LAST_AGE: i32 = 55;

/// Defines the age from which a projectile fades.
const FADE_AGE: i32 = 43;

/// Describes a compiled projectile definition in receiver-local native units.
struct Definition {
    /// Emitter age that launches the projectile.
    launch: i32,
    /// Start position.
    start: [i32; 3],
    /// First destination.
    destination: [i32; 3],
    /// Point that the secondary destination heads toward.
    secondary: [i32; 3],
    /// Unnormalized Q12 start direction.
    direction: [i32; 3],
    /// Turn limit per update in `0x1000` per turn.
    turn: i32,
    /// Movement per update.
    speed: i32,
    /// Turn limit after the secondary destination.
    secondary_turn: i32,
}

/// Lists the five definitions that launch; the other three compiled slots never launch.
const DEFINITIONS: [Definition; 5] = [
    Definition {
        launch: 0,
        start: [0, -200, -2200],
        destination: [-400, -2000, 1800],
        secondary: [100, 0, 1100],
        direction: [-800, -200, -2300],
        turn: 174,
        speed: 500,
        secondary_turn: 98,
    },
    Definition {
        launch: 1,
        start: [400, -220, -2200],
        destination: [1000, -2300, 2400],
        secondary: [-120, 0, 1400],
        direction: [800, -220, -2400],
        turn: 184,
        speed: 520,
        secondary_turn: 104,
    },
    Definition {
        launch: 5,
        start: [-300, -210, -2400],
        destination: [-600, -1100, 3500],
        secondary: [-300, 0, 1700],
        direction: [-1200, -180, -2600],
        turn: 160,
        speed: 540,
        secondary_turn: 92,
    },
    Definition {
        launch: 7,
        start: [100, -230, -2260],
        destination: [-1600, -2610, 2420],
        secondary: [1800, 0, -3000],
        direction: [860, -350, -3200],
        turn: 228,
        speed: 595,
        secondary_turn: 138,
    },
    Definition {
        launch: 9,
        start: [0, -234, -2400],
        destination: [2000, -1750, 2100],
        secondary: [800, 0, 1300],
        direction: [1500, -340, -4300],
        turn: 204,
        speed: 550,
        secondary_turn: 114,
    },
];

/// Holds a flying projectile.
#[derive(Clone)]
pub(super) struct Projectile {
    /// Native world position.
    position: IVec3,
    /// Native world destination.
    destination: IVec3,
    /// Native world secondary point.
    secondary: IVec3,
    /// Q12 direction.
    direction: IVec3,
    /// Current turn limit.
    turn: i32,
    /// Turn limit after the secondary destination.
    secondary_turn: i32,
    /// Movement per update.
    speed: i32,
    /// Flight leg; the switch to [`Leg::Secondary`] is final.
    leg: Leg,
    /// Retained points, oldest first.
    history: Vec<IVec3>,
    /// Age of the next update.
    age: i32,
    /// First of the eight continuity keys of the head mesh and the smoke history.
    key: u16,
}

/// Lists the flight legs of a projectile.
#[derive(Clone, Copy)]
enum Leg {
    /// Flies toward the first destination.
    Primary,
    /// Flies toward the point that the switch derives from the secondary
    /// point; the destination sinks by 5 native units on each update.
    Secondary,
}

/// Turns a receiver-local native point into world axes about the center.
///
/// The receiver faces native `-Z`, or `+Z` when `facing` is set.
pub(super) fn place(center: IVec3, facing: bool, local: [i32; 3]) -> IVec3 {
    let local = IVec3::from_array(local);
    let turned = if facing {
        IVec3::new(-local.x, local.y, -local.z)
    } else {
        local
    };
    center + turned
}

/// Normalizes a native vector to Q12 and returns its squared length.
fn normalize(vector: IVec3) -> (IVec3, i64) {
    (
        normalize_exact(vector).0,
        vector.as_i64vec3().length_squared(),
    )
}

/// Returns the projectiles that the emitter launches on its age `age`.
///
/// `center` is the native target-mask center at native Y 0.
pub(super) fn launch(age: i32, center: IVec3, facing: bool) -> Vec<Projectile> {
    DEFINITIONS
        .iter()
        .enumerate()
        .filter(|(_, definition)| definition.launch == age)
        .map(|(index, definition)| {
            let position = place(center, facing, definition.start);
            let (direction, _) = normalize(place(IVec3::ZERO, facing, definition.direction));
            Projectile {
                position,
                destination: place(center, facing, definition.destination),
                secondary: place(center, facing, definition.secondary),
                direction,
                turn: definition.turn,
                secondary_turn: definition.secondary_turn,
                speed: definition.speed,
                leg: Leg::Primary,
                // The emitter seeds the history with the start position.
                history: vec![position],
                age: 0,
                // Each definition launches once, so its index keys the projectile's draws.
                key: 8 * index as u16,
            }
        })
        .collect()
}

impl Projectile {
    /// Reports whether the projectile drew its last age.
    pub(super) fn done(&self) -> bool {
        self.age > LAST_AGE
    }

    /// Moves the projectile by one update and returns its draws.
    pub(super) fn update(
        &mut self,
        mesh: MeshAssetId,
        smoke: SpriteAssetId,
    ) -> Vec<EffectOperation> {
        let inside = self.pursue();
        self.history.push(self.position);
        if self.history.len() > 7 {
            self.history.remove(0);
        }
        match self.leg {
            Leg::Primary if inside => {
                let (heading, _) = normalize(IVec3::new(
                    self.secondary.x - self.position.x,
                    0,
                    self.secondary.z - self.position.z,
                ));
                self.destination = IVec3::new(
                    self.position.x + Q12(heading.x).mul(THRESHOLD),
                    self.position.y,
                    self.position.z + Q12(heading.z).mul(THRESHOLD),
                );
                self.turn = self.secondary_turn;
                self.leg = Leg::Secondary;
            }
            Leg::Primary => {}
            Leg::Secondary => self.destination.y -= 5,
        }
        let fade = (self.age - FADE_AGE).max(0);
        let mut operations = vec![continued(
            EffectOperation::Mesh(MeshRecipe {
                mesh,
                anchor: EffectAnchor::frame(WORLD, world(self.position)).unshifted(),
                animation: MeshAnimation::Samples(Arc::new([MeshSample {
                    transform: Transform {
                        rotation: along(self.direction),
                        scale: Vec3::splat(Q12(MESH_SCALE).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade * 0x155).to_f32()),
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }),
            self.key,
        )];
        let gray = color::modulation(64 - fade * 5);
        for (index, point) in self.history.iter().enumerate() {
            operations.push(continued(
                SpriteDraw::facing(smoke, 0, index * 2, *point, Q12(SMOKE_SCALE).to_f32(), gray)
                    .operation_toward(-(SMOKE_SCALE >> 4)),
                self.key + 1 + index as u16,
            ));
        }
        self.age += 1;
        operations
    }

    /// Turns the direction toward the destination and moves along it.
    ///
    /// Returns whether the projectile was within the threshold of the
    /// destination before the move.
    fn pursue(&mut self) -> bool {
        let (toward, squared) = normalize(self.destination - self.position);
        let distance = (squared as f64).sqrt() as i64;
        let inside = distance <= i64::from(THRESHOLD);
        let from = self.direction.as_dvec3() / 4096.0;
        let to = toward.as_dvec3() / 4096.0;
        let cosine =
            (from.dot(to) / (from.length() * to.length()).max(f64::EPSILON)).clamp(-1.0, 1.0);
        let angle = ((cosine.acos() / Angle::RADIANS_PER_UNIT_F64) as i32).min(self.turn);
        if let Some(axis) = from.cross(to).try_normalize() {
            let rotation =
                DQuat::from_axis_angle(axis, f64::from(angle) * Angle::RADIANS_PER_UNIT_F64);
            self.direction = (rotation * self.direction.as_dvec3()).as_ivec3();
        }
        let step = Q12Vec3(self.direction).scale(self.speed);
        self.position += step;
        inside
    }
}
