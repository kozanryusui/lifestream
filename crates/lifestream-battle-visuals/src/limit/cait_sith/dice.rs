//! Draws Cait Sith's resolved Dice faces through launch, bounce and fade.
//!
//! Resolution owns the face values. The behavior samples visual trajectories at
//! launch and emits finite mesh clips, so pause holds their playback clocks.
//! Native positions convert to Bevy `(x, -y, -z)` at 0.01 world units per unit.
//! Mesh assets preserve the numbered face textures and their source UVs.
//!
//! The launch, result and retirement ages follow the source timeline. The
//! behavior simulates every die's integer motion, collisions, bounces and face
//! alignment at launch ([`simulate`]) and plays the drawn poses as mesh clips.

use crate::native::{native, world_float};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::vector::normalize_exact;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Declares the numbered die geometry and its ordinary and fading materials.
pub(crate) static DICE: EffectScript = EffectScript {
    name: "dice",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/dise.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/dise.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DICE_START),
};

/// Supplies the state cloned at each Dice invocation.
static DICE_START: Dice = Dice {
    fades: Vec::new(),
    contacts: Vec::new(),
};

/// Launches resolved dice and reveals their damage after the final mesh submissions.
#[derive(Clone)]
struct Dice {
    /// Definition-owned late mesh clips, retained from launch until their birth at age 51.
    fades: Vec<MeshRecipe>,
    /// Definition-owned contact sound cues sampled at launch and retained through playback.
    contacts: Vec<DiceContact>,
}

/// Retains a die's contact position until its sound cue.
#[derive(Clone, Copy)]
struct DiceContact {
    /// Definition-owned contact age in unpaused invocation ticks.
    age: u32,
    /// Definition-owned displacement from the launch point in Bevy world units and axes.
    offset: Vec3,
}

/// Defines the launch age in unpaused battle frames.
const LAUNCH: u32 = 9;
/// Defines the die's ordinary material duration in unpaused battle frames.
const ORDINARY_TICKS: usize = 42;
/// Defines the die's total display duration in unpaused battle frames, ages 0 through 50.
const DIE_TICKS: u32 = 51;
/// Defines the first late-material age in invocation ticks: `9 + 42`.
const FADE: u32 = LAUNCH + ORDINARY_TICKS as u32;
/// Defines the result age in unpaused battle frames.
const REVEAL: u32 = 55;
/// Defines the owner return age in unpaused battle frames.
const RETURN: u32 = 60;

/// Identifies the acting actor's attachment selector that the throw starts from.
const THROW_POINT: usize = 6;

/// Selects the acting actor's throw point.
const THROW: EffectAnchor = EffectAnchor::source(PointSelection::Attachment(THROW_POINT));

/// Holds a die's native state on the die clock.
///
/// Positions, velocities and gravity are native units per frame with Y down;
/// angles use `0x1000` units per turn and directions are Q12 vectors.
struct Die {
    /// Native position.
    position: IVec3,
    /// Native velocity per frame.
    velocity: IVec3,
    /// Native gravity added to the vertical speed per frame.
    gravity: i32,
    /// Flight pitch and its step per frame.
    pitch: (i32, i32),
    /// Flight roll and its step per frame.
    roll: (i32, i32),
    /// Face-alignment angle and its step per frame.
    turn: (i32, i32),
    /// Q12 face-alignment axis, written when the flight first touches down.
    axis: Vec3,
    /// Frames left in the current bounce or alignment.
    countdown: i32,
    /// Face index whose normal must end up, `0..6`.
    face: usize,
    /// Q12 planar direction of travel.
    direction: IVec3,
    /// Flight (0), bounce (1) or alignment (2) state.
    state: u8,
}

/// Lists the native Q12 face normals of die faces 1 through 6.
const FACE_NORMALS: [Vec3; 6] = [
    Vec3::new(0.0, -4096.0, 0.0),
    Vec3::new(0.0, 0.0, -4096.0),
    Vec3::new(4096.0, 0.0, 0.0),
    Vec3::new(-4096.0, 0.0, 0.0),
    Vec3::new(0.0, 0.0, 4096.0),
    Vec3::new(0.0, 4096.0, 0.0),
];

/// Defines the native up direction, Q12 `(0, -0x1000, 0)`.
const UP: Vec3 = Vec3::new(0.0, -4096.0, 0.0);

/// Defines the native contact height: dice rest at native Y `-100`.
const FLOOR: i32 = -100;

