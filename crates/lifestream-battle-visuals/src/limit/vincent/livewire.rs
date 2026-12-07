//! Defines Livewire's charge, lightning beams and arcs of Death Gigas (Limit `0x41`).
//!
//! [`Livewire`] keeps the original's child records and draws each live record
//! once per battle frame at native world points. The acting anchor is the
//! acting actor's attachment 0 and its extent; every charge birth samples both
//! again, and the other records read the latest sample. The target-mask center
//! moves to native Y `-864` for the beams, arcs and flashes. The actor stream
//! owns the motions.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=79 | Multiplies the arena by black at stage fade `age * 0x140` (0..=7), `0xa00` (8..=71) and `0xa00 - (age - 72) * 0x140` (72..=79). |
//! | 0..=79 | Births charge sprites at the acting anchor (table below). |
//! | 6 | Plays sound `0x183` at the acting anchor. |
//! | 38 | Plays sound `0x176` on channel 2 at the stereo center. |
//! | 39, 43, 47, 51, 55 | Births a `POWER_1` mesh at the acting anchor. |
//! | 40..=55 | Births a lightning beam and an arc per age. |
//! | 42..=60 | Births two `SPARK_1` flashes per age and moves each recipient's base X by `±32` about its start. |
//! | 65 | Stops channel 1. |
//! | 75 | Reveals every result. |
//! | 80 | Returns the recipients to their start placement. |
//! | 83 | Ends the effect after the last charge sprite. |
//!
//! | Ages | Charge births per age |
//! | --- | --- |
//! | 0..=15 | 1 when `age % 3 == 1` |
//! | 16..=24 | 1 on odd ages |
//! | 25..=37 | 1 |
//! | 38..=62 | 2 |
//! | 63..=64 | 1 |
//! | 65..=79 | 1 on odd ages |
//!
//! # Records
//!
//! Each charge birth of count `n` starts `n` `ELEC_3` and `n >> 1` `HIT_1`
//! sprites. For extent `e`:
//!
//! | Record | Birth | Draws |
//! | --- | --- | --- |
//! | `ELEC_3` | Anchor plus `random % 2e - e` per axis; yaw `0` or `0x800`; scale `trunc(e * 0x1000 / 430) * (0x500 + random % 0xe00) >> 12`; gray `0x50 + random % 64` | Groups 0..=3, `scale >> 1` toward the camera |
//! | `HIT_1` | Anchor plus `random % 2f - f` per axis, `f = e + 0x90`; scale `trunc(e * 0x1000 / 350) * (0x500 + random % 0xc00) >> 12`; gray `0x40 + random % 0x50` | Groups 0..=7, `scale >> 2` toward the camera |
//! | `POWER_1` | Anchor; scale 0, step `trunc(e * 0x1000 / 900)` | Ages 0..=8 facing the camera, `scale >> 2` toward it; black weight `(age - 4) * 0x400` from age 4; scale adds the step, which loses `trunc(step / 3)` |
//! | `SPARK_1` | Center plus `random % 6912 - 3456` (X, Z) and `random % 2880 - 1440` (Y); base `0x1ccc * (0x200 + random % 0x1000) >> 12` | Ages 0..=4 facing the camera at `base * m >> 12`, `base * m >> 16` toward it, `m` = `0x200, 0x500, 0x1000, 0x400, 0x100` |
//! | Beam | End at the center plus `random % 6912 - 3456` (X), `random % 2880 - 1440` (Y), `random % 4608 - 2304` (Z); scale `0x1800 * (0xe00 + random % 0x1200) >> 12` | Ages 0..=8: `ELEC_1` groups 0..=3, then `ELEC_2` groups 0..=3 with the last group again |
//! | Arc | See below | Ages 0..=duration |
//!
//! A beam is a sprite from the acting anchor whose long axis points at its
//! end and that turns about that axis toward the camera. Its long scale is
//! `s + trunc(s / 3)`, `s = 2 * d` for the horizontal distance `d`, so the
//! 256-pixel group (2048 native units) reaches a third past the end. The
//! quad's front faces the camera with its pixel X reversed against
//! camera-facing sprites, so the X scale is negative.
//!
//! An arc starts at a jittered center point (as for beams) moved a third of
//! its distance away from the anchor. It draws an additive Gouraud triangle
//! from the anchor (raw gray 160) to `point + amplitude * direction >> 12` and
//! the point (raw gray 4). After each draw the amplitude grows by its step
//! during the first half of the duration and shrinks after it, the point moves
//! `speed` along the direction, and the direction turns by `24 + random % 50`
//! about the anchor-to-point axis. Birth values: amplitude 8, speed
//! `16 + random % 32`, duration `10 + random % 8`, step
//! `trunc((480 + 2 * (random % 420)) / duration)`; the direction is the
//! normalized `(-y - z, x - z, x + y)` of the point turned by a random angle.
//!
//! # Allowed differences
//!
//! - The original turns the arc's birth direction about an axis that it never
//!   initializes. Lifestream uses the anchor-to-point axis (allowed difference
//!   (a): uninitialized values).
//! - Child records of the original that sit in callback slots before the
//!   owner read the acting anchor of the previous frame. Lifestream updates
//!   every record after the owner's charge births (allowed difference (c):
//!   slot order).

