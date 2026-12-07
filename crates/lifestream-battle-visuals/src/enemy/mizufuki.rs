//! Defines MIZUFUKI, a stream of water balls from the acting enemy that raises a fountain at each recipient.
//!
//! Waterball plays [`MIZUFUKI`](crate::enemy::mizufuki::MIZUFUKI) (enemy effect `0x4a`).
//! [`Mizufuki`] runs a branch for each result recipient, starting four ticks apart, and simulates
//! every child of the cast. Children draw one-tick clips in world axes.
//!
//! # Timeline
//!
//! Ages are branch ages unless stated otherwise.
//!
//! | Age | Operations |
//! | --- | --- |
//! | Invocation 0 | Darkens the arena toward black: stage fade `(0xc00 << 16) / 10` per tick, read `>> 16`, to `0xc00`. |
//! | 0 | Saves the acting enemy's attachment selector 8 point as the source and the recipient's attachment selector 0 point as the target. Saves the step `v`: the source-to-target direction normalized to Q12, times 1000, `>> 12`. Saves the arrival age `n = trunc(dz / v.z)`, or 1 when `v.z` is zero. Plays sound `0xeb` at the source. Starts the `HASSYA` flash at the source. |
//! | 0..=4 | Starts eight stream balls. |
//! | 10..=17 | Starts a `JO_C05` splash on a vertical circle around the recipient's attachment selector 0 point. |
//! | 15 | Starts the fountain at the recipient's attachment selector 0 X/Z on the floor; plays sound `0x1be` at the recipient. |
//! | 55 | Reveals the recipient's result. |
//! | 70 | Ends the branch. |
//! | Invocation 70 | Brings the arena back over 10 ticks. |
//!
//! # Children
//!
//! Children draw first and then move. Mesh controls and sprite grays follow
//! [`color::modulation`] and [`gray`]; every sprite has gray 128 unless stated.
//!
//! | Child | Ages | Drawing |
//! | --- | --- | --- |
//! | `HASSYA` flash | 0..=7 | Group `a` at Q12 scale `0x2000`. |
//! | Stream ball | 0..=19 | `DOKU1` group 0 at Q12 scale `0x1000 + 200 * s`. Then moves by `v`. |
//! | `BAKU1` impact | 0..=11 | Group `a` at Q12 scale `0x3000`. |
//! | `JO_C05` splash | 0..=7 | Group `a` at Q12 scale `0x3000`. |
//! | Fountain | 0..=44 | `NEMOTO` at native Y 400 below its floor point, turned by `64 * a` about native Y, Q12 scale `0x5000`, control `8 * e`. |
//! | `DOKU2` spray | 0..=15 | Group `a` at Q12 scale `0x2000`. Then moves by its velocity. |
//! | Spiral | 0..=15 | `SNOW2` or `TAMA` group 0 at Q12 scale `0x1000`, at native offset `(sin(t) * r >> 12, 0, cos(t) * r >> 12)`. Then rises by native Y 200; `t` gains `0x100` and `r` gains 100. |
//! | Droplet | 0..=19 | `TAMA` group 0 at Q12 scale `0x800`, gray 128 on ages 0..=12 and `16 * (20 - a)` after. Then moves by its velocity; the Y velocity gains 10. |
//!
//! Stream ball `i` of branch age `k` starts at the source plus
//! `trunc(v * (7 - i) / 8)` with size `s = (5 - k) * 8 - i`. After its move a
//! ball whose age equals `n` ends; ball 0 then starts a `BAKU1` impact at the
//! recipient's attachment selector 0 point plus independent native offsets in
//! `[-400, 399]`. Every ball ends at age 20.
//!
//! Splash `j = k - 10` sits at the recipient's point plus native
//! `(cos(u) * 600 >> 12, sin(u) * 600 >> 12, 0)`, `u = 0x200 * j - 0x400`.
//!
//! The fountain control `e` starts at 0; after its draw it rises by 1 on ages
//! 0..=15 and falls by 1 on ages 30..=44. After its draws of ages 0..=36 the
//! fountain starts at its floor point:
//!
//! - two `DOKU2` sprays with native velocity `(sin(w) * 70 >> 12, -180,
//!   cos(w) * 70 >> 12)`, `w = 192 * a` and `192 * a + 0x800`;
//! - a spiral with random angle `t`, radius `r = 0` and a random choice of
//!   `SNOW2` or `TAMA`;
//! - two droplets with native velocity `(sin(t) * 120 >> 12, -100 - random %
//!   100, cos(t) * 120 >> 12)` for random angles `t`.
//!
//! # Differences
//!
//! - The original keeps the arrival age, the impact recipient and the
//!   fountain control `e` in values that every recipient branch shares, so a
//!   later branch changes them for earlier ones. Each branch keeps its own
//!   values (shared state between recipient branches).
//! - The children update in creation order. The original updates them in
//!   callback slot order, which can differ when a slot is reused (slot order).

