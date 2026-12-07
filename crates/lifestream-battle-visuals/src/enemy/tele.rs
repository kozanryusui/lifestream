//! Defines TELE's tail laser: a beam that sweeps across the recipients and bursts where it hits.
//!
//! Tail Laser, Lapis Laser and Wide Grazer play [`TELE`](crate::enemy::tele::TELE). [`Tele`] runs a
//! mask-wide owner. A sweep point moves across the recipients' center; a
//! laser beam follows it from the acting enemy, and each recipient that the
//! sweep reaches starts its own impact.
//!
//! # Owner timeline
//!
//! | Owner age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x173` and darkens the arena: stage fade `0xc00` over 10 ticks. |
//! | 0..=14 | Runs a sweep step: beam, fragment and dust, and the recipient test. |
//! | 1..=15 | Starts the `KEMU1` dust of the previous sweep step. |
//! | 44 | Returns the stage fade to zero over 10 ticks and reveals recipients that the sweep missed. |
//!
//! The owner returns after age 44 and after its last impact ends.
//!
//! # Sweep
//!
//! With `C` the recipients' center at native Y 0, sweep step `k` moves the
//! sweep point from `P(k) = C + (0x1000 - 0x222 k, 0, 0)` to `P(k + 1)`. Each
//! step:
//!
//! - Draws `KOU1` group `k % 2` at Q12 scale `0x3000` and the `TAMA` mesh at
//!   Q12 scale `0x1000`, both facing the camera at the acting actor's
//!   attachment 15 (`A`). The mesh's control `0x80` darkens it by `8 / 255`.
//! - Starts a `REZA` beam for 4 ticks at `A` in the direction basis of
//!   `P(k) - A` times native Euler X `-0x400`, with Q12 scale
//!   `(0x1000, trunc(|P(k) - A| * 0x1000 / 2600), 0x1000)`. Its control
//!   `0x400 * a` darkens it by `64 a / 255`.
//! - On even steps, starts a `HAHEN` fragment at `P(k + 1)`.
//! - Starts `KEMU1` dust at `P(k + 1)` plus native X and Z offsets in
//!   `[-100, 99]`, one tick later.
//! - Starts an impact at each remaining recipient whose attachment 0 lies
//!   less than 600 native units from `P(k + 1)` in X, and plays sound
//!   `0x176`.
//!
//! A fragment holds a random `HAHEN` group in `4..20` at Q12 scale `0x2000`
//! for 15 ticks. It starts with velocity `(cos r * 100 >> 12,
//! -100 - random(200), sin r * 100 >> 12)` for a random angle `r`. It draws,
//! then moves; a position below native Y 0 returns to 0 with the Y velocity
//! reversed, and the Y velocity grows by 20. Its roll grows by `0x200` per
//! tick. Its gray is 128 through age 7 and `16 * (15 - a)` after.
//!
//! # Impact timeline
//!
//! With `T` the recipient's attachment 0 when the sweep reaches it:
//!
//! | Impact age | Operations |
//! | --- | --- |
//! | 0, 4, 8 | Starts a `BAKU11` mesh for 30 ticks on the ground, `radius` native units from `T` at heading `0x555 * age / 4`. |
//! | 0..=5 | Starts two `KEMU11` puffs for 24 ticks at `T` plus X and Z offsets in `[-800, 799]`, native Y in `[-499, 0]`. |
//! | 1 | Starts twelve `HIBANA` sheets on the ground below `T`. |
//! | 20 | Reveals the recipient's result. |
//! | 20..=30 | Starts a random `ELEC1`/`ELEC2` and a random `HIT11`/`HIT12` sprite each tick near `T`. |
//!
//! The `radius` is the recipient's model distance. The `BAKU11` mesh has Q12
//! scale `0x2000 + (sin(34 a) * 0x2000 >> 12)` in X and Z and `0x2000` in Y.
//! Its control `cos(34 a) * 128 >> 12` doubles below 128 and selects 255
//! above, which darkens it by `1 - byte / 255`.
//!
//! A `HIBANA` sheet `i` turns by native Euler `(0, 256 i, b + 0x400)` in camera
//! axes for a random `b` in `[-1023, 0]`, at Q12 scale `0x6000`. It draws group
//! 0, then moves by `(160 cos b, 160 sin b, 0) >> 12` turned by Euler Y `256 i`,
//! for 8 ticks. Its gray is `128 - 16 a`.
//!
//! A `KEMU11` puff draws groups 0..=7, then holds group 7, at Q12 scale
//! `0x2000 + 192 a` and gray `96 - 4 a`. The `ELEC` and `HIT` sprites draw at
//! `T` plus X and Z offsets in `[-600, 599]` and Y offsets in `[-699, -200]`.
//! They and the `KEMU1` dust play their groups once at Q12 scale `0x2000`.
//!
//! # Palettes
//!
//! Sprite rows are the packed palette `>> 6` minus 480 on the `tail02`,
//! `tail03` and stage `seffect1` pages.
//!
//! # Packed color
//!
//! The sweep and the beam set a black [packed color](crate#packed-color) before
//! they draw, so a `BAKU11` mesh darkens by its control byte.
//!
//! # Differences
//!
//! - The impact and dust sprites are children of the actor pool, which runs
//!   them from the next tick; the definition starts them one tick later.
//! - A recipient whose X never comes within 600 units of the sweep does not
//!   receive its result in the original, which stalls the action. Lifestream
//!   reveals it on owner age 44 (softlock).
//! - The fragment's first roll comes from an uninitialized word; the
//!   definition starts it at zero (uninitialized values).
//! - The original keeps the attacker point and the recipient mask in shared
//!   words, so a later cast redirects an earlier beam (shared-state side
//!   effects between casts).