/// Defines the native distance below which two dice collide.
const COLLISION: f32 = 151.0;

/// Returns the angle in `0x1000` units per turn and the unit axis that turn `from` onto `to`.
fn angle_axis(from: Vec3, to: Vec3) -> (i32, Vec3) {
    let cross = from.cross(to);
    let angle = Angle::units_from_radians(cross.length().atan2(from.dot(to))) as i32;
    (angle, cross.normalize_or_zero())
}

/// Returns the frames until a bounce with native vertical speed `speed` and gravity `gravity` lands.
///
/// The loop adds the speed to the height, the gravity to the speed and removes a
/// sixteenth of the gravity, and stops when the height is back at zero with a
/// downward speed, after at most 99 frames.
fn landing(speed: i32, gravity: i32) -> i32 {
    let (mut height, mut speed, mut gravity) = (speed, speed + gravity, gravity);
    let mut frames = 0;
    while frames <= 0x62 {
        height += speed;
        speed += gravity;
        gravity -= gravity >> 4;
        if height >= 0 && speed > 0 {
            break;
        }
        frames += 1;
    }
    frames.max(1)
}

impl Die {
    /// Rotates the velocity by a native yaw and keeps two thirds of its planar part.
    fn swerve(&mut self, yaw: i32) {
        let turned =
            (Mat3::from_rotation_y(Angle(yaw).radians()) * self.velocity.as_vec3()).as_ivec3();
        self.velocity = IVec3::new(turned.x / 3 * 2, turned.y, turned.z / 3 * 2);
    }

    /// Moves the die by its velocity and applies its gravity.
    fn fall(&mut self) {
        self.position += self.velocity;
        self.velocity.y += self.gravity;
        self.gravity -= self.gravity >> 4;
    }
}

