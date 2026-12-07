//! Builds CLUB2's finish: a beam storm from the acting enemy and falling stones at the first recipient.
//!
//! On finish age 0 the finish saves the first recipient's attachment 0 `T`,
//! the reach `R = min(extent + 0x2a0, 0x76c)` and the source `S`: the acting
//! enemy's attachment 10 raised by native `0x1f8`. It plays sound `0x1d9` at
//! `T`. The owner ends after finish age 60.
//!
//! | Finish age | Operations |
//! | --- | --- |
//! | 0 | Starts the `ELEC1`, `SOTO` and `KUEISA` meshes at `S`; each draws ages `0..=54`. |
//! | 6 | Starts five `BIMU1` and five `BIMU2` beams from `S`; each draws ages `0..=48`. |
//! | 10..=49 | Starts a `JO_C04` spark near `T` on each age. |
//! | 15, 17, .., 39 | Starts a falling `ISI` stone from `S`. |
//! | 55 | Reveals the first recipient. |
//!
//! # Source meshes
//!
//! Each mesh turns by its saved rates after each draw. Rates are random per
//! cast.
//!
//! | Mesh | Q12 scale | Euler | Start angles, rates | Control |
//! | --- | --- | --- | --- | --- |
//! | `ELEC1` | `1462` | `(x, 0, z)` | 0, 0; X `64..=135`, Z `44..=101` | `q * 42` for `q = age % 6 < 3`, else `128 - (q - 3) * 42` |
//! | `SOTO1..10` (`age % 10`) | `1376` | `(x, 0, z)` | `0xe0`, `-100`; X `-(24..=53)`, Z `12..=31` | `24 * age` on 0..=7, 192 on 8..=45, `192 - 24 * (age - 46)` |
//! | `KUEISA` | `1339` | `(x, y, 0)` | `18`, `36`; X `-(36..=75)`, Y `22..=53` | Inverse Q12 `0x1000 - 0x200 * age` on 0..=7, 0 on 8..=45, `0x200 * (age - 46)` |
//!
//! # Beams
//!
//! A beam ends at `T` plus a native X/Z offset in `[-R, R)` at native Y 0.
//! It is a `BIMU` quad at `S` whose local +Y points along `E - S` with Q12
//! axes `(0x2000, L, 0x2000)`, `L = min(trunc(|E - S| * 4096 / 1920), 0x7fff)`.
//! On each draw the quad first turns about the vertical axis so its local -Z
//! points from the midpoint of `S` and `T` toward the camera eye, then tilts
//! local +Y onto the beam. Groups: `BIMU1` ages `0..=11`, then
//! `12 + (age - 12) % 4`; `BIMU2` ages `0..=3`, then `4 + (age - 4) % 4`. Raw
//! RGB is 128 before age 36 and `128 - 10 * (age - 36)` afterward.
//!
//! # Stones and bursts
//!
//! A stone moves from `S` toward `T` plus a native X/Z offset in
//! `[-2 * trunc(R / 3), 2 * trunc(R / 3))` at Y 0 over `N = 12..=15` steps:
//! the velocity is `trunc((E - S) / N)` and loses `v >> 6` after each move.
//! It draws one of six `ISI` meshes with Euler `(x, 0, z)`, X rate
//! `48..=143` and Z rate half of it, at Q12 scale
//! `((random % 3584 + 2560) * 1764) >> 13` that grows by `trunc(scale / N)`,
//! a step that grows by a sixty-fourth. After a draw on age `N + 4` or above
//! native Y `-121` it becomes a `BAKU1` burst on the ground below it. The
//! burst draws ages `0..=10` with X/Z scale `stone + 256 + (random & 511)`,
//! growing by an eighth, and Y scale `2 * stone`, shrinking by an eighth, at
//! control `128 - 12 * age`.
//!
//! # Sparks
//!
//! A spark lies at `T` plus native offsets in `[-R / 2, R / 2)` per axis with
//! Q12 scale `((random % 3584 + 2560) * 3200) >> 12`, moved native
//! `scale >> 4` toward the camera. It draws `JO_C04` groups `0..=3` from the
//! `seffect3` page.
//!
//! # Differences
//!
//! - The burst's yaw reads a field that its birth leaves uninitialized, so
//!   the original shows the yaw of an earlier callback in the same slot.
//!   Lifestream draws the burst at yaw 0 (uninitialized value, category a).