use super::frames::continued;
use super::re_do::{capture_world, clip, gray, sprite};
use crate::native::native;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Q12Vec3, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAssetId, PointSelection,
        SoundRecipe, SpriteAssetId,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares MIZUFUKI's mesh, sprite banks and its dispatch entry.
///
/// The mesh descriptor has multiplier 25 and flags `0x00b1` (additive).
/// Sprite descriptors have flags `0x2a39` (additive); palette rows are the
/// packed palette `>> 6` minus the texture's palette origin 480. Files that
/// the effect directory lacks load from the battle directory. `SNOW1` and
/// `MIZU` load in the original but never draw.
pub(crate) static MIZUFUKI: EffectScript = EffectScript {
    name: "mizufuki",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                FOUNTAIN.0,
                "ff7/data/battle/nemoto.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        bank(
            FLASH,
            "ff7/data/battle/special/mizufuki/hassya.s",
            "ff7/data/battle/doku03.tex",
            8,
        ),
        bank(BALL, "ff7/data/battle/special/mizufuki/doku1.s", DOKU00, 12),
        bank(
            SPRAY,
            "ff7/data/battle/doku2.s",
            "ff7/data/battle/special/mizufuki/doku01.tex",
            16,
        ),
        bank(
            IMPACT,
            "ff7/data/battle/special/mizufuki/baku1.s",
            "ff7/data/battle/special/mizufuki/doku02.tex",
            12,
        ),
        // The splash table has no texture of its own and draws from stage page `seffect3`.
        bank(
            SPLASH,
            "ff7/data/battle/special/mizufuki/jo_c05.s",
            "ff7/data/battle/seffect3.tex",
            8,
        ),
        bank(SNOW, "ff7/data/battle/special/mizufuki/snow2.s", DOKU00, 1),
        bank(DROP, "ff7/data/battle/special/mizufuki/tama.s", DOKU00, 1),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Names the texture of the stream, `SNOW2` and `TAMA` banks.
const DOKU00: &str = "ff7/data/battle/special/mizufuki/doku00.tex";