/// Simulates every die of the throw and returns each die's native position and Bevy rotation per frame plus the contact sounds.
///
/// Dice update in slot order on each frame. A die first publishes its position;
/// from age 8 it pushes away from every die whose published position lies within
/// 151 native units, turning its planar velocity by `-(400..599)` angle units
/// about the axis from its direction to the other die and moving by one and a
/// half velocities. It then draws at its position and turns, and updates its
/// state. In flight it falls under gravity and spins until native Y `-100`.
/// When it lands it turns its face toward up: an angle up to `0x200` aligns in
/// one frame; a larger angle bounces it with a random yaw, either flat for
/// `6..=9` frames while it rolls `angle + 0x2000` (even angles, with sound
/// `0x226`) or up in a short arc while it rolls `min(angle, 0x400) + 0x1000`. A
/// later check after a bounce aligns small angles or bounces again with a
/// short arc and the remaining angle.
fn simulate(
    random: &mut SmallRng,
    origin: IVec3,
    facing: i32,
    faces: &[usize],
) -> (Vec<Vec<(IVec3, Quat)>>, Vec<(u32, IVec3)>) {
    let mut dice: Vec<Die> = faces
        .iter()
        .map(|face| {
            let position = origin
                + IVec3::new(
                    random.random_range(0..200) - 100,
                    0,
                    random.random_range(0..200) - 100,
                );
            let yaw = facing - 0x15e + random.random_range(0..700);
            // The compiled direction (0, 0, -0x1000) turned by the yaw.
            let direction = (Mat3::from_rotation_y(Angle(yaw).radians())
                * Vec3::new(0.0, 0.0, -4096.0))
            .as_ivec3();
            let speed = random.random_range(0..0x1e) + 0x50;
            let velocity = IVec3::new(
                Q12(direction.x).mul(speed),
                -(random.random_range(0..0x5a) + 0x140),
                Q12(direction.z).mul(speed),
            );
            let gravity = random.random_range(0..0x14) + 0x50;
            let pitch = random.random_range(0..100) + 400;
            let roll = random.random_range(0..0x5a) + 0x154;
            Die {
                position,
                velocity,
                gravity,
                pitch: (0, pitch),
                roll: (0, roll),
                turn: (0, 0),
                axis: Vec3::ZERO,
                countdown: 0,
                face: *face,
                direction,
                state: 0,
            }
        })
        .collect();
    let mut published: Vec<Option<IVec3>> = vec![None; dice.len()];
    let mut frames = vec![Vec::with_capacity(DIE_TICKS as usize); dice.len()];
    let mut contacts = Vec::new();
    for age in 0..DIE_TICKS {
        for slot in 0..dice.len() {
            let Some(die) = dice.get_mut(slot) else {
                continue;
            };
            if let Some(entry) = published.get_mut(slot) {
                *entry = Some(die.position);
            }
            if age >= 8 {
                for (other, position) in published.iter().enumerate() {
                    let Some(position) = position.filter(|_| other != slot) else {
                        continue;
                    };
                    let delta = (position - die.position).as_vec3();
                    if delta.length().trunc() >= COLLISION {
                        continue;
                    }
                    let toward = normalize_exact((position - die.position).with_y(0))
                        .0
                        .as_vec3();
                    let (_, axis) = angle_axis(die.direction.as_vec3(), toward);
                    let angle = -(random.random_range(0..200) + 400);
                    let turn = Mat3::from_axis_angle(axis, Angle(angle).radians());
                    let planar = (turn
                        * Vec3::new(die.velocity.x as f32, 0.0, die.velocity.z as f32))
                    .as_ivec3();
                    die.velocity.x = planar.x;
                    die.velocity.z = planar.z;
                    die.direction = normalize_exact(planar).0;
                    die.position.x += planar.x + (planar.x >> 1);
                    die.position.z += planar.z + (planar.z >> 1);
                }
            }
            let euler = Mat3::from_rotation_x(Angle(die.pitch.0).radians())
                * Mat3::from_rotation_z(Angle(die.roll.0).radians());
            let drawn = die.position;
            let normal = FACE_NORMALS.get(die.face).cloned().unwrap_or(UP);
            let mut rotation = euler;
            if die.state == 0 {
                if die.position.y < FLOOR {
                    die.fall();
                    die.pitch.0 += die.pitch.1;
                    die.roll.0 += die.roll.1;
                    die.position.y = die.position.y.min(FLOOR);
                } else {
                    let (angle, axis) = angle_axis(euler * normal, UP);
                    die.axis = axis;
                    if angle < 0x201 {
                        die.state = 2;
                        die.turn = (angle, 0);
                        die.countdown = 1;
                    } else {
                        die.state = 1;
                        if angle & 1 == 0 {
                            die.swerve(random.random_range(0..600) - 300);
                            die.position.y = FLOOR - 1;
                            die.velocity.y = 0;
                            die.gravity = 0;
                            let frames = random.random_range(0..4) + 6;
                            die.turn = (0, (angle + 0x2000) / frames);
                            die.countdown = frames;
                            die.position.x += die.velocity.x;
                            die.position.z += die.velocity.z;
                            contacts.push((age, die.position));
                        } else {
                            die.swerve(random.random_range(0..0x1000));
                            die.velocity.y = -(random.random_range(0..0x28) + 100);
                            die.gravity = random.random_range(0..0x10) + 0x20;
                            let frames = landing(die.velocity.y, die.gravity);
                            die.turn = (0, (angle.min(0x400) + 0x1000) / frames);
                            die.countdown = frames;
                            die.position.y += die.velocity.y;
                            die.velocity.y += die.gravity;
                            die.gravity -= die.gravity >> 4;
                        }
                    }
                }
            } else {
                if die.state == 1 {
                    if die.position.y < FLOOR && die.countdown > 0 {
                        die.fall();
                        die.position.y = die.position.y.min(FLOOR);
                    } else {
                        die.state = 2;
                    }
                }
                // The alignment turn applies after the flight turns; the drawn turn is this frame's angle.
                rotation = Mat3::from_axis_angle(die.axis, Angle(die.turn.0).radians()) * euler;
                if die.countdown < 1 {
                    let (angle, _) = angle_axis(rotation * normal, UP);
                    if angle < 0x201 {
                        die.turn = (die.turn.0 + angle, 0);
                        die.countdown = 1;
                        die.position.y = FLOOR;
                    } else {
                        die.swerve(random.random_range(0..0x1000));
                        die.state = 1;
                        die.velocity.y = -(random.random_range(0..0x1e) + 0x50);
                        die.gravity = random.random_range(0..10) + 0x1a;
                        let frames = landing(die.velocity.y, die.gravity);
                        die.turn.1 = angle / frames;
                        die.countdown = frames;
                        die.position.y += die.velocity.y;
                        die.velocity.y += die.gravity;
                        die.gravity -= die.gravity >> 4;
                    }
                } else {
                    die.turn.0 += die.turn.1;
                    die.countdown -= 1;
                }
            }
            // Native rotations convert to Bevy by flipping the Y and Z axes on both sides.
            let native = Quat::from_mat3(&rotation);
            let bevy = Quat::from_xyzw(native.x, -native.y, -native.z, native.w).normalize();
            if let Some(path) = frames.get_mut(slot) {
                path.push((drawn, bevy));
            }
        }
    }
    (frames, contacts)
}

