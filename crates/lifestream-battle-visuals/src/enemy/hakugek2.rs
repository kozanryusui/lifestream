//! Defines HAKUGEK2, a launch blast at the acting enemy and a ground impact at each recipient.
//!
//! Seed Bullet and Throw play [`HAKUGEK2`](crate::enemy::hakugek2::HAKUGEK2) (enemy effect `0x59`);
//! item `0x36` (S-mine) plays the same tree. [`Hakugek`] runs a branch for each result recipient,
//! starting four ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x14` at the source and the `DOKKAN` blast at attacker selector 8. |
//! | 20 | Starts the ground impact meshes, five rising `IMP` sheets and 24 fragments at the recipient's ground point; plays sound `0xfa`. |
//! | 35 | Reveals the recipient's result. |
//! | 45 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Parts
//!
//! - Blast: `DOKKAN` plays its eight groups once at Q12 scale `0x3000` as a
//!   world sheet turned by native Euler `(0, h + 0x400, -0x200)`, where
//!   `h = atan2(dx, dz)` is the source-to-recipient heading in `0x1000` per turn.
//! - Ground impact (20 ticks, age `a`): native Euler `(0, 64 * a, 0)` on the
//!   ground below the recipient point.
//!
//!   | Mesh | Uniform Q12 scale | Kept color of 255 |
//!   | --- | --- | --- |
//!   | `BOM` | `0x600 + 240 * a` | `2 * (128 - 6 * a)` |
//!   | `WAKKA` | `0x800 + 320 * a` | `2 * (128 - 6 * a)`, 255 at age 0 |
//!   | `COVER` | `0x600 + 240 * a` | `255 - ((0xc00 + 48 * a) >> 4)` |
//!   | `IMPACT` | `0x600 + 240 * a` | `255 - (96 * a >> 4)` |
//!
//! - `IMP` sheets (20 ticks): sheet `i` in `0..5` starts at native height
//!   `-(4 - i) * 80`, rises by `(4 - i) * 10` per tick, starts at Q12 X/Z scale
//!   `[0x600, 0xa00, 0xd00, 0xf00, 0x1000][i]` that grows by `0x200` per tick
//!   at Y scale `0x1000`, turns from a random yaw by `0x80` per tick and keeps
//!   `255 - (200 * a >> 4)` of 255 of its colors.
//! - Fragments (20 ticks): native X/Z offsets in `[-200, 199]` at ground
//!   height. The velocity `(0, -300 + 2 * (n % 50) - 50, 0)` turns by random
//!   native X/Z angles in `[-400, 399]`; Y velocity gains 20 per tick with no
//!   ground contact. Selector `r` in `0..9` selects `BALL` group `r % 3` for
//!   `r < 6`, else `KAKERA` group `r % 3`, at Q12 scale `0x2000`. Gray 128
//!   holds through age 11, then falls by 16 per tick; the roll turns by
//!   `0x200` per tick.
//!
//! # Packed color
//!
//! No worker of this effect sets a [packed color](crate#packed-color), so the
//! `HAKUGEK2` meshes mix toward black.
//!
//! # Differences
//!
//! - The fragments' first roll is the callback slot's previous value; it is
//!   random here.

use crate::native::world_vec;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAngle,
        SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback,
        SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use crate::sprite_euler;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares a HAKUGEK2 mesh with the native descriptor multiplier 25.