/// Declares the sprite bank `bank` with `groups` groups and its palette row.
const fn bank(
    bank: Bank,
    table: &'static str,
    texture: &'static str,
    groups: usize,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: bank.palette,
        ..SpriteSource::new(
            bank.asset.0,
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

/// Pairs a sprite bank with its palette row.
#[derive(Clone)]
struct Bank {
    /// Sprite bank identity.
    asset: SpriteAssetId,
    /// Palette row: packed palette `>> 6` minus 480.
    palette: u8,
}

/// Identifies the `NEMOTO` fountain mesh.
const FOUNTAIN: MeshAssetId = MeshAssetId(0);
/// Identifies the `HASSYA` flash bank: packed palette `0x7a08 >> 6 = 488` gives row 8.
const FLASH: Bank = Bank {
    asset: SpriteAssetId(0),
    palette: 8,
};
/// Identifies the `DOKU1` stream bank: packed palette `0x7808 >> 6 = 480` gives row 0.
const BALL: Bank = Bank {
    asset: SpriteAssetId(1),
    palette: 0,
};
/// Identifies the `DOKU2` spray bank: packed palette `0x7848 >> 6 = 481` gives row 1.
const SPRAY: Bank = Bank {
    asset: SpriteAssetId(2),
    palette: 1,
};
/// Identifies the `BAKU1` impact bank: packed palette `0x7888 >> 6 = 482` gives row 2.
const IMPACT: Bank = Bank {
    asset: SpriteAssetId(3),
    palette: 2,
};
/// Identifies the `JO_C05` splash bank: packed palette `0x7cc7 >> 6 = 499` gives row 19.
const SPLASH: Bank = Bank {
    asset: SpriteAssetId(4),
    palette: 19,
};
/// Identifies the `SNOW2` spiral bank: packed palette `0x7988 >> 6 = 486` gives row 6.
const SNOW: Bank = Bank {
    asset: SpriteAssetId(5),
    palette: 6,
};
/// Identifies the `TAMA` spiral and droplet bank: packed palette `0x7908 >> 6 = 484` gives row 4.
const DROP: Bank = Bank {
    asset: SpriteAssetId(6),
    palette: 4,
};

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 70;
/// Defines the branch age that starts the fountain.
const FOUNTAIN_AGE: u32 = 15;
/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 55;
/// Defines the stage fade target, Q12.
const FADE_LEVEL: i64 = 0xc00;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 10;
/// Defines the invocation age that starts the stage fade back.
const FADE_BACK_AGE: u32 = 70;
/// Defines the flash lifetime, one tick per `HASSYA` group.
const FLASH_TICKS: i32 = 8;
/// Defines the longest stream ball lifetime.
const BALL_TICKS: i32 = 20;
/// Defines the impact lifetime, one tick per `BAKU1` group.
const IMPACT_TICKS: i32 = 12;
/// Defines the splash lifetime, one tick per `JO_C05` group.
const SPLASH_TICKS: i32 = 8;
/// Defines the fountain lifetime.
const FOUNTAIN_TICKS: i32 = 45;
/// Defines the spray lifetime, one tick per `DOKU2` group.
const SPRAY_TICKS: i32 = 16;
/// Defines the spiral lifetime.
const SPIRAL_TICKS: i32 = 16;
/// Defines the droplet lifetime.
const DROP_TICKS: i32 = 20;

/// Plays every recipient branch and every child of the cast.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Mizufuki {
    /// Saved geometry of each started recipient branch.
    lines: Vec<Option<Line>>,
    /// Live flashes: native point and age.
    flashes: Vec<(IVec3, i32)>,
    /// Live stream balls.
    balls: Vec<Ball>,
    /// Live sprites that hold their point: bank, native point and age.
    bursts: Vec<(Bank, IVec3, i32)>,
    /// Live fountains.
    fountains: Vec<Fountain>,
    /// Live sprays and droplets.
    drops: Vec<Drop>,
    /// Live spirals.
    spirals: Vec<Spiral>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Mizufuki = Mizufuki {
    lines: Vec::new(),
    flashes: Vec::new(),
    balls: Vec::new(),
    bursts: Vec::new(),
    fountains: Vec::new(),
    drops: Vec::new(),
    spirals: Vec::new(),
};

/// Stores the geometry a recipient branch saves on its age 0.
#[derive(Clone)]
struct Line {
    /// Native source point.
    source: IVec3,
    /// Native stream step `v` per tick.
    step: IVec3,
    /// Arrival age `n`.
    arrival: i32,
}

/// Stores a stream ball.
#[derive(Clone)]
struct Ball {
    /// Recipient whose point the impact samples.
    recipient: usize,
    /// Native position.
    position: IVec3,
    /// Native step per tick.
    step: IVec3,
    /// Size `s`.
    size: i32,
    /// Ball index `i`; ball 0 starts the impact.
    index: i32,
    /// Arrival age `n`.
    arrival: i32,
    /// Ball age.
    age: i32,
    /// Continuity key, unique per recipient, birth age and index.
    key: u16,
}

/// Stores a fountain.
#[derive(Clone)]
struct Fountain {
    /// Native floor point.
    point: IVec3,
    /// Fountain control `e`.
    control: i32,
    /// Fountain age.
    age: i32,
}

/// Stores a `DOKU2` spray or a `TAMA` droplet.
#[derive(Clone)]
struct Drop {
    /// Selects a spray when true and a droplet otherwise.
    spray: bool,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Child age.
    age: i32,
}

/// Stores a spiral.
#[derive(Clone)]
struct Spiral {
    /// Selects `SNOW2` when true and `TAMA` otherwise.
    snow: bool,
    /// Native floor point; its Y falls by 200 per tick.
    point: IVec3,
    /// Native angle `t`, `0x1000` per turn.
    angle: i32,
    /// Native radius `r`.
    radius: i32,
    /// Spiral age.
    age: i32,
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

impl Mizufuki {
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
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .context("mizufuki requires the acting actor's attachment selector 8")?;
            let target = recipient_point(context, recipient)
                .context("mizufuki requires the recipient's attachment selector 0")?;
            let delta = target - source;
            // The original normalizes to Q12, scales by 1000 and shifts right by 12.
            let unit = Q12Vec3::from_vec3_trunc(delta.as_vec3().normalize_or_zero()).0;
            let step: IVec3 = Q12Vec3(unit).scale(1000);
            let arrival = if step.z == 0 { 1 } else { delta.z / step.z };
            if self.lines.len() <= recipient {
                self.lines.resize(recipient + 1, None);
            }
            if let Some(line) = self.lines.get_mut(recipient) {
                *line = Some(Line {
                    source,
                    step,
                    arrival,
                });
            }
            self.flashes.push((source, 0));
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0xeb,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let Some(line) = self.lines.get(recipient).cloned().flatten() else {
            return Ok(());
        };
        if age < 5 {
            for index in 0..8 {
                self.balls.push(Ball {
                    recipient,
                    // Integer division truncates toward zero on each axis.
                    position: line.source + line.step * (7 - index) / 8,
                    step: line.step,
                    size: (5 - age as i32) * 8 - index,
                    index,
                    arrival: line.arrival,
                    age: 0,
                    // Eight balls start on each of the ages 0..5 per recipient.
                    key: (recipient * 40 + age as usize * 8) as u16 + index as u16,
                });
            }
        }
        let splash = (10..18)
            .contains(&age)
            .then(|| recipient_point(context, recipient))
            .flatten();
        if let Some(point) = splash {
            let angle = (age as i32 - 10) * 0x200 - 0x400;
            let offset = IVec3::new(
                TRIG.cos(Angle(angle)).mul(600),
                TRIG.sin(Angle(angle)).mul(600),
                0,
            );
            self.bursts.push((SPLASH, point + offset, 0));
        }
        if age == FOUNTAIN_AGE {
            if let Some(point) = recipient_point(context, recipient) {
                self.fountains.push(Fountain {
                    point: IVec3::new(point.x, 0, point.z),
                    control: 0,
                    age: 0,
                });
            }
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x1be,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
        }
        if age == REVEAL_AGE {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(())
    }

    /// Draws the flashes and the stream balls, moves the balls and starts their impacts.
    fn stream(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        for (point, age) in &mut self.flashes {
            operations.push(sprite(
                FLASH.asset,
                FLASH.palette,
                *age as usize,
                *point,
                0.0,
                0x2000,
                0,
                gray(128),
            ));
            *age += 1;
        }
        self.flashes.retain(|(_, age)| *age < FLASH_TICKS);
        let mut impacts = Vec::new();
        for ball in &mut self.balls {
            operations.push(continued(
                sprite(
                    BALL.asset,
                    BALL.palette,
                    0,
                    ball.position,
                    0.0,
                    0x1000 + 200 * ball.size,
                    0,
                    gray(128),
                ),
                ball.key,
            ));
            ball.position += ball.step;
            if ball.age == ball.arrival {
                if ball.index == 0 {
                    impacts.push(ball.recipient);
                }
                // An arrived ball ends; the age past the lifetime drops it below.
                ball.age = BALL_TICKS;
                continue;
            }
            ball.age += 1;
        }
        self.balls.retain(|ball| ball.age < BALL_TICKS);
        for recipient in impacts {
            if let Some(point) = recipient_point(context, recipient) {
                let jitter = IVec3::new(
                    context.random.random_range(0..800) - 400,
                    context.random.random_range(0..800) - 400,
                    context.random.random_range(0..800) - 400,
                );
                self.bursts.push((IMPACT, point + jitter, 0));
            }
        }
        for (bank, point, age) in &mut self.bursts {
            operations.push(sprite(
                bank.asset,
                bank.palette,
                *age as usize,
                *point,
                0.0,
                0x3000,
                0,
                gray(128),
            ));
            *age += 1;
        }
        self.bursts.retain(|(bank, _, age)| {
            *age < if bank.asset == SPLASH.asset {
                SPLASH_TICKS
            } else {
                IMPACT_TICKS
            }
        });
    }

    /// Draws the fountains and their descendants and starts new descendants.
    fn fountain(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        for fountain in &mut self.fountains {
            let age = fountain.age;
            operations.push(clip(
                FOUNTAIN,
                fountain.point + IVec3::new(0, 400, 0),
                Some(euler_yxz(IVec3::new(0, 64 * age, 0))),
                Vec3::splat(0x5000 as f32),
                color::keep(color::modulation(8 * fountain.control)),
            ));
            if age < 37 {
                for side in 0..2 {
                    let heading = 192 * age + 0x800 * side;
                    self.drops.push(Drop {
                        spray: true,
                        position: fountain.point,
                        velocity: IVec3::new(
                            TRIG.sin(Angle(heading)).mul(70),
                            -180,
                            TRIG.cos(Angle(heading)).mul(70),
                        ),
                        age: 0,
                    });
                }
                let angle = context.random.random_range(0..0x1000);
                let snow = context.random.random_range(0..2) == 0;
                self.spirals.push(Spiral {
                    snow,
                    point: fountain.point,
                    angle,
                    radius: 0,
                    age: 0,
                });
                for _ in 0..2 {
                    let heading = context.random.random_range(0..0x1000);
                    let rise = context.random.random_range(0..100);
                    self.drops.push(Drop {
                        spray: false,
                        position: fountain.point,
                        velocity: IVec3::new(
                            TRIG.sin(Angle(heading)).mul(120),
                            -100 - rise,
                            TRIG.cos(Angle(heading)).mul(120),
                        ),
                        age: 0,
                    });
                }
            }
            if age < 16 {
                fountain.control += 1;
            }
            if age > 29 {
                fountain.control -= 1;
            }
            fountain.age += 1;
        }
        self.fountains
            .retain(|fountain| fountain.age < FOUNTAIN_TICKS);
        for drop in &mut self.drops {
            if drop.spray {
                operations.push(sprite(
                    SPRAY.asset,
                    SPRAY.palette,
                    drop.age as usize,
                    drop.position,
                    0.0,
                    0x2000,
                    0,
                    gray(128),
                ));
                drop.position += drop.velocity;
            } else {
                let color = if drop.age < 13 {
                    gray(128)
                } else {
                    gray(16 * (20 - drop.age))
                };
                operations.push(sprite(
                    DROP.asset,
                    DROP.palette,
                    0,
                    drop.position,
                    0.0,
                    0x800,
                    0,
                    color,
                ));
                drop.position += drop.velocity;
                drop.velocity.y += 10;
            }
            drop.age += 1;
        }
        self.drops
            .retain(|drop| drop.age < if drop.spray { SPRAY_TICKS } else { DROP_TICKS });
        for spiral in &mut self.spirals {
            let bank = if spiral.snow { SNOW } else { DROP };
            let offset = IVec3::new(
                TRIG.sin(Angle(spiral.angle)).mul(spiral.radius),
                0,
                TRIG.cos(Angle(spiral.angle)).mul(spiral.radius),
            );
            operations.push(sprite(
                bank.asset,
                bank.palette,
                0,
                spiral.point + offset,
                0.0,
                0x1000,
                0,
                gray(128),
            ));
            spiral.point.y -= 200;
            spiral.angle += 0x100;
            spiral.radius += 100;
            spiral.age += 1;
        }
        self.spirals.retain(|spiral| spiral.age < SPIRAL_TICKS);
    }

    /// Reports whether every child has finished.
    fn idle(&self) -> bool {
        self.flashes.is_empty()
            && self.balls.is_empty()
            && self.bursts.is_empty()
            && self.fountains.is_empty()
            && self.drops.is_empty()
            && self.spirals.is_empty()
    }
}

impl EffectBehavior for Mizufuki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
            operations.push(capture_world());
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            FADE_LEVEL,
                            FADE_TICKS,
                            FADE_BACK_AGE,
                            FADE_TICKS,
                            RampTop::Peak,
                        )
                        .weights(FADE_BACK_AGE + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age < BRANCH_TICKS {
                self.branch(context, recipient, age, &mut operations)?;
            }
        }
        self.stream(context, &mut operations);
        self.fountain(context, &mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        let done = context.recipients_done(&SPACING, BRANCH_TICKS)? && self.idle();
        Ok(Flow::until(done))
    }
}