use super::{inverse_mix, native, WORLD};
use crate::native::{word, world};
use lifestream_battle::authoring::behavior::Timeline;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_battle::authoring::{
    behavior::EffectContext,
    recipe::{
        AnchorRadial, BasisFrame, EffectAnchor, EffectOperation, MeshAssetId, MeshSample,
        ParticleDistribution, ParticleRecipe, SoundRecipe, SpriteAssetId, SpriteBasis,
        SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Identifies the additive `ELEC1` descriptor.
pub(super) const ELEC: MeshAssetId = MeshAssetId(1);

/// Identifies the additive `KUEISA` descriptor.
pub(super) const KUEISA: MeshAssetId = MeshAssetId(2);

/// Identifies the first of the ten additive `SOTO1..10` descriptors.
pub(super) const SOTO: usize = 3;

/// Identifies the first of the six opaque `ISI1..6` descriptors.
pub(super) const ISI: usize = 13;

/// Identifies the additive `BAKU1` descriptor.
pub(super) const BAKU: MeshAssetId = MeshAssetId(19);

/// Identifies the `BIMU1` beam bank.
pub(super) const BIMU1: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `BIMU2` beam bank.
pub(super) const BIMU2: SpriteAssetId = SpriteAssetId(1);

/// Identifies the `JO_C04` spark bank.
pub(super) const SPARK: SpriteAssetId = SpriteAssetId(2);

/// Selects the `JO_C04` palette row: packed word `0x7d07 >> 6 = 500` minus the `seffect3` palette origin 480.
pub(super) const SPARK_PALETTE: u8 = 20;

/// Defines a source mesh's draw count: it retires after drawing age 54.
const SOURCE_DRAWS: i32 = 55;

/// Defines a beam's draw count: it retires after drawing age 48.
const BEAM_DRAWS: u32 = 49;

/// Defines the finish age that starts the beams.
const BEAM_AGE: u32 = 6;

/// Defines the finish age that reveals the first recipient.
const REVEAL_AGE: u32 = 55;

/// Defines the finish age after the owner's last age 60.
const END_AGE: u32 = 61;

/// Holds CLUB2's saved points and live beams.
#[derive(Clone)]
pub(super) struct Club2 {
    /// Native first recipient point `T`, saved on finish age 0.
    target: IVec3,
    /// Native source point `S`, saved on finish age 0.
    source: IVec3,
    /// Native reach `R`, saved on finish age 0; at least 3.
    reach: i32,
    /// Beams with their native end point, bank and Q12 length scale.
    beams: Vec<(IVec3, SpriteAssetId, i32)>,
}

impl Club2 {
    /// Supplies the state before finish age 0.
    pub(super) const START: Self = Self {
        target: IVec3::ZERO,
        source: IVec3::ZERO,
        reach: 3,
        beams: Vec::new(),
    };

    /// Starts the operations of finish age `age` and reports whether the finish has ended.
    ///
    /// `now` is the owner age; delayed clips go to `pending` with their owner start ages.
    pub(super) fn tick(
        &mut self,
        context: &mut EffectContext,
        age: u32,
        now: u32,
        pending: &mut Timeline,
    ) -> Result<bool> {
        let mut operations = Vec::new();
        if age == 0 {
            let recipient = context
                .recipient_points
                .first()
                .cloned()
                .flatten()
                .context("club2 needs the first recipient's attachment")?;
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(10).cloned().flatten())
                .context("club2 needs the acting actor's attachment 10")?;
            self.target = native(recipient.position);
            // The extent converts from Bevy units to native units.
            self.reach = ((recipient.extent / BATTLE_SCALE) as i32 + 0x2a0).clamp(3, 0x76c);
            self.source = native(source) - IVec3::new(0, 0x1f8, 0);
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x1d9,
                EffectAnchor::frame(WORLD, world(self.target)).unshifted(),
            )));
            operations.extend(self.source_meshes(&mut context.random, now, pending));
        }
        if age == BEAM_AGE {
            for bank in [BIMU1, BIMU2] {
                for _ in 0..5 {
                    let end = self.target
                        + IVec3::new(
                            context.random.random_range(-self.reach..self.reach),
                            0,
                            context.random.random_range(-self.reach..self.reach),
                        );
                    let end = IVec3::new(end.x, 0, end.z);
                    let length = (end - self.source).as_vec3().length().floor() as i32;
                    self.beams
                        .push((end, bank, Q12::ratio(length, 1920).0.min(0x7fff)));
                }
            }
        }
        let beam_age = age.checked_sub(BEAM_AGE).filter(|age| *age < BEAM_DRAWS);
        if let (Some(beam_age), Some(camera)) = (beam_age, context.camera.as_ref()) {
            for (end, bank, length) in &self.beams {
                operations.extend(self.beam(end, bank, *length, beam_age, camera.eye));
            }
        }
        if (10..=49).contains(&age) {
            let half = self.reach >> 1;
            let offset = IVec3::new(
                context.random.random_range(0..self.reach) - half,
                context.random.random_range(0..self.reach) - half,
                context.random.random_range(0..self.reach) - half,
            );
            let scale = Q12(context.random.random_range(0..3584) + 2560).mul(3200);
            operations.push(spark(self.target + offset, scale));
        }
        if (15..=39).contains(&age) && age % 2 == 1 {
            let (stone, burst) = self.stone(&mut context.random);
            operations.push(stone);
            pending.at(now + burst.0, Some(0), burst.1);
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(age >= END_AGE)
    }

    /// Builds the `ELEC1` and `KUEISA` clips and schedules the per-age `SOTO` clips.
    fn source_meshes(
        &self,
        random: &mut SmallRng,
        now: u32,
        pending: &mut Timeline,
    ) -> Vec<EffectOperation> {
        let elec_rate = IVec2::new(random.random_range(64..136), random.random_range(44..102));
        let soto_rate = IVec2::new(-random.random_range(24..54), random.random_range(12..32));
        let kueisa_rate = IVec2::new(-random.random_range(36..76), random.random_range(22..54));
        let mut elec = Vec::new();
        let mut kueisa = Vec::new();
        let mut elec_angle = IVec2::ZERO;
        let mut soto_angle = IVec2::new(0xe0, -100);
        let mut kueisa_angle = IVec2::new(18, 36);
        for age in 0..SOURCE_DRAWS {
            let phase = age % 6;
            let control = if phase < 3 {
                phase * 42
            } else {
                128 - (phase - 3) * 42
            };
            elec.push(MeshSample {
                display_mix: color::keep(color::modulation(control)),
                ..self.pose(IVec3::new(elec_angle.x, 0, elec_angle.y), 1462)
            });
            let control = match age {
                0..8 => 24 * age,
                8..46 => 192,
                _ => 192 - 24 * (age - 46),
            };
            let soto = MeshSample {
                display_mix: color::keep(color::modulation(control)),
                ..self.pose(IVec3::new(soto_angle.x, 0, soto_angle.y), 1376)
            };
            pending.at(
                now + age as u32,
                Some(0),
                super::world_clip(MeshAssetId(SOTO + (age % 10) as usize), vec![soto]),
            );
            let control = match age {
                0..8 => 0x1000 - 0x200 * age,
                8..46 => 0,
                _ => 0x200 * (age - 46),
            };
            kueisa.push(MeshSample {
                display_mix: inverse_mix(control),
                ..self.pose(IVec3::new(kueisa_angle.x, kueisa_angle.y, 0), 1339)
            });
            elec_angle = (elec_angle + elec_rate).map(word);
            soto_angle = (soto_angle + soto_rate).map(word);
            kueisa_angle = (kueisa_angle + kueisa_rate).map(word);
        }
        vec![
            super::world_clip(ELEC, elec),
            super::world_clip(KUEISA, kueisa),
        ]
    }

    /// Builds a source mesh sample at `S` with native Euler `angles` and Q12 `scale`.
    fn pose(&self, angles: IVec3, scale: i32) -> MeshSample {
        MeshSample {
            transform: Transform {
                translation: world(self.source),
                rotation: euler_xyz(angles),
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            ..MeshSample::IDENTITY
        }
    }

    /// Builds a beam's quad for beam age `age` toward native `end`, facing the Bevy camera `eye`.
    ///
    /// Returns nothing when the beam or the camera direction is degenerate.
    fn beam(
        &self,
        end: &IVec3,
        bank: &SpriteAssetId,
        length: i32,
        age: u32,
        eye: Vec3,
    ) -> Option<EffectOperation> {
        // The camera direction is horizontal from the midpoint of S and T in native axes.
        let eye = native(eye);
        let middle = (self.source + self.target) >> IVec3::splat(1);
        let facing =
            Vec3::new((eye.x - middle.x) as f32, 0.0, (eye.z - middle.z) as f32).try_normalize()?;
        let direction = (*end - self.source).as_vec3().try_normalize()?;
        // Native rotation: turn local -Z onto the camera direction, then local +Y onto the beam.
        let turn = Quat::from_rotation_arc(Vec3::NEG_Z, facing);
        let tilt = Quat::from_rotation_arc(Vec3::Y, direction);
        let rotation = from_native_matrix(&Mat3::from_quat(tilt * turn));
        let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
        let group = if *bank == BIMU1 {
            if age < 12 {
                age
            } else {
                12 + (age - 12) % 4
            }
        } else if age < 4 {
            age
        } else {
            4 + (age - 4) % 4
        };
        let gray = color::modulation(if age < 36 {
            128
        } else {
            128 - 10 * (age as i32 - 36)
        });
        Some(EffectOperation::Sprite(SpriteRecipe {
            assets: SpriteChoice::Fixed(*bank),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group as usize),
                ticks: 1,
            },
            anchor: EffectAnchor::frame(WORLD, world(self.source)).unshifted(),
            // Native Q12 axes 0x2000 and L along the beam.
            scale: SpriteScale::Fixed {
                scale: Vec2::new(2.0, Q12(length).to_f32()),
            },
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                angles: VectorSpread::Fixed {
                    value: Vec3::new(pitch, yaw, roll),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            color: SpriteColor::gray(gray),
            ..SpriteRecipe::DEFAULT
        }))
    }

    /// Builds a stone clip and its burst clip with the burst's delay in ages.
    fn stone(&self, random: &mut SmallRng) -> (EffectOperation, (u32, EffectOperation)) {
        let steps = (random.random_range(0..4) & 3) + 12;
        let third = self.reach / 3;
        let end = IVec3::new(
            self.target.x + random.random_range(0..4 * third) - 2 * third,
            0,
            self.target.z + random.random_range(0..4 * third) - 2 * third,
        );
        let mesh = MeshAssetId(ISI + random.random_range(0..6));
        let rate_x = random.random_range(48..144);
        let rate = IVec2::new(rate_x, rate_x >> 1);
        let mut scale = word(((random.random_range(0..3584) + 2560) * 1764) >> 13);
        let mut growth = scale / steps;
        let mut velocity = (end - self.source) / steps;
        let mut position = self.source;
        let mut angle = IVec2::ZERO;
        let mut samples = Vec::new();
        let mut age = 0;
        loop {
            samples.push(MeshSample {
                transform: Transform {
                    translation: world(position),
                    rotation: euler_xyz(IVec3::new(angle.x, 0, angle.y)),
                    scale: Vec3::splat(Q12(scale.max(1)).to_f32()),
                },
                ..MeshSample::IDENTITY
            });
            if age >= steps + 4 || position.y > -121 {
                break;
            }
            position = (position + velocity).map(word);
            velocity = (velocity - (velocity >> IVec3::splat(6))).map(word);
            angle = (angle + rate).map(word);
            scale = word(scale + growth);
            growth = word(growth + (growth >> 6));
            age += 1;
        }
        let draws = samples.len() as u32;
        let burst = burst(
            IVec3::new(position.x, 0, position.z),
            scale,
            random.random_range(0..512),
        );
        (super::world_clip(mesh, samples), (draws, burst))
    }
}

/// Builds a burst at native `point` from the stone's Q12 `scale` and the random width `extra`.
fn burst(point: IVec3, scale: i32, extra: i32) -> EffectOperation {
    let mut width = scale + 256 + extra;
    let mut height = 2 * scale;
    let samples = (0..11)
        .map(|age| {
            let sample = MeshSample {
                transform: Transform {
                    translation: world(point),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(width as f32, height as f32, width as f32).max(Vec3::ONE)
                        / 4096.0,
                },
                display_mix: color::keep(color::modulation(128 - 12 * age)),
                ..MeshSample::IDENTITY
            };
            width = word(width + (width >> 3));
            height = word(height - (height >> 3));
            sample
        })
        .collect();
    super::world_clip(BAKU, samples)
}

/// Builds a spark at native `point` with Q12 `scale`.
fn spark(point: IVec3, scale: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native camera-ray offset -(scale >> 4) converts to world units at 0.01.
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 4) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world(point))
            },
            assets: SpriteChoice::Fixed(SPARK),
            palettes: SpriteChoice::Fixed(SPARK_PALETTE),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
