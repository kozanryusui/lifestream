//! Defines RAKU's falling stone that splits, bounces and throws fragments at each recipient.
//!
//! Enemy effect `0x24` and Cait Sith's Slots Toy Box variant (Limit effect
//! `0x46`) play this effect. [`Raku`] runs a branch for each result recipient,
//! starting four battle frames apart. Each branch drops the `ISIA` stone from
//! native height 2000 above the ground at the recipient's X/Z. The stone splits into `ISIB` and
//! `ISIC`, and each half splits again into two of `ISID..ISIG`, which bounce on
//! the ground. Every split throws six `HAHEN` fragments. `HIT1` sparks show at
//! the recipient and two camera focus shakes follow the impact.
//!
//! # Recipient branch timeline
//!
//! Children draw on the battle frame that starts them, so a parent's last draw
//! and its children's first draws share a frame. The shake callbacks run at
//! ages 5 and 20; the focus they change reaches the view on the next frame.
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xd6` at the source (first branch only); drops `ISIA` for five frames. |
//! | 4 | Starts five `HIT1` sparks, the two split halves for ten frames and six fragments. |
//! | 5 | Reveals the recipient's result. |
//! | 6..=11 | Moves the camera focus by native Y `+30, -25, +20, -15, +10, -5`. |
//! | 13 | Starts the four bouncing stones for 20 frames and twelve fragments. |
//! | 13..=32 | Draws a `KAGE` ground glow below each bouncing stone. |
//! | 21..=26 | Repeats the camera focus shake. |
//! | 50 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Motion
//!
//! Positions use native battle axes and integer native units. Each child draws
//! first, then adds gravity to its Y velocity and its velocity to its position.
//!
//! | Child | Start | Gravity | Ground rule |
//! | --- | --- | ---: | --- |
//! | `ISIA` | Recipient X/Z, native Y `-2000`, Y velocity `100` | `30` | None. |
//! | Split half `i` | `ISIA` end, velocity `(±50, -140, random)`, roll rate `±100` | `10` | None. |
//! | Bouncing stone | Half end, X velocity `±40` more, half Y velocity, roll and rate `±100` | `80` | Above native Y `-100`, Y clamps to `-100` and Y velocity reverses. |
//! | Fragment | Parent position, radial X/Z speed `100..=199`, parent Y velocity | `40` | Above native Y zero, Y and Y velocity negate. |
//!
//! Every stone draws at Q12 scale `0x1800`. A bouncing stone's fade `f` is 8
//! through age 12 and `20 - age` after that; its mesh control is `16 f`.
//!
//! # Mesh variants
//!
//! A bouncing stone selects its descriptor from a shared variant word. Each
//! stone clears the word on its first frame, draws, and then sets it to 4 when
//! its ground glow passes the gate. The stone therefore draws the first
//! descriptor set (`ISID` additive, `ISIE..ISIG` without blending) on its first
//! frame and the second, additive set on every later frame. The gate passes
//! for every bouncing stone: the glow brightness `128 - ((-y) >> 4)` stays
//! positive below native height 2048, which the stones never reach.
//!
//! # Ground glow
//!
//! `KAGE` lies flat on the ground below the stone's native X/Z, turned by native
//! Euler `(0x400, 0, 0)` at Q12 scale `0x2000`. Its RGB byte is
//! `(brightness * f) >> 3`.
//!
//! # Differences
//!
//! - The glow gate also requires the ground point to lie in front of the
//!   camera. Lifestream treats the gate as passed; the battle camera always
//!   views the recipients, so the gate result does not change.

use super::super::sprite_euler;
use crate::native::{native, world};
use crate::random::{centered, rand15, rand_mod};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        BasisFrame, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SpriteAssetId,
        SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, mem};

/// Declares RAKU's stone meshes, sprite banks and its dispatch entry.
///
/// Mesh asset identities match the descriptor indices `0..=10`. Descriptor
/// flags `0x00b4` draw the mesh opaque; flags
/// `0x00b1` blend additively. The stones take `ISI.TIM` from the effect folder.
pub(crate) static RAKU: EffectScript = EffectScript {
    name: "raku",
    assets: &[
        stone(
            0,
            "ff7/data/battle/isia.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            1,
            "ff7/data/battle/isib.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            2,
            "ff7/data/battle/isic.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            3,
            "ff7/data/battle/isid.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        stone(
            4,
            "ff7/data/battle/isie.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            5,
            "ff7/data/battle/isif.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            6,
            "ff7/data/battle/isig.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        stone(
            7,
            "ff7/data/battle/isid.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        stone(
            8,
            "ff7/data/battle/isie.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        stone(
            9,
            "ff7/data/battle/isif.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        stone(
            10,
            "ff7/data/battle/isig.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        sprite(&HIT, "ff7/data/battle/special/raku/hit1.s", 8),
        sprite(&GLOW, "ff7/data/battle/special/raku/kage.s", 1),
        sprite(&FRAGMENT, "ff7/data/battle/special/raku/hahen.s", 20),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares stone descriptor `asset` from a battle root RSD with multiplier 25.
const fn stone(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        texture_directory: Some("ff7/data/battle/special/raku"),
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Binds a sprite bank to its texture and palette row.
struct Bank {
    /// Script-local bank identity.
    asset: SpriteAssetId,
    /// VFS texture path of the table's source page.
    texture: &'static str,
    /// Zero-based palette row: the table's packed palette `>> 6` minus the texture's palette origin 480.
    palette: u8,
}

/// Selects the `HIT1` spark bank; packed palette rows 483 give row 3.
const HIT: Bank = Bank {
    asset: SpriteAssetId(0),
    texture: "ff7/data/battle/rakuse01.tex",
    palette: 3,
};
/// Selects the `KAGE` ground glow bank; packed palette rows 481 give row 1.
const GLOW: Bank = Bank {
    asset: SpriteAssetId(1),
    texture: "ff7/data/battle/rakuse00.tex",
    palette: 1,
};
/// Selects the `HAHEN` fragment bank; packed palette rows 482 give row 2.
const FRAGMENT: Bank = Bank {
    asset: SpriteAssetId(2),
    texture: "ff7/data/battle/rakuse00.tex",
    palette: 2,
};

/// Declares a sprite table displaying its first `groups` groups in order.
const fn sprite(bank: &Bank, table: &'static str, groups: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
            table,
            SpriteTextures::Single(bank.texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Starts recipient branches four battle frames apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Branch age in battle frames at which a recipient branch ends.
const BRANCH_TICKS: u32 = 50;

/// Branch age of the `HIT1` sparks and the first split.
const SPLIT_AGE: u32 = 4;

/// Branch age of the result reveal.
const REVEAL_AGE: u32 = 5;

/// Branch ages of the two camera focus shakes, one frame after the callbacks at 5 and 20.
const SHAKE_AGES: [u32; 2] = [6, 21];

/// Frame slot of the world origin with world axes.
const WORLD: usize = 0;

/// Defines the camera focus shake in Bevy world units over six battle frames.
///
/// Native focus Y offsets `(6 - age) * 5`, negated on odd ages, become Bevy Y
/// `-y * 0.01`.
const SHAKE: CameraRecipe = CameraRecipe {
    ticks: 6,
    samples: Cow::Borrowed(&[
        focus(-0.30),
        focus(0.25),
        focus(-0.20),
        focus(0.15),
        focus(-0.10),
        focus(0.05),
    ]),
};

/// Returns a camera offset that moves the focus by `y` Bevy world units.
const fn focus(y: f32) -> CameraOffset {
    CameraOffset {
        focus: Vec3::new(0.0, y, 0.0),
        ..CameraOffset::ZERO
    }
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Raku = Raku {
    planned: Vec::new(),
};

/// Plays recipient-spaced falling stones, fragments, glows, camera shakes and result reveals.
#[derive(Clone)]
struct Raku {
    /// Operations simulated at branch age zero, as recipient index, branch age and operation.
    planned: Vec<(usize, u32, EffectOperation)>,
}

impl EffectBehavior for Raku {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let mut root = context.branch(None, 0);
            // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0xd6,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let point = context
                .recipient_points
                .get(recipient)
                .and_then(|point| point.as_ref())
                .map(|point| native(point.position));
            let mut operations = Vec::new();
            match (age, point) {
                (0, Some(point)) => {
                    let plan = fall(point, &mut context.random);
                    self.planned.extend(
                        plan.into_iter()
                            .map(|(age, operation)| (recipient, age, operation)),
                    );
                }
                (SPLIT_AGE, Some(point)) => {
                    for _ in 0..5 {
                        let offset = IVec3::new(
                            centered(&mut context.random, 800),
                            rand_mod(&mut context.random, 400) - 800,
                            centered(&mut context.random, 800),
                        );
                        operations.push(hit(point + offset));
                    }
                }
                _ => {}
            }
            if age == REVEAL_AGE {
                operations.push(EffectOperation::RevealRecipient);
            }
            if SHAKE_AGES.contains(&age) {
                operations.push(EffectOperation::Camera(SHAKE));
            }
            let (due, later) = mem::take(&mut self.planned)
                .into_iter()
                .partition(|(owner, start, _)| *owner == recipient && *start == age);
            self.planned = later;
            operations.extend(due.into_iter().map(|(_, _, operation)| operation));
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns a world-frame anchor at a native position without camera-ray offset.
fn at(point: IVec3) -> EffectAnchor {
    EffectAnchor::frame(WORLD, world(point)).unshifted()
}

/// Returns a random value in `-100..=99` from a 15-bit draw.
fn spread(random: &mut SmallRng) -> i32 {
    centered(random, 200)
}

/// Returns a stone pose at native `position` with native roll `roll` and brightness `brightness` in `0..=1`.
fn pose(position: IVec3, roll: i32, brightness: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation: world(position),
            rotation: euler_yxz(IVec3::new(0, 0, roll)),
            // Native Q12 scale 0x1800 is 1.5.
            scale: Vec3::splat(1.5),
        },
        display_mix: color::keep(brightness),
        ..MeshSample::IDENTITY
    }
}

/// Returns a stone mesh clip of descriptor `mesh` drawing `samples` from its start age.
fn stone_clip(mesh: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: at(IVec3::ZERO),
        mesh: MeshAssetId(mesh),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Simulates the falling stone above native recipient point `target` and its children.
///
/// Returns each operation with the branch age that starts it.
fn fall(target: IVec3, random: &mut SmallRng) -> Vec<(u32, EffectOperation)> {
    let mut plan = Vec::new();
    let mut position = IVec3::new(target.x, -2000, target.z);
    let mut velocity_y = 100;
    let mut samples = Vec::new();
    for _ in 0..5 {
        samples.push(pose(position, 0, 1.0));
        velocity_y += 30;
        position.y += velocity_y;
    }
    plan.push((0, stone_clip(0, samples)));
    plan.extend(fragments(SPLIT_AGE, position, -140, random));
    for half in 0..2 {
        // Half 0 moves toward native +X and rolls positively; half 1 mirrors it.
        let sign = if half == 0 { 1 } else { -1 };
        let mut point = position;
        let mut velocity = IVec3::new(50 * sign, -140, spread(random));
        let mut roll = 0;
        let mut samples = Vec::new();
        for _ in 0..10 {
            samples.push(pose(point, roll, 1.0));
            velocity.y += 10;
            point += velocity;
            roll += 100 * sign;
        }
        plan.push((SPLIT_AGE, stone_clip(1 + half, samples)));
        let start = SPLIT_AGE + 9;
        plan.extend(fragments(start, point, velocity.y, random));
        for piece in 0..2 {
            let turn = if piece == 0 { 1 } else { -1 };
            let bounce = IVec3::new(velocity.x + 40 * turn, velocity.y, spread(random));
            plan.extend(bouncing(
                start,
                2 * half + piece,
                point,
                bounce,
                roll,
                100 * turn,
            ));
        }
    }
    plan
}

/// Simulates bouncing stone `variant` in `0..4` from branch age `start`.
///
/// The first frame draws descriptor `3 + variant` and later frames draw
/// `7 + variant`; each frame also draws the ground glow.
fn bouncing(
    start: u32,
    variant: usize,
    mut position: IVec3,
    mut velocity: IVec3,
    mut roll: i32,
    rate: i32,
) -> Vec<(u32, EffectOperation)> {
    let mut plan = Vec::new();
    let mut samples = Vec::new();
    for age in 0..20 {
        let fade = if age < 12 { 8 } else { 20 - age };
        samples.push(pose(position, roll, color::modulation(16 * fade)));
        let brightness = 128 - ((-position.y) >> 4);
        if brightness > 0 {
            // The glow draws the low byte of (brightness * f) >> 3.
            let glow = ((brightness * fade) >> 3) & 0xff;
            let level = color::modulation(glow);
            plan.push((
                start + age as u32,
                EffectOperation::Sprite(SpriteRecipe {
                    anchor: at(IVec3::new(position.x, 0, position.z)),
                    assets: SpriteChoice::Fixed(GLOW.asset),
                    palettes: SpriteChoice::Fixed(GLOW.palette),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    color: SpriteColor::gray(level),
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: SpriteScale::uniform(2.0),
                    // Native Euler (0x400, 0, 0) in world axes lays the sheet on the ground.
                    orientation: SpriteOrientation::Euler {
                        basis: SpriteBasis::Frame(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed {
                            value: sprite_euler(Vec3::new(1024.0, 0.0, 0.0)),
                        },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..SpriteRecipe::DEFAULT
                }),
            ));
        }
        velocity.y += 80;
        position += velocity;
        if position.y > -100 {
            velocity.y = -velocity.y;
            position.y = -100;
        }
        roll += rate;
    }
    let later = samples.split_off(1);
    plan.push((start, stone_clip(3 + variant, samples)));
    plan.push((start + 1, stone_clip(7 + variant, later)));
    plan
}

/// Simulates six `HAHEN` fragments thrown from native `origin` at branch age `start`.
///
/// Each fragment holds a random group in `0..16` for 15 frames.
fn fragments(
    start: u32,
    origin: IVec3,
    velocity_y: i32,
    random: &mut SmallRng,
) -> Vec<(u32, EffectOperation)> {
    (0..6)
        .map(|_| {
            let speed = rand_mod(random, 100) + 100;
            let angle = Angle(rand15(random) & 0xfff).radians();
            // Q12 cosine and sine scale the speed; the shift floors like the native arithmetic.
            let mut velocity = IVec3::new(
                Q12::from_f32_round(angle.cos()).mul(speed),
                velocity_y,
                Q12::from_f32_round(angle.sin()).mul(speed),
            );
            let group = random.random_range(0..16_usize);
            let mut position = origin;
            let mut path = Vec::with_capacity(15);
            for _ in 0..15 {
                path.push(world(position));
                velocity.y += 40;
                position += velocity;
                if position.y > 0 {
                    position.y = -position.y;
                    velocity.y = -velocity.y;
                }
            }
            (
                start,
                EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: at(origin),
                        assets: SpriteChoice::Fixed(FRAGMENT.asset),
                        palettes: SpriteChoice::Fixed(FRAGMENT.palette),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(group),
                            ticks: 15,
                        },
                        // Native Q12 scale 0x1800 is 1.5.
                        scale: SpriteScale::uniform(1.5),
                        // The world sheet turns by native Euler (0, 0, age * 0x100).
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Anchor),
                            angles: VectorSpread::Fixed { value: Vec3::ZERO },
                            rates: VectorSpread::Fixed {
                                value: sprite_euler(Vec3::new(0.0, 0.0, 256.0)),
                            },
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    integrator: ParticleIntegrator::Path(path.into()),
                    ..ParticleRecipe::DEFAULT
                }),
            )
        })
        .collect()
}

/// Returns a `HIT1` spark at native `point` that plays its eight groups at Q12 scale `0x1800`.
fn hit(point: IVec3) -> EffectOperation {
    EffectOperation::Sprite(SpriteRecipe {
        anchor: at(point),
        assets: SpriteChoice::Fixed(HIT.asset),
        palettes: SpriteChoice::Fixed(HIT.palette),
        // Native Q12 scale 0x1800 is 1.5.
        scale: SpriteScale::uniform(1.5),
        ..SpriteRecipe::DEFAULT
    })
}
