//! Simulates Super Nova's falling points on main counters 1648..=1717.
//!
//! Main counter 1647 clears the 256-record pool and counter 1648 starts the
//! point worker for 70 callback ages. Each callback first draws every live
//! record, then births eight records and advances every record:
//!
//! - A birth sets age 0 and camera-local native `(random % 3000 - 1500,
//!   random % 3000 - 1500, 12000)`.
//! - An advance subtracts 600 from native Z and increments the age; a record
//!   that reaches age 20 retires.
//!
//! New records therefore first draw on the next callback at age 1 and native
//! Z 11400. The pool holds at most `8 * 20 = 160` records, below its 256
//! records, so a birth always finds a free record.
//!
//! The packet is the untextured opaque dot `0x68` in equal channels of the
//! raw fade of [`closing::fade`]; raw bytes divide by 255.
//!
//! # Coordinate space
//!
//! The worker projects the records under an identity transform without the
//! battle view, so the points are camera-local native `(x, y, z)` (X right,
//! Y down, Z forward). The behavior captures a frame at the camera position
//! that faces along the camera's forward direction. Its local X points to the
//! camera's left, so the point converts to frame-local Bevy
//! `(-x, -y, z) * BATTLE_SCALE`. The word camera holds a fixed view on
//! counters 1648..=1717, so the frame stays aligned with the camera.
//!
//! # Allowed differences
//!
//! - On PC, the dot packet does not use its projected position: the packet
//!   path reads the view-space point that the last earlier vertex transform
//!   left behind, so every accepted dot of a callback draws at the same
//!   screen position. Lifestream draws each record at its own projected
//!   position (PlayStation behavior: the GPU draws the packet's screen
//!   coordinates).
//! - The worker projects with the native projection center `(160, 90)`. The
//!   PC packet path ignores the projected position, so the center's effect
//!   relative to the ordinary battle projection cannot be determined from the
//!   PC code (category b); the points use the camera projection.
//! - A birth consumes an unused random draw and the coordinates come from the
//!   effect's random generator (category a: randomness details).

use super::closing::{self, FIRST_COUNTER};
use crate::random::centered;
use lifestream_battle::authoring::color;

use lifestream_battle::authoring::{
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, PointParticle,
        PointRecipe, PointShape, PolygonBlend,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Defines the frame slot that holds the camera frame of the points.
const CAMERA_FRAME: usize = 1;

/// Defines the worker's callback ages.
const AGES: u32 = 70;

/// Defines the record births per callback.
const BIRTHS: usize = 8;

/// Defines the record age that retires a record.
const RECORD_AGES: i32 = 20;

/// Defines a record's native Z at birth.
const BIRTH_Z: i32 = 12000;

/// Defines a record's native Z step per callback.
const FALL: i32 = 600;

/// Holds a live record of the falling-point pool.
#[derive(Clone, Copy)]
struct Record {
    /// Camera-local native position; Z decreases by [`FALL`] per callback.
    point: IVec3,
    /// Callbacks since birth, below [`RECORD_AGES`].
    age: i32,
}

/// Holds the falling-point pool of an invocation.
#[derive(Clone)]
pub(super) struct FallingPoints {
    /// Live records in birth order.
    records: Vec<Record>,
}

impl FallingPoints {
    /// Supplies an empty pool; main counter 1647 clears the pool before the worker starts.
    pub(super) const EMPTY: Self = Self {
        records: Vec::new(),
    };

    /// Returns the point operations of a main counter and advances the pool.
    pub(super) fn operations(
        &mut self,
        counter: u32,
        random: &mut SmallRng,
    ) -> Vec<EffectOperation> {
        let Some(age) = counter.checked_sub(FIRST_COUNTER).filter(|age| *age < AGES) else {
            return Vec::new();
        };
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CAMERA_FRAME),
                origin: EffectAnchor::eye(Vec3::ZERO),
                axes: Vec3::ONE,
                // Bevy camera-local -Z is forward.
                heading: FrameHeading::Line(EffectAnchor::eye(Vec3::NEG_Z)),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
        }
        if !self.records.is_empty() {
            let gray = color::flat(closing::fade(age as i32));
            let colors: Arc<[Vec3]> = Arc::from([Vec3::splat(gray)]);
            let points: Arc<[PointParticle]> = self
                .records
                .iter()
                .map(|record| PointParticle {
                    // Camera-local native (x, y, z) converts to frame-local Bevy (-x, -y, z).
                    position: Vec3::new(
                        -record.point.x as f32,
                        -record.point.y as f32,
                        record.point.z as f32,
                    ) * BATTLE_SCALE,
                    velocity: Vec3::ZERO,
                    colors: colors.clone(),
                })
                .collect();
            operations.push(EffectOperation::Points(PointRecipe {
                // Packet 0x68 draws a one-window-pixel dot: half a logical pixel.
                shape: PointShape::Corner(0.5),
                blend: PolygonBlend::Opaque,
                ..PointRecipe::new(EffectAnchor::frame(CAMERA_FRAME, Vec3::ZERO), points)
            }));
        }
        for _ in 0..BIRTHS {
            let mut coordinate = || centered(random, 3000);
            let x = coordinate();
            let y = coordinate();
            self.records.push(Record {
                point: IVec3::new(x, y, BIRTH_Z),
                age: 0,
            });
        }
        for record in &mut self.records {
            record.point.z -= FALL;
            record.age += 1;
        }
        self.records.retain(|record| record.age < RECORD_AGES);
        operations
    }
}
