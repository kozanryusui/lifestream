//! Defines `THUNDER4`, the grouped Bolt3 tree that item effect `0x23` also plays.
//!
//! [`Thunder4`] strikes five random points around the recipients' center,
//! throws stones and floor beams there, sparks at every recipient and covers
//! the screen with lightning. It reveals every result at age 40. The arena
//! darkens toward black while it plays.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x56` at the stereo center (dispatch mode `0x20`); darkens the arena to stage fade `0x800` over four frames. |
//! | 6, 10, .., 22 | Picks a strike point within native X `[-3000, 2998]` and Z `[-1500, 1498]` (even offsets) of the center on the ground; starts the `KAMI_7` flash there for five frames, three stones and a `THUND_3` floor beam for 16 frames. |
//! | Flash + 0..=4 | Starts three `SEFFECT1` flashes on the ground within native X/Z `[-800, 799]` of the strike point after each flash draw. |
//! | 24..=27 | Starts a `SPARK_4` sprite within native XYZ `[-1200, 1199]` of each recipient's first attachment. |
//! | 36..=58 | Draws the `ELEC_Y1` and `ELEC_Y2` screen lightning. |
//! | 40 | Reveals every result. |
//! | 68 | Ends; the arena brightens over four frames. |
//!
//! # Parts
//!
//! - The flash is the `KAMI_7` sprite at Q12 scale `0x2500`, native 500
//!   units toward the camera from the strike point, with raw RGB 128 on
//!   ages 0 and 1 and `128 - 32 * (age - 1)` afterward.
//! - A stone draws the unblended `STONE` mesh until its first bounce and the
//!   additive `STONE` mesh for four frames afterward, mixing toward black by
//!   the inverse control `age * 0x1000 / 4`. The stage shadow mesh draws
//!   below it on every frame at Q12 scale `0x400`.
//! - The floor beam turns its native Y axis to Z and grows by Q12 `0x4800 / 16`
//!   per frame; its linear control holds 128 through age 8 and falls by 16
//!   per frame afterward. It takes the black renderer color that the stones set.
//! - The screen lightning is a camera-local sprite at native view
//!   `(0, -296, 8 * 512)`, eight projection distances deep, so its screen size
//!   does not change with the camera. With `c = age & 7` its X scale is Q12
//!   `0x1800` for `c < 4` and `-0x1800` otherwise, and its Y scale `0x1400`.
//!   The reduced cycle `c & 3` selects `ELEC_Y1` for 0 and 1 and `ELEC_Y2`
//!   otherwise, and group `c & 1`. Raw RGB rises by 32 per frame over ages
//!   0..=3, holds 128 and falls by 32 per frame over ages 19..=22.
//!
//! # Differences
//!
//! - The stones start with undefined rotations. Lifestream selects random
//!   rotations (an uninitialized value).
//! - The original refreshes the lightning depth from the current projection
//!   distance on every draw. Lifestream uses the default projection distance
//!   `0x200`; no focal change runs during this tree.

use super::{arena_fade, flashes, ground_mesh, stone, world, StoneRule};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, Timeline},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAssetId, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

const CAST_SOUND: u16 = 0x56;