use crate::native::{native, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, RadialSample, SoundRecipe, SpriteAngle, SpriteAssetId,
        SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteSample, SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use super::super::{direction_basis, sprite_euler};
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const START_SOUND: u16 = 0x173;
const IMPACT_SOUND: u16 = 0x176;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares TELE's meshes, sprite banks and dispatch entry.
pub(crate) static TELE: EffectScript = EffectScript {
    name: "tele",
    assets: &[
        mesh(BAKU11, "ff7/data/battle/special/tele/baku11.rsd"),
        // The bundle names `TAMA`, `REZA`, `TAIL02` and `TAIL03`, which only the battle root holds.
        mesh(TAMA, "ff7/data/battle/tama.rsd"),
        mesh(REZA, "ff7/data/battle/reza.rsd"),
        bank(
            KOU,
            "ff7/data/battle/special/tele/kou1.s",
            TAIL02,
            10,
            SpriteFrames::Range { start: 0, end: 2 },
        ),
        bank(
            HAHEN,
            "ff7/data/battle/special/tele/hahen.s",
            TAIL02,
            1,
            SpriteFrames::Range { start: 0, end: 20 },
        ),
        bank(
            HIT11,
            "ff7/data/battle/special/tele/hit11.s",
            TAIL02,
            3,
            SpriteFrames::Range { start: 0, end: 8 },
        ),
        bank(
            HIT12,
            "ff7/data/battle/special/tele/hit12.s",
            TAIL02,
            3,
            SpriteFrames::Range { start: 0, end: 8 },
        ),
        bank(
            ELEC1,
            "ff7/data/battle/special/tele/elec1.s",
            TAIL03,
            5,
            SpriteFrames::Range { start: 0, end: 8 },
        ),
        bank(
            ELEC2,
            "ff7/data/battle/special/tele/elec2.s",
            TAIL03,
            5,
            SpriteFrames::Range { start: 0, end: 8 },
        ),
        // `KEMU1` has no texture of its own and samples the stage page `seffect1`.
        bank(
            DUST,
            "ff7/data/battle/special/tele/kemu1.s",
            "ff7/data/battle/seffect1.tex",
            7,
            SpriteFrames::Range { start: 0, end: 8 },
        ),
        bank(
            HIBANA,
            "ff7/data/battle/special/tele/hibana.s",
            TAIL02,
            4,
            SpriteFrames::Range { start: 0, end: 1 },
        ),
        // Groups 0..=7 play once and group 7 holds for the rest of the 24 ticks.
        bank(
            PUFF,
            "ff7/data/battle/special/tele/kemu11.s",
            TAIL03,
            7,
            SpriteFrames::Indices(&[
                0, 1, 2, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
            ]),
        ),
    ],
    entries: &EffectScriptEntry::start(&OWNER),
};

/// Starts the owner with no reached recipients.
static OWNER: Tele = Tele {
    source: IVec3::ZERO,
    center: IVec3::ZERO,
    reached: Vec::new(),
};

/// Names the `TAIL02` page.
const TAIL02: &str = "ff7/data/battle/tail02.tex";
/// Names the `TAIL03` page.
const TAIL03: &str = "ff7/data/battle/tail03.tex";

/// Declares a mesh with the native descriptor multiplier 25.
const fn mesh(asset: MeshAssetId, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank with its texture, palette row and groups.
const fn bank(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    palette: u8,
    frames: SpriteFrames,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            frames,
            EffectBlend::Additive,
        )
    })
}

