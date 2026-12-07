//! Defines YAMI, a spinning missile from the acting enemy that bursts at each recipient.
//!
//! Confu Missile plays [`YAMI`](crate::enemy::yami::YAMI) (enemy effect `0x68`). [`Yami`] runs a
//! branch for each result recipient, starting four ticks apart, and simulates every child of the
//! cast. Children draw one-tick clips in world axes.
//!
//! # Recipient branch timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment selector 9 point as the source and the recipient's attachment selector 0 point as the target; plays sound `0x82` at the source; starts the missile. |
//! | 33 | Starts three `HIT1` sparks at the recipient's current attachment selector 0 point plus independent native offsets in `[-500, 499]`. |
//! | 35 | Starts sixteen `BAKU1` bursts at the saved target; reveals the recipient's result and plays sound `0xfa`. |
//! | 45 | Ends the branch. |
//!
//! # Missile
//!
//! The heading `h` is the native angle of the source-to-target X/Z direction:
//! `sin(h)` follows X and `cos(h)` follows Z. The step is
//! `v = trunc((target - source) / 15)` per axis. On each age `a` of 0..=32 the
//! missile draws, then moves:
//!
//! - Mesh `MISA1` on ages 0..=10, `MISA(a - 9)` on ages 11..=18 and
//!   `MISA10` after, turned by native Euler XYZ `(-0x400, -0x400, 0)`, then by `h` about
//!   native Y, Q12 scale `0xc00`, fade control 128.
//! - `HUNSYA` group `a % 3` at Q12 scale `0x2000` at the exhaust point: the
//!   missile point plus native `(0, 0, -100)` turned by `h` about native Y.
//! - Ten sparks: flat points of RGB `(128, 64, 32)` at the exhaust point
//!   plus independent native offsets in `[-200, 199]`, for one tick.
//! - On ages 0..=19 it moves by `(v.x >> 3, (v.y >> 3) + e, v.z >> 3)` and
//!   `e` falls by 1 from 20; on ages 20..=32 it moves by `(v.x, v.y - 10,
//!   v.z)`.
//!
//! On ages 20..=32 the original also submits twelve `KEMU1` smoke sprites
//! behind the exhaust, through a request whose table and texture stay unset,
//! so they never draw. Lifestream draws no smoke either.
//!
//! # Impact
//!
//! Sprites draw first and then move. Sprite grays follow [`gray`].
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | `HIT1` spark | 0..=7 | Group `a`, gray 96, Q12 scale `0x2000`. |
//! | `BAKU1` burst | 0..=15 | Group `a`, gray 16, Q12 scale `0x4000`, subtractive. Then moves by its velocity. |
//!
//! Burst `j` has native velocity `(cos(t) * 60 >> 12, sin(t) * 60 >> 12, 0)`
//! for a random angle `t`, turned by `0x100 * j` about native Y.
//!
//! # Differences
//!
//! - The `HIT1` table addresses the stage page that `seffect1` fills, palette
//!   row 3, as the PlayStation draws it; the PC binds the effect texture
//!   `YAMI00` instead, which lacks that palette row.
//! - The `BAKU1` records carry page word `0x4f`, which selects subtraction, so
//!   the PlayStation subtracts the bursts from the scene as a dark cloud. The
//!   PC sprite emitter ignores the record's blend bits and takes the blend
//!   from descriptor flags `0x2a39`, which draw the bursts additive. Lifestream
//!   subtracts them.
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::frames::continued;
use super::re_do::{capture_world, clip, gray, sprite, WORLD};
use crate::native::{native, world};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, MeshAssetId, PointParticle, PointRecipe, PointSelection,
        PointShape, SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

const BURST_SOUND: u16 = 0xfa;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares an unblended missile mesh with the descriptor multiplier 25.
///
/// Descriptor flags `0x00b4` draw the mesh opaque.
macro_rules! missile {
    ($index:literal, $descriptor:literal) => {
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new($index, $descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
        })
    };
}