use crate::enemy::frames::{world_frame, SpriteDraw, WORLD};
use crate::native::{native, turn_axis_q12, world};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::vector::normalize_exact;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorPlacement, ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection, Polygon,
        PolygonRecipe, PolygonShape, PolygonVertex, SoundRecipe, SoundVoice, SpriteAssetId,
        SpriteBasis, SpriteOrientation, StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_types::SoundChannel;

use anyhow::Result;
use bevy::prelude::*;
use rand::rngs::SmallRng;
use std::{borrow::Cow, sync::Arc};

const BEAM_SOUND: u16 = 0x176;
const CHARGE_SOUND: u16 = 0x183;

/// Declares the sprite banks, meshes and the dispatch entry.
pub(crate) static LIVEWIRE: EffectScript = EffectScript {
    name: "livewire",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            ELEC_1,
            "ff7/data/battle/limit2/spark/elec_1.s",
            SpriteTextures::Single("ff7/data/battle/limit2/spark/elec_1.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            ELEC_2,
            "ff7/data/battle/elec_2.s",
            SpriteTextures::Single("ff7/data/battle/elec_2.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            ELEC_3,
            "ff7/data/battle/limit2/spark/elec_3.s",
            SpriteTextures::Single("ff7/data/battle/elec_3.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            HIT_1,
            "ff7/data/battle/limit2/spark/hit_1.s",
            SpriteTextures::Single("ff7/data/battle/limit2/spark/hit_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 100 precedes world-unit conversion.
            scale: 100.0,
            ..MeshSource::new(
                POWER_1.0,
                "ff7/data/battle/limit2/spark/power_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                SPARK_1.0,
                "ff7/data/battle/spark_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `ELEC_1` beam bank.
const ELEC_1: usize = 0;

/// Identifies the `ELEC_2` beam bank.
const ELEC_2: usize = 1;

/// Identifies the `ELEC_3` charge bank.
const ELEC_3: usize = 2;

/// Identifies the `HIT_1` charge bank.
const HIT_1: usize = 3;

/// Identifies the `POWER_1` mesh.
const POWER_1: MeshAssetId = MeshAssetId(4);

/// Identifies the `SPARK_1` flash mesh.
const SPARK_1: MeshAssetId = MeshAssetId(5);

/// Defines the acting actor's attachment selector of the acting anchor.
const ANCHOR_POINT: usize = 0;

/// Defines the center's native height.
const CENTER_Y: i32 = -864;

/// Defines the center jitter's native X and Z half extent.
const JITTER: i32 = 3456;

/// Defines the center jitter's native Y half extent.
const JITTER_Y: i32 = 1440;

/// Defines the age that reveals every result.
const RESULT_AGE: u32 = 75;

/// Defines the age that returns the recipients and clears the stage fade.
const RESTORE_AGE: u32 = 80;

/// Lists the `SPARK_1` Q12 scale multipliers of flash ages 0..=4.
const FLASH_SCALES: [i32; 5] = [512, 1280, 4096, 1024, 256];

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Livewire = Livewire {
    anchor: IVec3::ZERO,
    extent: 0,
    center: IVec3::ZERO,
    shakes: Vec::new(),
    charges: Vec::new(),
    beams: Vec::new(),
    arcs: Vec::new(),
};

/// Births and draws the records and moves the recipients.
#[derive(Clone)]
struct Livewire {
    /// Latest native acting anchor.
    anchor: IVec3,
    /// Latest native extent of the acting actor.
    extent: i32,
    /// Native target-mask center at height [`CENTER_Y`].
    center: IVec3,
    /// Recipients that the flashes shake.
    shakes: Vec<Shake>,
    /// Live `ELEC_3` and `HIT_1` sprites.
    charges: Vec<Charge>,
    /// Live beams.
    beams: Vec<Beam>,
    /// Live arcs.
    arcs: Vec<Arc3>,
}

/// Holds a recipient's start placement and shake phase.
#[derive(Clone)]
struct Shake {
    /// Original actor index.
    identity: u16,
    /// Base placement in Bevy world units at the start.
    placement: Vec3,
    /// Base facing at the start.
    rotation: Quat,
    /// Random parity; an odd value reverses the offsets.
    parity: i32,
    /// Number of shake frames so far.
    count: i32,
}

/// Holds a charge sprite.
#[derive(Clone)]
struct Charge {
    /// Bank of the sprite.
    bank: usize,
    /// Last drawn age.
    last: i32,
    /// Native world point.
    point: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Raw RGB gray.
    gray: i32,
    /// Reverses the quad's X for the `0x800` yaw.
    mirrored: bool,
    /// Divides the scale for the camera-ray offset.
    toward: i32,
    /// Age of the next draw.
    age: i32,
}

/// Holds a beam.
#[derive(Clone)]
struct Beam {
    /// Native world end point.
    end: IVec3,
    /// Q12 width scale.
    scale: i32,
    /// Age of the next draw.
    age: i32,
}

/// Holds an arc.
#[derive(Clone)]
struct Arc3 {
    /// Native world point.
    point: IVec3,
    /// Q12 direction of the bend.
    direction: IVec3,
    /// Native bend amplitude.
    amplitude: i32,
    /// Native amplitude change per frame.
    step: i32,
    /// Native movement per frame along the direction.
    speed: i32,
    /// Last drawn age.
    duration: i32,
    /// Age of the next draw.
    age: i32,
}

/// Darkens the stage to Q12 `0xa00` in eight frames, holds and lightens it from age 72 by `0x140` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 0x140 << 16,
    rise_frames: 8,
    hold: 0xa00,
    fall_age: 72,
    fall_from: 0xa00 << 16,
    fall_step: 0x140 << 16,
};

/// Returns the number of charge births on owner age `age`.
fn charge_count(age: u32) -> usize {
    match age {
        0..16 => usize::from(age % 3 == 1),
        16..25 => usize::from(age % 2 == 1),
        25..38 => 1,
        38..63 => 2,
        63..65 => 1,
        65..80 => usize::from(age % 2 == 1),
        _ => usize::from(age % 3 == 1),
    }
}

/// Returns a random offset in `-half..half`.
fn jitter(random: &mut SmallRng, half: i32) -> i32 {
    centered(random, 2 * half)
}

/// Normalizes a native vector to Q12 and returns its squared length.
///
/// A zero vector stays zero.
fn normalize(vector: IVec3) -> (IVec3, i64) {
    (
        normalize_exact(vector).0,
        vector.as_i64vec3().length_squared(),
    )
}

/// Returns the Bevy Euler angles `(x, y, 0)` that turn Bevy +Y onto `direction`.
///
/// `Ry(y) * Rx(x)` maps +Y to `(sin x sin y, cos x, sin x cos y)`.
fn upright(direction: Vec3) -> Vec3 {
    let Some(direction) = direction.try_normalize() else {
        return Vec3::ZERO;
    };
    let horizontal = Vec2::new(direction.x, direction.z).length();
    Vec3::new(
        horizontal.atan2(direction.y),
        direction.x.atan2(direction.z),
        0.0,
    )
}

/// Returns a camera-facing mesh at a native point, moved toward the camera.
///
/// `samples` holds the Q12 scale, the native camera-ray offset and the Q12
/// black weight of each draw.
fn facing_mesh(mesh: MeshAssetId, point: IVec3, samples: &[(i32, i32, i32)]) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        animation: MeshAnimation::Samples(
            samples
                .iter()
                .map(|(scale, radial, black)| MeshSample {
                    transform: Transform::from_scale(Vec3::splat(Q12(*scale).to_f32())),
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(*black).to_f32().min(1.0)),
                    radial: *radial as f32 * BATTLE_SCALE,
                    ..MeshSample::IDENTITY
                })
                .collect(),
        ),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

impl Livewire {
    /// Samples the acting anchor and extent of the current tick.
    fn refresh(&mut self, context: &EffectContext) {
        if let Some(source) = context.source.as_ref() {
            if let Some(point) = source.attachments[ANCHOR_POINT] {
                self.anchor = native(point);
            }
            self.extent = (source.extent / BATTLE_SCALE).round() as i32;
        }
    }

    /// Births `count` `ELEC_3` and `count >> 1` `HIT_1` sprites at the refreshed anchor.
    fn charge(&mut self, context: &mut EffectContext, count: usize) {
        self.refresh(context);
        let extent = self.extent.max(1);
        let random = &mut context.random;
        for _ in 0..count {
            let point = self.anchor
                + IVec3::new(
                    jitter(random, extent),
                    jitter(random, extent),
                    jitter(random, extent),
                );
            let mirrored = rand15(random) & 1 == 1;
            let scale = Q12::ratio(extent, 430).mul(rand_mod(random, 0xe00) + 0x500);
            let gray = (rand15(random) & 0x3f) + 0x50;
            self.charges.push(Charge {
                bank: ELEC_3,
                last: 3,
                point,
                scale,
                gray,
                mirrored,
                toward: 1,
                age: 0,
            });
        }
        let reach = extent + 0x90;
        for _ in 0..count >> 1 {
            let point = self.anchor
                + IVec3::new(
                    jitter(random, reach),
                    jitter(random, reach),
                    jitter(random, reach),
                );
            let scale = Q12::ratio(extent, 350).mul(rand_mod(random, 0xc00) + 0x500);
            let gray = rand_mod(random, 0x50) + 0x40;
            self.charges.push(Charge {
                bank: HIT_1,
                last: 7,
                point,
                scale,
                gray,
                mirrored: false,
                toward: 2,
                age: 0,
            });
        }
    }

    /// Returns a jittered center point for a beam or an arc.
    fn jittered(&self, random: &mut SmallRng) -> IVec3 {
        // The Z extent is trunc(3456 / 3) * 2 = 2304.
        self.center
            + IVec3::new(
                jitter(random, JITTER),
                jitter(random, JITTER_Y),
                jitter(random, JITTER / 3 * 2),
            )
    }

    /// Births an arc at a jittered center point.
    fn arc(&mut self, random: &mut SmallRng) {
        let mut point = self.jittered(random);
        let speed = (rand15(random) & 0x1f) + 0x10;
        let step = rand_mod(random, 0x1a4) * 2 + 0x1e0;
        let (axis, squared) = normalize(point - self.anchor);
        let distance = (squared as f64).sqrt() as i32 / 3;
        point += Q12Vec3(axis).scale(distance);
        let (tangent, _) = normalize(IVec3::new(
            -point.z - point.y,
            point.x - point.z,
            point.x + point.y,
        ));
        let direction = turn_axis_q12(tangent, axis, rand15(random) & 0xfff);
        let duration = (rand15(random) & 7) + 10;
        self.arcs.push(Arc3 {
            point,
            direction,
            amplitude: 8,
            step: step / duration,
            speed,
            duration,
            age: 0,
        });
    }

    /// Draws every live record once and advances it.
    fn draw(&mut self, context: &mut EffectContext) -> Result<()> {
        let mut operations = Vec::new();
        for charge in &mut self.charges {
            let scale = Q12(charge.scale).to_f32();
            let mut draw = SpriteDraw::facing(
                SpriteAssetId(charge.bank),
                0,
                charge.age as usize,
                charge.point,
                scale,
                color::modulation(charge.gray),
            );
            if charge.mirrored {
                // A native 0x800 yaw turns the camera-facing quad about its Y axis.
                draw.scale.x = -scale;
            }
            operations.push(draw.operation_toward(-(charge.scale >> charge.toward)));
            charge.age += 1;
        }
        self.charges.retain(|charge| charge.age <= charge.last);
        for beam in &mut self.beams {
            let span = beam.end - self.anchor;
            let horizontal = IVec2::new(span.x, span.z).as_dvec2().length() as i32;
            let long = 2 * horizontal + 2 * horizontal / 3;
            let (bank, group) = if beam.age < 4 {
                (ELEC_1, beam.age)
            } else {
                // ELEC_2 has four groups; age 8 requests group 4 and draws the last group.
                (ELEC_2, (beam.age - 4).min(3))
            };
            let mut draw = SpriteDraw::facing(
                SpriteAssetId(bank),
                0,
                group as usize,
                self.anchor,
                1.0,
                1.0,
            );
            draw.scale = Vec2::new(-beam.scale as f32, long as f32) / 4096.0;
            draw.orientation = SpriteOrientation::Euler {
                basis: SpriteBasis::Axis(BasisFrame::Anchor),
                angles: VectorSpread::Fixed {
                    value: upright(world(span)),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            };
            operations.push(draw.operation());
            beam.age += 1;
        }
        self.beams.retain(|beam| beam.age <= 8);
        let mut polygons = Vec::new();
        for arc in &mut self.arcs {
            let bright = Vec3::splat(color::flat(160));
            let dim = Vec3::splat(color::flat(4));
            let tip = arc.point + Q12Vec3(arc.direction).scale(arc.amplitude);
            let vertex = |point: IVec3, color: Vec3| PolygonVertex {
                position: world(point),
                offset: Vec2::ZERO,
                color,
            };
            polygons.push(Polygon {
                delay: 0,
                frames: Arc::new([PolygonShape::Triangle([
                    vertex(self.anchor, bright),
                    vertex(tip, dim),
                    vertex(arc.point, dim),
                ])]),
            });
            if arc.age < arc.duration >> 1 {
                arc.amplitude += arc.step;
            } else {
                arc.amplitude -= arc.step;
            }
            let (axis, _) = normalize(arc.point - self.anchor);
            arc.point += Q12Vec3(arc.direction).scale(arc.speed);
            let angle = rand_mod(&mut context.random, 0x32) + 0x18;
            arc.direction = turn_axis_q12(arc.direction, axis, angle);
            arc.age += 1;
        }
        self.arcs.retain(|arc| arc.age <= arc.duration);
        if !polygons.is_empty() {
            operations.push(EffectOperation::Polygons(PolygonRecipe::new(
                EffectAnchor::frame(WORLD, Vec3::ZERO).unshifted(),
                polygons.into(),
            )));
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        Ok(())
    }
}

impl EffectBehavior for Livewire {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.refresh(context);
            let origin = native(context.origin);
            self.center = IVec3::new(origin.x, CENTER_Y, origin.z);
            let mut recipients: Vec<_> = context
                .recipient_points
                .iter()
                .flatten()
                .map(|recipient| (recipient.identity, recipient.placement, recipient.rotation))
                .collect();
            recipients.sort_by_key(|(identity, _, _)| *identity);
            recipients.dedup_by_key(|(identity, _, _)| *identity);
            self.shakes = recipients
                .into_iter()
                .map(|(identity, placement, rotation)| Shake {
                    identity,
                    placement,
                    rotation,
                    parity: rand15(&mut context.random),
                    count: 0,
                })
                .collect();
            let mut branch = context.branch(None, 0);
            branch.start(world_frame())?;
            branch.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RESTORE_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if age > RESTORE_AGE {
            // The owner retired at the restore age; the records drain first.
            if self.charges.is_empty() && self.beams.is_empty() && self.arcs.is_empty() {
                return Ok(Flow::Return);
            }
            self.draw(context)?;
            return Ok(Flow::Running);
        }
        let count = charge_count(age);
        if count > 0 {
            self.charge(context, count);
        }
        let mut operations = Vec::new();
        match age {
            6 => operations.push(EffectOperation::sound(SoundRecipe::at(
                CHARGE_SOUND,
                EffectAnchor::source(PointSelection::Attachment(ANCHOR_POINT)),
            ))),
            // Raw pan 0x40 is the stereo center.
            38 => operations.push(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(BEAM_SOUND),
            }),
            65 => operations.push(EffectOperation::StopSound(SoundChannel::Channel1)),
            _ => {}
        }
        if (37..57).contains(&age) && (age + 1).is_multiple_of(4) {
            let mut scale = 0;
            let mut step = Q12::ratio(self.extent, 900).0;
            let samples: Vec<_> = (0..9)
                .map(|draw: i32| {
                    let sample = (scale, -(scale >> 2), (draw - 4).max(0) * 0x400);
                    scale += step;
                    step -= step / 3;
                    sample
                })
                .collect();
            operations.push(facing_mesh(POWER_1, self.anchor, &samples));
        }
        if (40..56).contains(&age) {
            let end = self.jittered(&mut context.random);
            let scale = Q12(0x1800).mul(rand_mod(&mut context.random, 0x1200) + 0xe00);
            self.beams.push(Beam { end, scale, age: 0 });
            self.arc(&mut context.random);
        }
        if (42..61).contains(&age) {
            for _ in 0..2 {
                let random = &mut context.random;
                let point = self.center
                    + IVec3::new(
                        jitter(random, JITTER),
                        jitter(random, JITTER_Y),
                        jitter(random, JITTER),
                    );
                let base = Q12(0x1ccc).mul((rand15(random) & 0xfff) + 0x200);
                let samples: Vec<_> = FLASH_SCALES
                    .iter()
                    .map(|multiplier| (Q12(base).mul(*multiplier), -((base * multiplier) >> 16), 0))
                    .collect();
                operations.push(facing_mesh(SPARK_1, point, &samples));
            }
            for shake in &mut self.shakes {
                let mut offset = if shake.count & 1 == 0 { -0x20 } else { 0x20 };
                if shake.parity & 1 != 0 {
                    offset = -offset;
                }
                shake.count += 1;
                // Native X keeps its sign in Bevy.
                operations.push(EffectOperation::PlaceActors(ActorPlacement {
                    selection: StageSelection::Index(shake.identity),
                    translation: shake.placement + Vec3::X * offset as f32 * BATTLE_SCALE,
                    rotation: shake.rotation,
                }));
            }
        }
        if age == RESTORE_AGE {
            for shake in &self.shakes {
                operations.push(EffectOperation::PlaceActors(ActorPlacement {
                    selection: StageSelection::Index(shake.identity),
                    translation: shake.placement,
                    rotation: shake.rotation,
                }));
            }
        }
        {
            let mut branch = context.branch(None, 0);
            branch.start_all(operations)?;
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        self.draw(context)?;
        Ok(Flow::Running)
    }
}