/// Identifies the `BAKU11` mesh.
const BAKU11: MeshAssetId = MeshAssetId(0);
/// Identifies the `TAMA` mesh.
const TAMA: MeshAssetId = MeshAssetId(1);
/// Identifies the `REZA` beam mesh.
const REZA: MeshAssetId = MeshAssetId(2);
/// Identifies the `KOU1` bank.
const KOU: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HAHEN` fragment bank.
const HAHEN: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HIT11` bank.
const HIT11: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `HIT12` bank.
const HIT12: SpriteAssetId = SpriteAssetId(3);
/// Identifies the `ELEC1` bank.
const ELEC1: SpriteAssetId = SpriteAssetId(4);
/// Identifies the `ELEC2` bank.
const ELEC2: SpriteAssetId = SpriteAssetId(5);
/// Identifies the `KEMU1` dust bank.
const DUST: SpriteAssetId = SpriteAssetId(6);
/// Identifies the `HIBANA` sheet bank.
const HIBANA: SpriteAssetId = SpriteAssetId(7);
/// Identifies the `KEMU11` puff bank.
const PUFF: SpriteAssetId = SpriteAssetId(8);

/// Lists the palette rows of the banks in identity order.
const PALETTES: [u8; 9] = [10, 1, 3, 3, 5, 5, 7, 4, 7];

/// Defines the number of sweep steps.
const SWEEP_TICKS: u32 = 15;

/// Defines the native sweep step along X.
const SWEEP_STEP: i32 = -0x222;

/// Defines the owner age that returns the stage fade and reveals missed recipients.
const END_AGE: u32 = 44;

/// Defines the impact duration in battle frames.
const IMPACT_TICKS: u32 = 30;

/// Plays the sweeping tail laser.
///
/// Action bindings must supply the acting actor's attachment 15 and each
/// recipient's attachment 0.
#[derive(Clone)]
struct Tele {
    /// Native attachment 15 of the acting actor, captured on age 0.
    source: IVec3,
    /// Native recipients' center at Y 0, captured on age 0.
    center: IVec3,
    /// Recipient index and owner age of each reached recipient.
    reached: Vec<(usize, u32)>,
}