/// Declares YAMI's missile meshes, sprite banks and its dispatch entry.
///
/// Sprite blending follows each table's page word: `0x2c` and `0x3a` select
/// additive blending, `0x4f` subtractive blending. Palette rows are the
/// packed palette `>> 6` minus the texture's palette origin 480.
pub(crate) static YAMI: EffectScript = EffectScript {
    name: "yami",
    assets: &[
        missile!(0, "ff7/data/battle/misa1.rsd"),
        missile!(1, "ff7/data/battle/misa2.rsd"),
        missile!(2, "ff7/data/battle/misa3.rsd"),
        missile!(3, "ff7/data/battle/misa4.rsd"),
        missile!(4, "ff7/data/battle/misa5.rsd"),
        missile!(5, "ff7/data/battle/misa6.rsd"),
        missile!(6, "ff7/data/battle/misa7.rsd"),
        missile!(7, "ff7/data/battle/misa8.rsd"),
        missile!(8, "ff7/data/battle/misa9.rsd"),
        missile!(9, "ff7/data/battle/misa10.rsd"),
        // Packed palette 0x7808 >> 6 = 480 gives row 0.
        EffectAsset::Sprite(SpriteSource::new(
            EXHAUST.0,
            "ff7/data/battle/special/yami/hunsya.s",
            SpriteTextures::Single("ff7/data/battle/yami00.tex"),
            SpriteFrames::Range { start: 0, end: 3 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x78c7 >> 6 = 483 gives row 3 of the stage page.
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/yami/hit1.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        // Packed palette 0x7848 >> 6 = 481 gives row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: BURST_PALETTE,
            ..SpriteSource::new(
                BURST.0,
                "ff7/data/battle/special/yami/baku1.s",
                SpriteTextures::Single("ff7/data/battle/yami03.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Subtractive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `HUNSYA` exhaust bank.
const EXHAUST: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HIT1` spark bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Defines the `HIT1` palette row of stage page `seffect1`.
const HIT_PALETTE: u8 = 3;
/// Identifies the `BAKU1` burst bank.
const BURST: SpriteAssetId = SpriteAssetId(2);
/// Defines the `BAKU1` palette row.
const BURST_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 45;
/// Defines the branch age that starts the sparks.
const HIT_AGE: u32 = 33;
/// Defines the branch age that starts the bursts and reveals the result.
const BURST_AGE: u32 = 35;
/// Defines the missile lifetime.
const MISSILE_TICKS: i32 = 33;
/// Defines the missile age that switches to full steps.
const FULL_STEP_AGE: i32 = 20;
/// Defines the spark lifetime, one tick per `HIT1` group.
const HIT_TICKS: i32 = 8;
/// Defines the burst lifetime, one tick per `BAKU1` group.
const BURST_TICKS: i32 = 16;

/// Plays every recipient branch and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 9 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Yami {
    /// Native target point of each started recipient branch.
    targets: Vec<Option<IVec3>>,
    /// Live missiles.
    missiles: Vec<Missile>,
    /// Live sprites: bank, native point, native velocity, age and the continuity key of a moving burst.
    sprites: Vec<(SpriteAssetId, IVec3, IVec3, i32, Option<u16>)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Yami = Yami {
    targets: Vec::new(),
    missiles: Vec::new(),
    sprites: Vec::new(),
};

/// Defines the continuity keys per recipient: the missile, its exhaust and 16 bursts.
const RECIPIENT_KEYS: u16 = 18;

/// Stores a missile.
#[derive(Clone)]
struct Missile {
    /// Native position.
    position: IVec3,
    /// Native step `v`.
    step: IVec3,
    /// Native heading `h`, `0x1000` per turn.
    heading: i32,
    /// Extra native Y step `e` of the slow phase.
    extra: i32,
    /// Missile age.
    age: i32,
    /// Continuity key of the missile mesh; the exhaust uses the next key.
    key: u16,
}

/// Returns the native attachment selector 0 point of `recipient`, if bound.
fn recipient_point(context: &EffectContext, recipient: usize) -> Option<IVec3> {
    context
        .recipient_points
        .get(recipient)
        .cloned()
        .flatten()
        .and_then(|point| point.attachments.first().cloned().flatten())
        .map(native)
}

impl Yami {
    /// Runs the timeline of the recipient branch `recipient` at branch age `age`.
    fn branch(
        &mut self,
        context: &mut EffectContext,
        recipient: usize,
        age: u32,
        operations: &mut Vec<EffectOperation>,
    ) -> Result<()> {
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten())
                .map(native)
                .context("yami requires the acting actor's attachment selector 9")?;
            let target = recipient_point(context, recipient)
                .context("yami requires the recipient's attachment selector 0")?;
            if self.targets.len() <= recipient {
                self.targets.resize(recipient + 1, None);
            }
            if let Some(slot) = self.targets.get_mut(recipient) {
                *slot = Some(target);
            }
            let delta = target - source;
            let heading =
                Angle::units_from_radians((delta.x as f32).atan2(delta.z as f32)).round() as i32;
            self.missiles.push(Missile {
                position: source,
                // Integer division truncates toward zero on each axis.
                step: delta / 15,
                heading,
                extra: 20,
                age: 0,
                key: RECIPIENT_KEYS * recipient as u16,
            });
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x82,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        if age == HIT_AGE {
            if let Some(point) = recipient_point(context, recipient) {
                for _ in 0..3 {
                    let jitter = IVec3::new(
                        context.random.random_range(0..1000) - 500,
                        context.random.random_range(0..1000) - 500,
                        context.random.random_range(0..1000) - 500,
                    );
                    self.sprites
                        .push((HIT, point + jitter, IVec3::ZERO, 0, None));
                }
            }
        }
        if age == BURST_AGE {
            if let Some(target) = self.targets.get(recipient).cloned().flatten() {
                for index in 0..16 {
                    let angle = context.random.random_range(0..0x1000);
                    let x = TRIG.cos(Angle(angle)).mul(60);
                    let y = TRIG.sin(Angle(angle)).mul(60);
                    let turn = 0x100 * index;
                    // Turning about native Y maps (x, y, 0) to (x * cos, y, -x * sin).
                    let velocity = IVec3::new(
                        TRIG.cos(Angle(turn)).mul(x),
                        y,
                        TRIG.sin(Angle(turn)).mul(-x),
                    );
                    let key = RECIPIENT_KEYS * recipient as u16 + 2 + index as u16;
                    self.sprites.push((BURST, target, velocity, 0, Some(key)));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start(EffectOperation::RevealRecipient)?;
            branch.start(EffectOperation::sound(SoundRecipe::center(BURST_SOUND)))?;
        }
        Ok(())
    }

    /// Draws and moves the missiles.
    fn missiles(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        for missile in &mut self.missiles {
            let age = missile.age;
            let variant = match age {
                0..=9 => 0,
                10..=18 => age - 10,
                _ => 9,
            };
            let rotation = euler_yxz(IVec3::new(0, missile.heading, 0))
                * euler_xyz(IVec3::new(-0x400, -0x400, 0));
            operations.push(continued(
                clip(
                    MeshAssetId(variant as usize),
                    missile.position,
                    Some(rotation),
                    Vec3::splat(0xc00 as f32),
                    color::control_mix(128),
                ),
                missile.key,
            ));
            // Turning native (0, 0, -100) by h about native Y gives (-sin(h) * 100, 0, -cos(h) * 100).
            let exhaust = missile.position
                + IVec3::new(
                    (-TRIG.sin(Angle(missile.heading))).mul(100),
                    0,
                    (-TRIG.cos(Angle(missile.heading))).mul(100),
                );
            operations.push(continued(
                sprite(
                    EXHAUST,
                    0,
                    (age % 3) as usize,
                    exhaust,
                    0.0,
                    0x2000,
                    0,
                    gray(128),
                ),
                missile.key + 1,
            ));
            let sparks: Vec<PointParticle> = (0..10)
                .map(|_| {
                    let offset = IVec3::new(
                        context.random.random_range(0..400) - 200,
                        context.random.random_range(0..400) - 200,
                        context.random.random_range(0..400) - 200,
                    );
                    PointParticle {
                        position: world(offset),
                        velocity: Vec3::ZERO,
                        colors: Arc::new([color::flat_rgb(IVec3::new(128, 64, 32))]),
                    }
                })
                .collect();
            operations.push(EffectOperation::Points(PointRecipe {
                // A dot packet covers one window pixel: half a logical viewport pixel.
                shape: PointShape::Corner(0.5),
                ..PointRecipe::new(
                    EffectAnchor::frame(WORLD, world(exhaust)).unshifted(),
                    sparks.into(),
                )
            }));
            if age < FULL_STEP_AGE {
                missile.position += IVec3::new(
                    missile.step.x >> 3,
                    (missile.step.y >> 3) + missile.extra,
                    missile.step.z >> 3,
                );
                missile.extra -= 1;
            } else {
                missile.position += missile.step + IVec3::new(0, -10, 0);
            }
            missile.age += 1;
        }
        self.missiles.retain(|missile| missile.age < MISSILE_TICKS);
    }

    /// Draws and moves the sparks and the bursts.
    fn sprites(&mut self, operations: &mut Vec<EffectOperation>) {
        for (bank, point, velocity, age, key) in &mut self.sprites {
            let (palette, color, scale) = if *bank == HIT {
                (HIT_PALETTE, gray(96), 0x2000)
            } else {
                (BURST_PALETTE, gray(16), 0x4000)
            };
            let draw = sprite(*bank, palette, *age as usize, *point, 0.0, scale, 0, color);
            operations.push(match key {
                Some(key) => continued(draw, *key),
                None => draw,
            });
            *point += *velocity;
            *age += 1;
        }
        self.sprites.retain(|(bank, _, _, age, _)| {
            *age < if *bank == HIT { HIT_TICKS } else { BURST_TICKS }
        });
    }
}

impl EffectBehavior for Yami {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(capture_world());
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age < BRANCH_TICKS {
                self.branch(context, recipient, age, &mut operations)?;
            }
        }
        self.missiles(context, &mut operations);
        self.sprites(&mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = context.recipients_done(&SPACING, BRANCH_TICKS)?
            && self.missiles.is_empty()
            && self.sprites.is_empty();
        Ok(Flow::until(done))
    }
}