pub(super) const fn mesh(asset: usize, descriptor: &'static str, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        cull,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
pub(super) const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares HAKUGEK2's meshes, sprite banks and its dispatch entry.
pub(crate) static HAKUGEK2: EffectScript = EffectScript {
    name: "hakugek2",
    assets: &[
        mesh(0, "ff7/data/battle/special/hakugek2/bom.rsd", true),
        mesh(1, "ff7/data/battle/special/hakugek2/cover.rsd", true),
        mesh(2, "ff7/data/battle/special/hakugek2/wakka.rsd", true),
        mesh(3, "ff7/data/battle/special/hakugek2/imp.rsd", true),
        mesh(4, "ff7/data/battle/special/hakugek2/impact.rsd", true),
        // Packed palette rows 483, 482 and 481 on textures with palette origin 481 give rows 2, 1 and 0.
        sprite(
            &KAKERA,
            "ff7/data/battle/special/hakugek2/kakera.s",
            FRAGMENT_TEXTURE,
            3,
            KAKERA_PALETTE,
        ),
        sprite(
            &BALL,
            "ff7/data/battle/special/hakugek2/ball.s",
            FRAGMENT_TEXTURE,
            3,
            BALL_PALETTE,
        ),
        sprite(
            &DOKKAN,
            "ff7/data/battle/special/hakugek2/dokkan.s",
            "ff7/data/battle/special/hakugek2/geki00.tex",
            8,
            DOKKAN_PALETTE,
        ),
    ],
    entries: &EffectScriptEntry::start(&HAKUGEK2_TEMPLATE),
};

/// Defines the VFS path of the fragment texture.
const FRAGMENT_TEXTURE: &str = "ff7/data/battle/special/hakugek2/geki01.tex";

/// Selects the `BOM` mesh.
const BOM: MeshAssetId = MeshAssetId(0);
/// Selects the `COVER` mesh.
const COVER: MeshAssetId = MeshAssetId(1);
/// Selects the `WAKKA` ring mesh.
const WAKKA: MeshAssetId = MeshAssetId(2);
/// Selects the `IMP` sheet mesh.
const IMP: MeshAssetId = MeshAssetId(3);
/// Selects the `IMPACT` mesh.
const IMPACT: MeshAssetId = MeshAssetId(4);

/// Selects the `KAKERA` fragment bank.
pub(super) const KAKERA: SpriteAssetId = SpriteAssetId(0);
/// Selects the `BALL` fragment bank.
pub(super) const BALL: SpriteAssetId = SpriteAssetId(1);
/// Selects the `DOKKAN` blast bank.
pub(super) const DOKKAN: SpriteAssetId = SpriteAssetId(2);
/// Defines the `DOKKAN` palette row.
pub(super) const DOKKAN_PALETTE: u8 = 0;
/// Defines the `KAKERA` palette row.
pub(super) const KAKERA_PALETTE: u8 = 2;
/// Defines the `BALL` palette row.
pub(super) const BALL_PALETTE: u8 = 1;

/// Identifies the saved recipient point.
const TARGET: usize = 0;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 45;
/// Defines the branch age of the impact.
const IMPACT_AGE: u32 = 20;
/// Defines the number of draws of each impact part.
const DRAWS: i32 = 20;
/// Lists the initial Q12 X/Z scales of the five `IMP` sheets.
const SHEET_SCALES: [i32; 5] = [0x600, 0xa00, 0xd00, 0xf00, 0x1000];

/// Plays recipient-spaced blasts, ground impacts and result reveals.
#[derive(Clone)]
pub(super) struct Hakugek {
    /// Acting actor attachment selectors of the blasts.
    pub(super) sources: &'static [usize],
    /// Native X/Z distance of the impact centers from the recipient point.
    pub(super) radius: i32,
    /// Native angles of the impact centers around the recipient point, in `0x1000` units per turn.
    pub(super) angles: &'static [i32],
    /// Bevy world recipient points captured on branch age 0, keyed by recipient index.
    pub(super) targets: Vec<(usize, Vec3)>,
}

/// Supplies HAKUGEK2's empty invocation state cloned at each start.
static HAKUGEK2_TEMPLATE: Hakugek = Hakugek {
    sources: &[8],
    radius: 0,
    angles: &[0],
    targets: Vec::new(),
};

/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;

/// Builds a 20-tick mesh at the impact center `center` from per-age samples.
fn ground_mesh(
    center: &EffectAnchor,
    mesh: MeshAssetId,
    samples: Vec<MeshSample>,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: center.clone(),
        mesh,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the four ground impact meshes at the impact center `center`.
fn impact(center: &EffectAnchor) -> [EffectOperation; 4] {
    let sample = |age: i32, scale: i32, mix: Vec4| MeshSample {
        transform: Transform {
            rotation: euler_yxz(IVec3::new(0, 64 * age, 0)),
            scale: Vec3::splat(Q12(scale).to_f32()),
            ..Transform::IDENTITY
        },
        display_mix: mix,
        ..MeshSample::IDENTITY
    };
    let bom = (0..DRAWS)
        .map(|a| {
            sample(
                a,
                0x600 + 240 * a,
                color::keep(color::modulation(128 - 6 * a)),
            )
        })
        .collect();
    let wakka = (0..DRAWS)
        .map(|a| {
            sample(
                a,
                0x800 + 320 * a,
                color::keep(color::modulation(128 - 6 * a)),
            )
        })
        .collect();
    let cover = (0..DRAWS)
        .map(|a| {
            sample(
                a,
                0x600 + 240 * a,
                color::keep(color::inverse_level(0xc00 + 48 * a)),
            )
        })
        .collect();
    // IMPACT draws with COVER's transform.
    let core = (0..DRAWS)
        .map(|a| {
            sample(
                a,
                0x600 + 240 * a,
                color::keep(color::inverse_level(96 * a)),
            )
        })
        .collect();
    [
        ground_mesh(center, BOM, bom),
        ground_mesh(center, WAKKA, wakka),
        ground_mesh(center, COVER, cover),
        ground_mesh(center, IMPACT, core),
    ]
}

/// Builds the rising `IMP` sheet `index` in `0..5` at the impact center `center` from the random yaw `yaw`.
fn sheet(center: &EffectAnchor, index: i32, yaw: i32) -> EffectOperation {
    let start = SHEET_SCALES.get(index as usize).copied().unwrap_or(0x1000);
    let samples = (0..DRAWS)
        .map(|a| {
            let width = Q12(start + 0x200 * a).to_f32();
            // The sheet starts (4 - i) * 80 native units up and rises (4 - i) * 10 per tick.
            let height = -(4 - index) * 80 - (4 - index) * 10 * a;
            MeshSample {
                transform: Transform {
                    translation: world_vec(Vec3::new(0.0, height as f32, 0.0)),
                    rotation: euler_yxz(IVec3::new(0, yaw + 0x80 * a, 0)),
                    scale: Vec3::new(width, 1.0, width),
                },
                display_mix: color::keep(color::inverse_level(200 * a)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    ground_mesh(center, IMP, samples)
}

/// Builds a fragment at the impact center `center` with its random offset, velocity, selector and roll.
fn fragment(context: &mut EffectContext, center: &EffectAnchor) -> EffectOperation {
    let offset = Vec3::new(
        (context.random.random_range(0..400) - 200) as f32,
        0.0,
        (context.random.random_range(0..400) - 200) as f32,
    );
    let magnitude = -300 + 2 * context.random.random_range(0..50) - 50;
    let x = Angle(context.random.random_range(0..800) - 400).radians();
    let z = Angle(context.random.random_range(0..800) - 400).radians();
    let mut velocity = (Mat3::from_rotation_x(x)
        * Mat3::from_rotation_z(z)
        * Vec3::new(0.0, magnitude as f32, 0.0))
    .trunc();
    let selector = context.random.random_range(0..9_usize);
    let (bank, palette) = if selector < 6 {
        (BALL, BALL_PALETTE)
    } else {
        (KAKERA, KAKERA_PALETTE)
    };
    let mut position = offset;
    let mut path = Vec::with_capacity(DRAWS as usize);
    for _ in 0..DRAWS {
        path.push(world_vec(position));
        position += velocity;
        velocity.y += 20.0;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: center.clone(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(selector % 3),
                ticks: DRAWS as u16,
            },
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            rotation: SpriteRotation {
                phase: SpriteAngle::Random,
                // Native roll +0x200 per tick; view Y reverses, so it turns negative.
                speed: -angular_rate(0x200 as f32),
            },
            // Native gray 128 holds through age 11, then (20 - age) * 16 falls to 16 at age 19.
            color: SpriteColor::Fade {
                from: Vec3::splat(color::modulation(128)).extend(1.0),
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 12,
                end: 19,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(Arc::from(path)),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Hakugek {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.first().cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(target) = target {
                    self.targets.push((recipient, target));
                }
                // Native X/Z differences are Bevy (x, -z) / 0.01.
                let heading = source
                    .zip(target)
                    .map(|(source, target)| {
                        let difference = (target - source) / BATTLE_SCALE;
                        Angle::units_from_radians(
                            (difference.x.trunc()).atan2(-difference.z.trunc()),
                        ) as i32
                    })
                    .unwrap_or(0);
                operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(WORLD),
                    origin: EffectAnchor::INVOCATION,
                    // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                    axes: Vec3::ZERO,
                    heading: FrameHeading::Direction(Vec3::Z),
                    offset: Vec3::ZERO,
                    reach: None,
                    floor: false,
                }));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x14,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
                for attachment in self.sources {
                    operations.push(EffectOperation::Sprite(SpriteRecipe {
                        anchor: EffectAnchor::source(PointSelection::Attachment(*attachment))
                            .unshifted(),
                        assets: SpriteChoice::Fixed(DOKKAN),
                        palettes: SpriteChoice::Fixed(DOKKAN_PALETTE),
                        // Native Q12 scale 0x3000 is 3.0.
                        scale: SpriteScale::uniform(3.0),
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Anchor),
                            angles: VectorSpread::Fixed {
                                value: sprite_euler(Vec3::new(
                                    0.0,
                                    (heading + 0x400) as f32,
                                    -0x200 as f32,
                                )),
                            },
                            rates: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..SpriteRecipe::DEFAULT
                    }));
                }
            }
            if age == IMPACT_AGE {
                let target = self
                    .targets
                    .iter()
                    .find(|(owner, _)| *owner == recipient)
                    .map(|(_, target)| *target);
                for angle in self.angles {
                    let Some(target) = target else {
                        break;
                    };
                    // The native center is the target X/Z plus (cos, sin) * radius >> 12 at
                    // native height 0; native Z converts to Bevy -Z.
                    let center = EffectAnchor::frame(
                        WORLD,
                        Vec3::new(
                            target.x
                                + Trig::F64RoundMasked.cos(Angle(*angle)).mul(self.radius) as f32
                                    * BATTLE_SCALE,
                            0.0,
                            target.z
                                - Trig::F64RoundMasked.sin(Angle(*angle)).mul(self.radius) as f32
                                    * BATTLE_SCALE,
                        ),
                    )
                    .unshifted();
                    for _ in 0..24 {
                        operations.push(fragment(context, &center));
                    }
                    operations.extend(impact(&center));
                    for index in 0..5 {
                        let yaw = context.random.random_range(0..4096);
                        operations.push(sheet(&center, index, yaw));
                    }
                }
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    EffectAnchor::saved(TARGET),
                )));
            }
            if age == 35 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