impl EffectBehavior for Tele {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut root = Vec::new();
        if age == 0 {
            self.source = native(
                context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments[15])
                    .context("tele requires the acting actor's attachment 15")?,
            );
            self.center = native(context.origin) * IVec3::new(1, 0, 1);
            root.push(EffectOperation::sound(SoundRecipe::center(START_SOUND)));
            root.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0xc00, 10, END_AGE, 10, RampTop::Peak).weights(END_AGE + 11),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
            root.extend(source_visuals());
        }
        if age < SWEEP_TICKS {
            let step = age as i32;
            let from = self.sweep(step);
            let to = self.sweep(step + 1);
            root.push(self.beam(&from)?);
            if step % 2 == 0 {
                root.push(fragment(context, &(to - self.center)));
            }
            for recipient in 0..context.recipients {
                if self
                    .reached
                    .iter()
                    .any(|(reached, _)| *reached == recipient)
                {
                    continue;
                }
                let Some(point) = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .and_then(|point| point.attachments[0])
                else {
                    continue;
                };
                let point = native(point);
                if (point.x - to.x).abs() < 600 {
                    self.reached.push((recipient, age));
                    root.push(EffectOperation::sound(SoundRecipe::center(IMPACT_SOUND)));
                }
            }
        }
        if (1..=SWEEP_TICKS).contains(&age) {
            let offset = self.sweep(age as i32) - self.center;
            // The dust runs in the actor callback pool and does not hold the action.
            root.push(EffectOperation::detached(sprite(
                DUST,
                EffectAnchor::INVOCATION.ground(),
                world(offset),
                Vec3::new(1.0, 0.0, 1.0) * BATTLE_SCALE,
                Vec3::new(-100.0, 0.0, -99.0),
                Vec3::new(99.0, 0.0, 100.0),
            )));
        }
        if age == END_AGE {
            for recipient in 0..context.recipients {
                if !self
                    .reached
                    .iter()
                    .any(|(reached, _)| *reached == recipient)
                {
                    context
                        .branch(Some(recipient), 0)
                        .start(EffectOperation::RevealRecipient)?;
                }
            }
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(root)?;
        for (recipient, start) in self.reached.clone() {
            let Some(impact) = age.checked_sub(start) else {
                continue;
            };
            let operations = impact_operations(context, recipient, impact)?;
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        let impacts_done = self
            .reached
            .iter()
            .all(|(_, start)| age >= start + IMPACT_TICKS);
        Ok(Flow::until(age >= END_AGE && impacts_done))
    }
}

impl Tele {
    /// Returns the native sweep point before step `step`.
    fn sweep(&self, step: i32) -> IVec3 {
        wrap(self.center + IVec3::new(0x1000 + SWEEP_STEP * step, 0, 0))
    }

    /// Builds the beam from the acting actor toward the native sweep point `end`.
    fn beam(&self, end: &IVec3) -> Result<EffectOperation> {
        let difference = *end - self.source;
        let basis = direction_basis(difference.as_vec3())
            .context("tele requires a non-vertical beam direction")?;
        let length = difference.as_vec3().length().floor() as i32;
        let reach = Q12::ratio(length, 2600).to_f32();
        let samples: Vec<MeshSample> = (0..4)
            .map(|age: i32| MeshSample {
                transform: Transform {
                    rotation: from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::new(1.0, reach, 1.0),
                    ..Transform::IDENTITY
                },
                // Control `0x400 * age` gives the color byte `255 - 64 * age`.
                display_mix: color::keep(color::inverse_level(0x400 * age)),
                ..MeshSample::IDENTITY
            })
            .collect();
        Ok(EffectOperation::Mesh(MeshRecipe {
            anchor: EffectAnchor::source(PointSelection::Attachment(15)),
            mesh: REZA,
            animation: MeshAnimation::Samples(samples.into()),
            ..MeshRecipe::DEFAULT
        }))
    }
}

/// Builds the `KOU1` sprite and the `TAMA` mesh at the acting actor for the sweep's lifetime.
fn source_visuals() -> [EffectOperation; 2] {
    let anchor = EffectAnchor::source(PointSelection::Attachment(15)).unshifted();
    [
        EffectOperation::Sprite(SpriteRecipe {
            anchor: anchor.clone(),
            assets: SpriteChoice::Fixed(KOU),
            palettes: SpriteChoice::Fixed(PALETTES[0]),
            playback: SpritePlayback::Cycle {
                ticks: SWEEP_TICKS as u16,
            },
            // Native Q12 scale 0x3000 is 3.0.
            scale: SpriteScale::uniform(3.0),
            ..SpriteRecipe::DEFAULT
        }),
        EffectOperation::Mesh(MeshRecipe {
            anchor,
            mesh: TAMA,
            motion: Some(MeshMotion::Camera),
            // Control 0x80 gives the color byte `255 - (0x80 >> 4) = 247`.
            animation: MeshAnimation::Samples(
                (0..SWEEP_TICKS)
                    .map(|_| MeshSample {
                        display_mix: color::keep(color::inverse_level(0x80)),
                        ..MeshSample::IDENTITY
                    })
                    .collect(),
            ),
            ..MeshRecipe::DEFAULT
        }),
    ]
}

