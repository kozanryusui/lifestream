//! Defines Haste, whose four clocks orbit a center and fly past the camera.
//!
//! [`Haste`] sets up four clocks at phases `0, 0x400, 0x800, 0xc00` around a
//! center. Each clock draws a `HEIST_1` body and a `HARI` hand on every battle
//! frame. The clocks grow and orbit for 20 frames, then wait until their
//! inward orbit direction lies in a sector of the camera's horizontal view
//! direction, and then fly toward a point beside the camera.
//!
//! | Recipients | Center | Radius |
//! | --- | --- | --- |
//! | One | The recipient's first attachment | `min(s + 0xe0, 0x76c)` for native size `s` |
//! | Several | Recipients' center at native height `-0x380` | `0x540` |
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x53` at the recipients; starts the clocks. |
//! | 7 | The bodies take the second shape. |
//! | 13 | The bodies take the third shape. |
//! | 20 | Reveals every result. |
//! | 20.. | Each clock holds its age until it selects a flight, then flies for 21 frames and ends after its age-41 draw. |
//!
//! # Clock pose
//!
//! A clock keeps native angles `pitch`, `spin`, `orbit` and `roll`, all
//! starting at zero, and Q12 scale `0x400`. At clock age `a`:
//!
//! - The body turns by native Euler `(pitch, spin - 0x400 + phase, 0)` and the
//!   hand by `(pitch, spin - 0x400 + phase, roll)`, both with the `Rx * Ry * Rz`
//!   builder, at the uniform Q12 scale.
//! - The body sits at `center + Ry(orbit + phase) * (radius, 0, 0)`; the hand at
//!   `center + Ry(orbit + phase) * (radius + min(60, 3 * a), 0, 0)`, moved
//!   `2 * a` native units toward the camera along its view axis.
//! - After the draw, `spin` loses `0x100` and `roll` gains `0x180`. In flight,
//!   `spin` gains `0x180` and `pitch` gains `0x40`; otherwise `orbit` loses
//!   `0x100`. The scale gains `0x100` while `a < 20`. The age advances while
//!   `a < 20` or in flight.
//!
//! # Flight
//!
//! From age 20 a waiting clock compares its horizontal inward direction
//! `center - body` with the camera's horizontal view direction `focus - eye`.
//! The angle between them (`0x1000` per turn) selects the flight:
//!
//! | Angle | Flight | Native Euler | Divisor |
//! | --- | --- | --- | --- |
//! | `0x380..=0x480`, cross product Y below 1 | 1 | `(-0x50, 0x60, 0)` | 21 |
//! | `0x780..=0x880` | 2 | `(0x40, -0x50, 0)` | 16 |
//! | `0x380..=0x480`, cross product Y 1 or more | 3 | `(0x20, 0x40, 0)` | 12 |
//! | `0..=0x80` | 4 | `(-0x40, -0x60, 0)` | 10 |
//!
//! The destination turns `eye - focus` by the flight's Euler angles in camera
//! axes and adds `focus`. Each native coordinate of a part at `p` moves to
//! `p + trunc((destination - p) / divisor) * (a - 20)`. The game recomputes
//! the destination from the current camera on every draw; Lifestream reads
//! the camera published before each tick.
//!
//! # Body shapes
//!
//! The bodies replace their positions with the first compiled shape. The
//! morph adds the difference to the next shape with weight
//! `accumulator >> 12`, which stays zero until the accumulator saturates. At
//! age 7 the bodies reset to the second shape, so the first difference never
//! shows; the third shape shows from age 13, when `6 * 0x333` saturates.
//!
//! # Packed color
//!
//! The mesh inverse control `0` keeps all source colors, so the
//! [packed color](crate#packed-color) has no effect on them.

mod data;

use crate::native::{native, word, world_float};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ContinuityKey, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, SoundPlacement, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Declares the `HARI` hand and the `HEIST_1` body with native geometry multiplier 25.
///
/// Descriptor flags `0xb4` draw the mesh opaque.
pub(crate) static HASTE: EffectScript = EffectScript {
    name: "heist",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                HAND,
                "ff7/data/battle/magic/heist/hari.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            morph: Some(MeshMorph::Cycle(&SHAPES)),
            ..MeshSource::new(
                BODY,
                "ff7/data/battle/heist_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Haste { clocks: None }),
};

/// Lists the body shapes in shape-weight order.
static SHAPES: [&[[i16; 3]]; 3] = [
    &data::HASTE_SHAPES[0],
    &data::HASTE_SHAPES[1],
    &data::HASTE_SHAPES[2],
];

/// Identifies the `HARI` hand mesh.
const HAND: usize = 0;

/// Identifies the `HEIST_1` body mesh.
const BODY: usize = 1;

/// Plays the four clocks and reveals every result at age 20.
///
/// Action bindings must supply at least one result recipient with an
/// attachment, and the battle root must publish a camera.
#[derive(Clone)]
struct Haste {
    /// Invocation-owned clock states, created on the first tick.
    clocks: Option<[Clock; 4]>,
}

/// Holds a clock's native state between battle frames.
#[derive(Clone)]
struct Clock {
    /// Native world center of the orbit.
    center: IVec3,
    /// Native orbit radius.
    radius: i32,
    /// Native phase angle in units of `0x1000` per turn.
    phase: i32,
    /// Native Euler X angle.
    pitch: i32,
    /// Native spin angle added to the Euler Y angle.
    spin: i32,
    /// Native orbit angle.
    orbit: i32,
    /// Native hand roll, the hand's Euler Z angle.
    roll: i32,
    /// Q12 uniform scale.
    scale: i32,
    /// Clock age in battle frames; it holds at 20 until a flight starts.
    age: i32,
    /// Selected flight, 1..=4, or zero while none.
    flight: u8,
    /// Reports whether the clock drew its age-41 frame.
    done: bool,
}

/// Returns `Ry(angle) * (distance, 0, 0)` in native axes, each component truncated.
fn orbit(angle: i32, distance: i32) -> IVec3 {
    let turn = Angle(angle).radians();
    IVec3::new(
        (distance as f32 * turn.cos()) as i32,
        0,
        (-(distance as f32) * turn.sin()) as i32,
    )
}

/// Returns the angle between two horizontal native directions in units of `0x1000` per turn and the Y of their cross product.
fn sector(view: IVec3, inward: IVec3) -> Option<(i32, f32)> {
    let view = Vec3::new(view.x as f32, 0.0, view.z as f32).try_normalize()?;
    let inward = Vec3::new(inward.x as f32, 0.0, inward.z as f32).try_normalize()?;
    let angle = Angle::units_from_radians(view.dot(inward).clamp(-1.0, 1.0).acos()) as i32;
    // The Q12 cross product of unit vectors keeps the sign of the float one.
    Some((angle, view.cross(inward).y * 4096.0))
}

/// Returns the flight's native Euler angles and divisor.
fn flight(state: u8) -> Option<(IVec3, i32)> {
    match state {
        1 => Some((IVec3::new(-0x50, 0x60, 0), 21)),
        2 => Some((IVec3::new(0x40, -0x50, 0), 16)),
        3 => Some((IVec3::new(0x20, 0x40, 0), 12)),
        4 => Some((IVec3::new(-0x40, -0x60, 0), 10)),
        _ => None,
    }
}

/// Builds a one-frame mesh clip at a native world position.
///
/// The invocation origin anchors the clip, so the sample's translation is
/// the world position less the origin, in world axes. The clip continues the
/// previous frame's clip of continuity key `key`.
fn draw(
    key: u16,
    mesh: usize,
    origin: Vec3,
    position: Vec3,
    rotation: Quat,
    scale: f32,
    shape: f32,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::INVOCATION,
        animation: MeshAnimation::Samples(
            vec![MeshSample {
                transform: Transform {
                    translation: position - origin,
                    rotation,
                    scale: Vec3::splat(scale),
                },
                shape,
                ..MeshSample::IDENTITY
            }]
            .into(),
        ),
        continuity: Some(ContinuityKey(key)),
        ..MeshRecipe::DEFAULT
    })
}

impl Clock {
    /// Draws the clock's body and hand for this battle frame, then advances its state.
    ///
    /// `shape` is the body shape weight of the effect age; `key` and `key + 1`
    /// are the continuity keys of the body and the hand.
    fn tick(
        &mut self,
        context: &EffectContext,
        shape: f32,
        key: u16,
    ) -> Result<Vec<EffectOperation>> {
        let camera = context
            .camera
            .as_ref()
            .context("haste requires the battle camera")?;
        let eye = native(camera.eye);
        let focus = native(camera.focus);
        let turn = self.orbit + self.phase;
        let mut body = self.center + orbit(turn, self.radius);
        let mut hand = self.center + orbit(turn, self.radius + (3 * self.age).min(60));
        if self.flight == 0 && self.age >= 20 {
            if let Some((angle, cross)) = sector(focus - eye, self.center - body) {
                if angle < 0x81 {
                    self.flight = 4;
                }
                if (0x780..0x881).contains(&angle) {
                    self.flight = 2;
                }
                if (0x380..0x481).contains(&angle) {
                    self.flight = if cross < 1.0 { 1 } else { 3 };
                }
            }
        }
        let view = camera.transform()?.rotation;
        if let Some((angles, divisor)) = flight(self.flight) {
            // Native camera axes convert to Bevy camera axes as world axes do,
            // so the native turn applies as `view * turn * view^-1` in Bevy.
            let turned = view * euler_xyz(angles) * view.inverse() * (camera.eye - camera.focus);
            let destination = native(camera.focus + turned);
            let steps = self.age - 20;
            body += (destination - body) / divisor * steps;
            hand += (destination - hand) / divisor * steps;
        }
        let yaw = self.spin - 0x400 + self.phase;
        let scale = Q12(self.scale).to_f32();
        // Native camera Z toward the eye is Bevy camera +Z.
        let toward = view * Vec3::new(0.0, 0.0, 2.0 * self.age as f32 * BATTLE_SCALE);
        let operations = vec![
            draw(
                key,
                BODY,
                context.origin,
                world_float(body),
                euler_xyz(IVec3::new(self.pitch, yaw, 0)),
                scale,
                shape,
            ),
            draw(
                key + 1,
                HAND,
                context.origin,
                world_float(hand) + toward,
                euler_xyz(IVec3::new(self.pitch, yaw, self.roll)),
                scale,
                0.0,
            ),
        ];
        self.done = self.age > 40;
        self.spin = word(self.spin - 0x100);
        self.roll = word(self.roll + 0x180);
        if self.flight != 0 {
            self.spin = word(self.spin + 0x180);
            self.pitch = word(self.pitch + 0x40);
        } else {
            self.orbit = word(self.orbit - 0x100);
        }
        if self.age < 20 {
            self.scale += 0x100;
        }
        if self.age < 20 || self.flight != 0 {
            self.age += 1;
        }
        Ok(operations)
    }
}

impl EffectBehavior for Haste {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x53,
                    placement: SoundPlacement::Recipients,
                }))?;
            let (center, radius) = if context.recipients == 1 {
                let point = context
                    .recipient_points
                    .first()
                    .and_then(Option::as_ref)
                    .context("haste requires the recipient's attachment")?;
                let size = (point.extent / BATTLE_SCALE) as i32;
                (native(point.position), (size + 0xe0).min(0x76c))
            } else {
                let mut center = native(context.origin);
                center.y = -0x380;
                (center, 0x540)
            };
            self.clocks = Some([0, 0x400, 0x800, 0xc00].map(|phase| Clock {
                center,
                radius,
                phase,
                pitch: 0,
                spin: 0,
                orbit: 0,
                roll: 0,
                scale: 0x400,
                age: 0,
                flight: 0,
                done: false,
            }));
        }
        // The morph resets to the second shape at age 7; the third shows once its accumulator saturates at age 13.
        let shape = match age {
            0..=6 => 0.0,
            7..=12 => 1.0,
            _ => 2.0,
        };
        let mut operations = Vec::new();
        let clocks = self
            .clocks
            .as_mut()
            .context("haste clocks start on the first tick")?;
        // Each clock draws its body and hand with two continuity keys of its own.
        for (index, clock) in clocks
            .iter_mut()
            .enumerate()
            .filter(|(_, clock)| !clock.done)
        {
            operations.extend(clock.tick(context, shape, 2 * index as u16)?);
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if age == 20 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(
            age >= 20 && clocks.iter().all(|clock| clock.done),
        ))
    }
}