impl EffectBehavior for Dice {
    /// Emits mesh clips and result cues on the invocation's fixed clock.
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == LAUNCH {
            ensure!(
                (2..=6).contains(&context.dice.len()),
                "Dice requires two through six resolved faces"
            );
            let source = context
                .source
                .as_ref()
                .context("Dice source attachment is absent")?;
            let point = source
                .attachments
                .get(THROW_POINT)
                .cloned()
                .flatten()
                .context("Dice throw attachment is absent")?;
            ensure!(
                point.is_finite() && source.rotation.is_normalized(),
                "Dice source pose is non-finite"
            );
            // Bevy Ry(t) is native yaw -t.
            let origin = native(point);
            let forward = source.rotation * Vec3::Z;
            let facing = Angle::units_from_radians(-forward.x.atan2(forward.z)).round() as i32;
            // Face values 1..=6 are face indices 0..=5.
            let faces: Vec<usize> = context.dice.iter().map(|face| *face as usize - 1).collect();
            let (paths, contacts) = simulate(&mut context.random, origin, facing, &faces);
            let bevy = |position: IVec3| world_float(position - origin);
            self.contacts = contacts
                .into_iter()
                .map(|(age, position)| DiceContact {
                    age: LAUNCH + age,
                    offset: bevy(position),
                })
                .collect();
            let mut clips = Vec::new();
            for path in paths {
                let samples: Vec<MeshSample> = path
                    .iter()
                    .zip(0u32..)
                    .map(|((position, rotation), age)| {
                        let kept = if age >= ORDINARY_TICKS as u32 {
                            // Native interpolation 128,112,...,0 gives RGB factors 255,224,...,0.
                            let control = 128 - (age - ORDINARY_TICKS as u32) * 16;
                            color::modulation(control as i32)
                        } else {
                            1.0
                        };
                        MeshSample {
                            transform: Transform {
                                translation: bevy(*position),
                                rotation: *rotation,
                                // Native Q12 scale 0x5d1 multiplies descriptor scale 25 in the asset.
                                scale: Vec3::splat(Q12(0x5d1).to_f32()),
                            },
                            display_mix: color::keep(kept),
                            ..MeshSample::IDENTITY
                        }
                    })
                    .collect();
                let ordinary: Arc<[MeshSample]> = samples
                    .get(..ORDINARY_TICKS)
                    .context("Dice ordinary samples are absent")?
                    .to_vec()
                    .into();
                let late: Arc<[MeshSample]> = samples
                    .get(ORDINARY_TICKS..)
                    .context("Dice fade samples are absent")?
                    .to_vec()
                    .into();
                clips.push(MeshRecipe {
                    mesh: MeshAssetId(0),
                    anchor: EffectAnchor::saved(0),
                    animation: MeshAnimation::Samples(ordinary),
                    ..MeshRecipe::DEFAULT
                });
                self.fades.push(MeshRecipe {
                    mesh: MeshAssetId(1),
                    anchor: EffectAnchor::saved(0),
                    animation: MeshAnimation::Samples(late),
                    ..MeshRecipe::DEFAULT
                });
            }
            let mut branch = context.branch(None, 0);
            // Equal heading anchors select world +Z, preserving world-axis contact offsets.
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(0),
                origin: THROW,
                axes: Vec3::ONE,
                heading: FrameHeading::Axis {
                    toward: THROW,
                    axis: Vec3::Z,
                },
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(0),
                anchor: THROW,
            })?;
            branch.start(EffectOperation::sound(SoundRecipe::at(
                0x15,
                EffectAnchor::saved(0),
            )))?;
            for clip in clips {
                branch.start(EffectOperation::Mesh(clip))?;
            }
        }
        if context.age == FADE {
            let mut branch = context.branch(None, 0);
            for clip in self.fades.drain(..) {
                branch.start(EffectOperation::Mesh(clip))?;
            }
        }
        for contact in &self.contacts {
            if contact.age == context.age && context.age < RETURN {
                context
                    .branch(None, 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0x226,
                        EffectAnchor::frame(0, contact.offset),
                    )))?;
            }
        }
        if context.age == REVEAL {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(context.age >= RETURN))
    }
}