/// Builds a bouncing fragment at the native offset `start` from the recipients' center.
fn fragment(context: &mut EffectContext, start: &IVec3) -> EffectOperation {
    let angle = context.random.random_range(0..0x1000);
    let mut velocity = IVec3::new(
        TRIG.cos(Angle(angle)).mul(100),
        -100 - context.random.random_range(0..200),
        TRIG.sin(Angle(angle)).mul(100),
    );
    let group = context.random.random_range(4..20);
    let mut position = IVec3::ZERO;
    let mut path = Vec::with_capacity(15);
    let mut samples = Vec::with_capacity(15);
    let mut colors = Vec::with_capacity(15);
    for age in 0..15_i32 {
        path.push(world(position));
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            // Native roll grows by 0x200 per tick; native screen Y points down, so the Bevy roll is negated.
            roll: -Angle(0x200 * age).radians(),
            radial: RadialSample::Offset { distance: 0.0 },
        });
        let gray = color::modulation(16 * if age < 7 { 8 } else { 15 - age });
        colors.push(Vec4::new(gray, gray, gray, 1.0));
        position = wrap(position + velocity);
        if start.y + position.y > 0 {
            position.y = -start.y;
            velocity.y = -velocity.y;
        }
        velocity.y += 20;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::INVOCATION.ground(),
            assets: SpriteChoice::Fixed(HAHEN),
            palettes: SpriteChoice::Fixed(PALETTES[1]),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 15,
            },
            color: SpriteColor::Track(colors.into()),
            // Native Q12 scale 0x2000 is 2.0 for groups above 3.
            scale: SpriteScale::uniform(2.0),
            track: Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(*start),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a sprite of `asset` that plays its groups once at Q12 scale `0x2000`.