/// Declares the flash, spark and lightning banks, the meshes and the start entry.
pub(crate) static THUNDER4: EffectScript = EffectScript {
    name: "thunder4",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/magic/thunder4/kami_7.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder4/thundg02.tex"),
            // The flash draws its only group on each of its five ages.
            SpriteFrames::Indices(&[0; FLASH_TICKS]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x78c8),
            ..SpriteSource::new(
                SPARK.0,
                "ff7/data/battle/magic/thunder4/spark_4.s",
                SpriteTextures::Single("ff7/data/battle/magic/thunder4/thundg03.tex"),
                SpriteFrames::Range { start: 0, end: 7 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            LIGHTNING[0].0,
            "ff7/data/battle/elec_y1.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder4/thundg00.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            LIGHTNING[1].0,
            "ff7/data/battle/elec_y2.s",
            SpriteTextures::Single("ff7/data/battle/magic/thunder4/thundg01.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        // Descriptor flags 0x00b4 draw the mesh opaque.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                STONE.0,
                "ff7/data/battle/magic/thunder4/stone.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Descriptor flags 0x00b1 draw additively.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FADING_STONE.0,
                "ff7/data/battle/magic/thunder4/stone.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                BEAM.0,
                "ff7/data/battle/magic/thunder4/thund_3.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Shadow(SHADOW),
    ],
    entries: &EffectScriptEntry::start(&THUNDER4_START),
};

/// Supplies the state cloned at each invocation.
static THUNDER4_START: Thunder4 = Thunder4 {
    pending: Timeline::new(),
    strikes: Vec::new(),
};

/// Plays the strikes, recipient sparks and screen lightning and reveals every result at age 40.
#[derive(Clone)]
struct Thunder4 {
    /// Fading stone clips by invocation age.
    pending: Timeline,
    /// Strike births: invocation age and world offset from the ground center in Bevy units.
    strikes: Vec<(u32, Vec3)>,
}

/// Defines the `KAMI_7` flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(0);

/// Defines the `SPARK_4` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);

/// Lists the `ELEC_Y1` and `ELEC_Y2` screen lightning banks.
const LIGHTNING: [SpriteAssetId; 2] = [SpriteAssetId(2), SpriteAssetId(3)];

/// Defines the unblended stone mesh drawn before the first bounce.
const STONE: MeshAssetId = MeshAssetId(0);

/// Defines the additive stone mesh drawn after the first bounce.
const FADING_STONE: MeshAssetId = MeshAssetId(1);

/// Defines the `THUND_3` floor beam mesh.
const BEAM: MeshAssetId = MeshAssetId(2);

/// Defines the stage shadow mesh below each stone.
const SHADOW: MeshAssetId = MeshAssetId(3);

/// Defines the slot of the recipients' ground center.
const GROUND: usize = 0;

/// Defines the frame slot on the ground center with world axes.
const CENTER: usize = 0;

/// Defines the flash display duration in battle frames: it draws ages 0..=4.
const FLASH_TICKS: usize = 5;

/// Defines the age that starts the screen lightning.
const LIGHTNING_AGE: u32 = 36;

/// Defines the screen lightning display duration in battle frames: it draws ages 0..=22.
const LIGHTNING_TICKS: u32 = 23;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 40;

/// Defines the age that ends the tree and starts the arena brightening.
const END_AGE: u32 = 68;

/// Defines THUNDER4's stone throw.
const STONE_RULE: StoneRule = StoneRule {
    steps: [-5..5, -10..10, -20..20],
    scale: 0x400..0x2800,
    fade: 4,
};

/// Lists the flash colors: raw RGB 128 on ages 0 and 1, then `128 - 32 * (age - 1)`.
///
/// Rendering doubles raw channels and saturates them at 255, so 128 displays as 255.
static FLASH_COLORS: [Vec4; FLASH_TICKS] = [
    Vec4::ONE,
    Vec4::ONE,
    Vec4::new(
        color::modulation(96),
        color::modulation(96),
        color::modulation(96),
        1.0,
    ),
    Vec4::new(
        color::modulation(64),
        color::modulation(64),
        color::modulation(64),
        1.0,
    ),
    Vec4::new(
        color::modulation(32),
        color::modulation(32),
        color::modulation(32),
        1.0,
    ),
];

/// Defines the lightning's camera-local position in Bevy units.
///
/// Native view `(0, -296, 8 * 0x200)` (Y down, Z forward) converts to
/// camera-local `(0, 296, -4096) * 0.01`.
const LIGHTNING_POINT: Vec3 = Vec3::new(0.0, 2.96, -40.96);

/// Builds the screen lightning frame at its local age `age`.
fn lightning(age: u32) -> EffectOperation {
    let cycle = age & 7;
    let (sign, reduced) = if cycle < 4 {
        (1.0, cycle)
    } else {
        (-1.0, cycle - 4)
    };
    let raw = if age < 4 {
        age * 32
    } else if age < 19 {
        128
    } else {
        128 - 32 * (age - 19)
    };
    let value = color::modulation(raw as i32);
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(LIGHTNING[usize::from(reduced >= 2)]),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed((reduced & 1) as usize),
            ticks: 1,
        },
        color: SpriteColor::gray(value),
        anchor: EffectAnchor::view_wide(LIGHTNING_POINT),
        scale: SpriteScale::Fixed {
            scale: Vec2::new(sign * Q12(0x1800).to_f32(), Q12(0x1400).to_f32()),
        },
        ..SpriteRecipe::DEFAULT
    })
}

impl EffectBehavior for Thunder4 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let center = EffectAnchor::saved(GROUND);
        if age == 0 {
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::sound(SoundRecipe::center(CAST_SOUND)))?;
            branch.start(arena_fade(END_AGE))?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(GROUND),
                anchor: EffectAnchor::INVOCATION.ground(),
            })?;
            // A frame that faces world +Z keeps world axes, so frame-local
            // points of later births are world offsets from the center.
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(CENTER),
                origin: EffectAnchor::INVOCATION.ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        self.pending.start_due(context, age)?;
        if (6..=22).contains(&age) && (age - 6).is_multiple_of(4) {
            let native = IVec3::new(
                -3000 + 2 * context.random.random_range(0..3000),
                0,
                -1500 + 2 * context.random.random_range(0..1500),
            );
            let offset = world(native);
            self.strikes.push((age, offset));
            context
                .branch(None, 0)
                .start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(FLASH),
                    color: SpriteColor::Steps(&FLASH_COLORS),
                    anchor: EffectAnchor {
                        // Native view offset -500 moves the flash toward the camera.
                        radial: AnchorRadial::Fixed { distance: -5.0 },
                        ..EffectAnchor::frame(CENTER, offset)
                    },
                    scale: SpriteScale::uniform(Q12(0x2500).to_f32()),
                    ..SpriteRecipe::DEFAULT
                }))?;
            for _ in 0..3 {
                for (delay, operation) in stone(
                    &mut context.random,
                    &STONE_RULE,
                    center.clone(),
                    offset,
                    [STONE, FADING_STONE, SHADOW],
                ) {
                    if delay == 0 {
                        context.branch(None, 0).start(operation)?;
                    } else {
                        self.pending.at(age + delay, None, operation);
                    }
                }
            }
            context
                .branch(None, 0)
                .start(ground_mesh(BEAM, center.clone(), offset, 0x4800))?;
        }
        let flashing = self
            .strikes
            .iter()
            .filter(|(birth, _)| age >= *birth && age - birth < FLASH_TICKS as u32)
            .map(|(_, offset)| *offset)
            .collect::<Vec<_>>();
        for offset in flashing {
            flashes(context, None, &center, offset)?;
        }
        if (24..28).contains(&age) {
            for recipient in 0..context.recipients {
                // Native [-1200, 1199] converts to world axes (x, -y, -z) at scale 0.01.
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SPARK),
                            palettes: SpriteChoice::Fixed(3),
                            anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                                .unshifted(),
                            scale: SpriteScale::uniform(3.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-12.0, -11.99, -11.99),
                                max: Vec3::new(11.99, 12.0, 12.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if (LIGHTNING_AGE..LIGHTNING_AGE + LIGHTNING_TICKS).contains(&age) {
            context
                .branch(None, 0)
                .start(lightning(age - LIGHTNING_AGE))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= END_AGE && self.pending.is_empty()))
    }
}