///
/// It starts at `anchor` plus `offset` in Bevy world units plus a native
/// offset in `[min, max]` per axis, given in Bevy axes and converted by `scale`.
fn sprite(
    asset: SpriteAssetId,
    anchor: EffectAnchor,
    offset: Vec3,
    scale: Vec3,
    min: Vec3,
    max: Vec3,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            palettes: SpriteChoice::Fixed(PALETTES[asset.0]),
            assets: SpriteChoice::Fixed(asset),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: offset + min * scale,
                max: offset + max * scale,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the operations of impact age `age` at the recipient.
fn impact_operations(
    context: &mut EffectContext,
    recipient: usize,
    age: u32,
) -> Result<Vec<EffectOperation>> {
    let ground = EffectAnchor::recipient(PointSelection::Attachment(0)).ground();
    let mut operations = Vec::new();
    if age < 12 && age.is_multiple_of(4) {
        let radius = context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .map(|point| (point.extent / BATTLE_SCALE) as i32)
            .context("tele requires the recipient's model distance")?;
        let heading = (age as i32 >> 2) * 0x555;
        let offset = IVec3::new(
            TRIG.sin(Angle(heading)).mul(radius),
            0,
            TRIG.cos(Angle(heading)).mul(radius),
        );
        operations.push(baku11(ground.clone(), world(offset)));
    }
    if age < 6 {
        for _ in 0..2 {
            let offset = IVec3::new(
                context.random.random_range(-800..800),
                -context.random.random_range(0..500),
                context.random.random_range(-800..800),
            );
            operations.push(puff(ground.clone(), world(offset)));
        }
    }
    if age == 1 {
        for sheet in 0..12 {
            operations.push(hibana(context, ground.clone(), sheet));
        }
    }
    if age == 20 {
        operations.push(EffectOperation::RevealRecipient);
    }
    if (20..=IMPACT_TICKS).contains(&age) {
        let anchor = EffectAnchor::recipient(PointSelection::Attachment(0));
        // Native Y offsets [-699, -200] become Bevy [2.00, 6.99] at 0.01.
        let scale = Vec3::splat(BATTLE_SCALE);
        let min = Vec3::new(-600.0, 200.0, -599.0);
        let max = Vec3::new(599.0, 699.0, 600.0);
        let elec = if context.random.random_bool(0.5) {
            ELEC1
        } else {
            ELEC2
        };
        let hit = if context.random.random_bool(0.5) {
            HIT11
        } else {
            HIT12
        };
        // The impact sprites run in the actor callback pool and do not hold the action.
        operations.push(EffectOperation::detached(sprite(
            elec,
            anchor.clone(),
            Vec3::ZERO,
            scale,
            min,
            max,
        )));
        operations.push(EffectOperation::detached(sprite(
            hit,
            anchor,
            Vec3::ZERO,
            scale,
            min,
            max,
        )));
    }
    Ok(operations)
}

/// Builds a `BAKU11` mesh on the ground at the Bevy offset `offset` from `anchor`.
fn baku11(anchor: EffectAnchor, offset: Vec3) -> EffectOperation {
    let samples: Vec<MeshSample> = (0..IMPACT_TICKS as i32)
        .map(|age| {
            let width = Q12(0x2000 + TRIG.sin(Angle(age * 34)).mul(0x2000)).to_f32();
            // Ages below 30 keep 34 * age below 0x400, so the control stays in 0..=128.
            let control = TRIG.cos(Angle(age * 34)).mul(0x80);
            MeshSample {
                transform: Transform {
                    translation: offset,
                    scale: Vec3::new(width, 2.0, width),
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor,
        mesh: BAKU11,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a `KEMU11` puff at the Bevy offset `offset` from `anchor`.
fn puff(anchor: EffectAnchor, offset: Vec3) -> EffectOperation {
    let samples: Vec<SpriteSample> = (0..24)
        .map(|age: i32| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat((0x2000 + 192 * age) as f32 / 0x2000 as f32),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    let colors: Vec<Vec4> = (0..24)
        .map(|age: i32| {
            let gray = color::modulation(96 - 4 * age);
            Vec4::new(gray, gray, gray, 1.0)
        })
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            assets: SpriteChoice::Fixed(PUFF),
            palettes: SpriteChoice::Fixed(PALETTES[PUFF.0]),
            color: SpriteColor::Track(colors.into()),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            track: Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds `HIBANA` sheet `index` on the ground at `anchor`.
///
/// The original runs it in the actor callback pool, so it does not hold the action.
fn hibana(context: &mut EffectContext, anchor: EffectAnchor, index: i32) -> EffectOperation {
    let bend = -context.random.random_range(0..0x400);
    let yaw = index << 8;
    // Local (160 cos b, 160 sin b, 0) >> 12 turned by Euler Y: (x cos y, v, -x sin y).
    let local = IVec2::new(
        TRIG.cos(Angle(bend)).mul(160),
        TRIG.sin(Angle(bend)).mul(160),
    );
    let velocity = IVec3::new(
        TRIG.cos(Angle(yaw)).mul(local.x),
        local.y,
        TRIG.sin(Angle(yaw)).mul(-local.x),
    );
    let colors: Vec<Vec4> = (0..8)
        .map(|age: i32| {
            let gray = color::modulation(128 - 16 * age);
            Vec4::new(gray, gray, gray, 1.0)
        })
        .collect();
    EffectOperation::detached(EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            assets: SpriteChoice::Fixed(HIBANA),
            palettes: SpriteChoice::Fixed(PALETTES[HIBANA.0]),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 8,
            },
            color: SpriteColor::Track(colors.into()),
            // Native Q12 scale 0x6000 is 6.0.
            scale: SpriteScale::uniform(6.0),
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::View,
                angles: VectorSpread::Fixed {
                    value: sprite_euler(Vec3::new(0.0, yaw as f32, (bend + 0x400) as f32)),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(
            (0..8).map(|age| world(velocity * age)).collect(),
        ),
        ..ParticleRecipe::DEFAULT
    }))
}
