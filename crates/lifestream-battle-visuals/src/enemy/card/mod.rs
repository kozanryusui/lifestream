//! Defines the card effects: a three-card prelude followed by a suit-specific finish.
//!
//! The attacks Spade, Heart, Club, Diamond and Joker and the attacks Emperor,
//! Hidden One, Star, Sun and World play these effects. [`Card`] runs the same
//! prelude for every selector, then starts its [`Finish`] on owner age 90.
//! Both act on the first result recipient, the lowest selected target. Sounds
//! at the recipients' center and HEART2's contraction use every recipient.
//!
//! | Script | Effect | Finish |
//! | --- | --- | --- |
//! | [`SPADE1`](crate::enemy::card::scripts::SPADE1) | `0x2e` | Common impact `0x15` at the first recipient. |
//! | [`HEART1`](crate::enemy::card::scripts::HEART1) | `0x2f` | `seffect1` sparkles over the first recipient. |
//! | [`CLUB1`](crate::enemy::card::scripts::CLUB1) | `0x30` | The `QUEIK` rock below the first recipient. |
//! | [`DIA1`](crate::enemy::card::scripts::DIA1) | `0x31` | Coins and hit and glow sprites (see `dia1`). |
//! | [`JOKER1`](crate::enemy::card::scripts::JOKER1) | `0x32` | The `5DETHDAT` model at the first recipient. |
//! | [`SPADE2`](crate::enemy::card::scripts::SPADE2) | `0x33` | `seffect1` sparkles of the next atlas row. |
//! | [`HEART2`](crate::enemy::card::scripts::HEART2) | `0x34` | Remove's sheets, quads, mesh and contraction (see [`Dejon`]). |
//! | [`CLUB2`](crate::enemy::card::scripts::CLUB2) | `0x35` | Beams, stones and sparks under a darkened arena (see `club2`). |
//! | [`DIA2`](crate::enemy::card::scripts::DIA2) | `0x36` | The `SAILESS` mesh in front of the first recipient (see `dia2`). |
//! | [`JOKER2`](crate::enemy::card::scripts::JOKER2) | `0x37` | `STOP` signs and `HARI` hands in front of the first recipient (see `joker2`). |
//!
//! # Prelude timeline
//!
//! | Owner age | Operations |
//! | --- | --- |
//! | 0 | Saves the acting enemy's attachment 10 raised by native `0xe0` and its native yaw. |
//! | 2 | Starts the pivot card at the saved point; plays sound `0x1d5` there. |
//! | 24 | Starts the camera card; plays sound `0x1d6` at the stereo center. |
//! | 72 | Starts the flyer toward the first recipient; plays sound `0x1d7` at that recipient. |
//! | 78 | CLUB2 only: darkens the arena toward black (see below). |
//! | 82 | Plays common impact `0x18` at the first recipient, mirrored (`0x118`) when the flyer is right of the screen center, and sound `0x1d8` there. |
//! | 90 | Starts the finish. |
//!
//! The flyer draws its first twelve ages with the card descriptor at control
//! `0x80`, then control `0x80 - 0x10 * (age - 12)`. Scripts with a second,
//! additive card descriptor (HEART1, CLUB1, DIA1, JOKER1) draw those later
//! ages with it. A static-mesh control `c` below `0x80` scales the mesh RGB by
//! `2 * c / 255`; with the inverse flag `0x80` a Q12 control word `w` scales it
//! by `(255 - (w >> 4)) / 255`.
//!
//! CLUB2's stage fade is black at Q12 weight `(age - 77) * 0x155` on owner
//! ages 78..=89, `0x1000` on 90..=141 and `0x1000 - (age - 141) * 0x200` on
//! 142..=149; it ends on age 150. The arena mixes by `min(fade >> 4, 255) / 255`.
//!
//! # Finish timelines
//!
//! Finish ages count from owner age 90.
//!
//! - SPADE1: on finish age 0 plays common impact `0x15` at the first
//!   recipient, mirrored (`0x115`) when the saved yaw is in `0x400..=0xbff`,
//!   and sound `0xe3` there. Reveals the first recipient on finish age 1 and
//!   ends after finish age 5.
//! - HEART1 and SPADE2: plays sound `0x06` (HEART1) or `0x08` (SPADE2) at the
//!   recipients' center. On finish ages `0..=29` spawns two sparkles at model
//!   points of the first recipient, each with native `±250` jitter and a random
//!   Q12 scale `0x1000..0x2000`; a cursor advances by `1 + (random & 3)` points
//!   before each birth. Reveals the first recipient on finish age 29. Each
//!   sparkle draws nine frames of a 32-texel `seffect1` atlas row: V 0 with
//!   palette row 0 (HEART1, word `0x7807 >> 6 = 480`) or V 64 with palette
//!   row 5 (SPADE2, word `0x7947 >> 6 = 485`).
//! - CLUB1: plays sound `0x47` at the recipients' center and starts the
//!   `QUEIK` rock below the first recipient (see [`crate::magic::rock`]);
//!   reveals the first recipient on finish age 14.
//! - JOKER1: on finish age 1 captures the first recipient's attachment 10 and
//!   facing and shows the `5DETHDAT` model there; plays sound `0x1a4` there on
//!   finish age 17; the model ends on finish age 32 and fades out; reveals the
//!   first recipient on finish age 36 and ends after finish age 49.
//! - HEART2: with `r = min(extent + 0xe0, 0x76c)` of the first recipient,
//!   plays Remove with sheet scale `r * 4096 / 560`, quad radius
//!   `r * 5000 / 1295` and 32 quad draws from the `HEART22` page. Sound `0x4f`
//!   pans to the recipients' center; missed recipients reveal with a visual
//!   result on finish age 20.
//!
//! # Packed color
//!
//! The workers that set a [packed color](crate#packed-color) (the `CLUB2`
//! `KUEISA` mesh and the `JOKER2` extra hands) set black, so every card and
//! finish mesh mixes toward black by its control.
//!
//! # Differences
//!
//! - The game queues no visual result for recipients other than the first.
//!   Lifestream reveals them together with the first recipient (behavior of
//!   recipients the original does not address, category b).

mod club2;
mod dia1;
mod dia2;
mod joker2;
mod prelude;
mod scripts;

/// Supplies the card effect scripts for dispatch.
pub(crate) use scripts::{
    CLUB1, CLUB2, DIA1, DIA2, HEART1, HEART2, JOKER1, JOKER2, SPADE1, SPADE2,
};

use super::host_quads;
use crate::magic::{self, Dejon, DejonShape};
use crate::native::{native, world};
use lifestream_battle::authoring::behavior::Timeline;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ModelAssetId,
        ModelRecipe, ModelSlot, PointSelection, SoundPlacement, SoundRecipe,
    },
    BATTLE_SCALE,
};

use prelude::{CARD, FLYER_HIT_AGE};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::borrow::Cow;

const CAMERA_CARD_SOUND: u16 = 0x1d6;

/// Identifies the world-axis frame at the world origin, captured on owner age 0.
///
/// Slot 0 stays free for the frame of HEART2's Remove parts.
pub(super) const WORLD: usize = 1;

/// Identifies JOKER1's frame at the first recipient's attachment 10.
const RECIPIENT: usize = 2;

/// Identifies the additive card descriptor of scripts with two card descriptors.
const FADING_CARD: MeshAssetId = MeshAssetId(1);

/// Identifies CLUB1's `QUEIK` rock.
const ROCK: MeshAssetId = MeshAssetId(2);

/// Defines the owner age that starts the pivot card.
const PIVOT_AGE: u32 = 2;

/// Defines the owner age that starts the camera card.
const CAMERA_AGE: u32 = 24;

/// Defines the owner age on which CLUB2 starts darkening the arena.
const CLUB2_FADE_AGE: u32 = 78;

/// Defines the owner age that starts the flyer.
const FLYER_AGE: u32 = 72;

/// Defines the owner age that starts the finish.
const FINISH_AGE: u32 = 90;

/// Defines the owner age after the flyer's last draw at owner age 92.
const PRELUDE_END: u32 = FLYER_AGE + 21;

/// Defines the flyer age on which scripts with two card descriptors switch to the additive one.
const FADE_AGE: usize = 12;

/// Plays the card prelude and the finish of a card effect.
///
/// Action bindings must supply at least one result recipient and an acting
/// actor with attachment 10.
#[derive(Clone)]
struct Card {
    /// Native point of the acting enemy's attachment 10 raised by `0xe0`, saved on owner age 0.
    source: Option<IVec3>,
    /// Native yaw of the acting enemy in `0x1000` units per turn, saved on owner age 0.
    yaw: i32,
    /// Native flyer point on its hitmark age, saved on owner age 72.
    hit_point: Option<IVec3>,
    /// Operations that start on later owner ages, paired with that age.
    pending: Timeline,
    /// Suit-specific finish state.
    finish: Finish,
}

/// Selects a card effect's finish and holds its state.
#[derive(Clone)]
enum Finish {
    /// Effect `0x2e`: an impact at the first recipient, mirrored for a saved yaw in `0x400..=0xbff`.
    Spade1,
    /// Effects `0x2f` and `0x33`: sparkles over the first recipient's model points.
    Sparkle {
        /// Sound played at the recipients' center when the finish starts.
        sound: u16,
        /// Palette row of the sparkle atlas.
        palette: u8,
        /// Model-point cursor of the first recipient; starts at zero.
        cursor: usize,
        /// Reports whether the script declares the additive card descriptor.
        paired: bool,
    },
    /// Effect `0x30`: the `QUEIK` rock below the first recipient.
    Club1,
    /// Effect `0x32`: the `5DETHDAT` model at the first recipient.
    Joker1,
    /// Effect `0x31`: coins and sprites at the first recipient.
    Dia1(dia1::Dia1),
    /// Effect `0x36`: the `SAILESS` mesh in front of the first recipient.
    Dia2,
    /// Effect `0x37`: signs and hands in front of the first recipient.
    Joker2,
    /// Effect `0x34`: Remove's parts sized by the first recipient; built on finish age 0.
    Heart2(Option<Dejon>),
    /// Effect `0x35`: beams, stones and sparks under a darkened arena.
    Club2(club2::Club2),
}

impl Card {
    /// Builds the start state of a card effect with `finish`.
    const fn new(finish: Finish) -> Self {
        Self {
            source: None,
            yaw: 0,
            hit_point: None,
            pending: Timeline::new(),
            finish,
        }
    }

    /// Reports whether the script declares the additive card descriptor.
    fn paired(&self) -> bool {
        match &self.finish {
            Finish::Club1 | Finish::Joker1 | Finish::Dia1(_) => true,
            Finish::Sparkle { paired, .. } => *paired,
            _ => false,
        }
    }

    /// Starts the prelude operations of owner age `age`.
    fn prelude(&mut self, context: &mut EffectContext, age: u32) -> Result<()> {
        match age {
            0 => {
                let source = context
                    .source
                    .as_ref()
                    .context("card effects need the acting actor")?;
                let point = source
                    .attachments
                    .get(10)
                    .cloned()
                    .flatten()
                    .context("card effects need the acting actor's attachment 10")?;
                // The saved point is raised by native 0xe0.
                self.source = Some(native(point) - IVec3::new(0, 0xe0, 0));
                self.yaw = native_yaw(source.rotation);
                context
                    .branch(Some(0), 0)
                    .start(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(WORLD),
                        origin: EffectAnchor::INVOCATION,
                        // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                        axes: Vec3::ZERO,
                        heading: FrameHeading::Direction(Vec3::Z),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }))?;
            }
            PIVOT_AGE => {
                let source = self.source.context("card source is unsaved")?;
                let base_y = context
                    .source
                    .as_ref()
                    .map_or(0, |source| native(source.placement).y);
                let pivot = prelude::pivot(source, self.yaw, base_y);
                let mut branch = context.branch(Some(0), 0);
                branch.start(pivot)?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x1d5,
                    EffectAnchor::frame(WORLD, world(source)).unshifted(),
                )))?;
            }
            CLUB2_FADE_AGE if matches!(self.finish, Finish::Club2(_)) => {
                context
                    .branch(Some(0), 0)
                    .start(EffectOperation::ArenaFade {
                        recipe: ArenaFadeRecipe {
                            samples: Cow::Owned(
                                (CLUB2_FADE_AGE..150)
                                    .map(|age| {
                                        // The Q12 fade rises by 0x155 on ages 78..=89, holds 0x1000
                                        // through 141 and falls by 0x200 on ages 142..=149.
                                        let fade = match age {
                                            0..90 => (age - CLUB2_FADE_AGE + 1) as i32 * 0x155,
                                            90..142 => 0x1000,
                                            _ => 0x1000 - (age - 141) as i32 * 0x200,
                                        };
                                        color::stage_weight(fade)
                                    })
                                    .collect(),
                            ),
                            color: Vec3::ZERO,
                        },
                        target: ArenaTarget::Modulate,
                    })?;
            }
            CAMERA_AGE => {
                let mut branch = context.branch(Some(0), 0);
                branch.start(prelude::camera())?;
                branch.start(EffectOperation::sound(SoundRecipe::center(
                    CAMERA_CARD_SOUND,
                )))?;
            }
            FLYER_AGE => {
                let target = context
                    .recipient_points
                    .first()
                    .and_then(|point| point.as_ref())
                    .map(|point| native(point.position))
                    .context("card effects need the first recipient's attachment")?;
                let camera = context
                    .camera
                    .as_ref()
                    .context("card effects need the battle camera")?;
                let flyer = prelude::flyer(target, camera);
                let mut branch = context.branch(Some(0), 0);
                if let Some(flyer) = flyer {
                    self.hit_point = Some(flyer.hit_point);
                    let samples = flyer.samples;
                    if self.paired() {
                        let (first, rest) = samples.split_at(FADE_AGE.min(samples.len()));
                        branch.start(world_clip(CARD, first.to_vec()))?;
                        self.pending.at(
                            FLYER_AGE + FADE_AGE as u32,
                            Some(0),
                            world_clip(FADING_CARD, rest.to_vec()),
                        );
                    } else {
                        branch.start(world_clip(CARD, samples))?;
                    }
                }
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x1d7,
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                )))?;
            }
            _ if age == FLYER_AGE + FLYER_HIT_AGE => {
                if let Some(point) = self.hit_point {
                    let mirror = context
                        .camera
                        .as_ref()
                        .is_some_and(|camera| prelude::right_of_center(point, camera));
                    let mut branch = context.branch(Some(0), 0);
                    branch.start(hitmark(0x18, mirror))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x1d8,
                        EffectAnchor::frame(WORLD, world(point)).unshifted(),
                    )))?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Starts the finish operations of finish age `age` and reports whether the finish has ended.
    fn finish(&mut self, context: &mut EffectContext, age: u32) -> Result<bool> {
        let now = context.age;
        let yaw = self.yaw;
        match &mut self.finish {
            Finish::Dia1(dia1) => dia1.tick(context, age, now, &mut self.pending),
            Finish::Dia2 => dia2::tick(context, age, now, &mut self.pending),
            Finish::Joker2 => joker2::tick(context, age, now, &mut self.pending),
            Finish::Club2(club2) => club2.tick(context, age, now, &mut self.pending),
            Finish::Heart2(dejon) => {
                if age == 0 {
                    // With r = min(extent + 0xe0, 0x76c): P = r * 4096 / 560 and R = r * 5000 / 1295.
                    let reach = (FacingPose::first(context)?.extent + 0xe0).min(0x76c);
                    *dejon = Some(Dejon::new(
                        DejonShape {
                            sheet: Q12::ratio(reach, 560).0,
                            radius: (reach * 5000 / 1295).max(1),
                            quad_ticks: 32,
                        },
                        &scripts::HEART_STYLE,
                    ));
                }
                match dejon {
                    Some(dejon) => dejon.advance(context, age),
                    None => Ok(true),
                }
            }
            Finish::Spade1 => {
                let mut branch = context.branch(Some(0), 0);
                if age == 0 {
                    branch.start(hitmark(0x15, (0x400..0xc00).contains(&yaw)))?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0xe3,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )))?;
                }
                if age == 1 {
                    context.reveal_recipients()?;
                }
                Ok(age >= 5)
            }
            Finish::Sparkle {
                sound,
                palette,
                cursor,
                ..
            } => {
                let mut operations = Vec::new();
                if age == 0 {
                    operations.push(EffectOperation::sound(SoundRecipe {
                        sound: *sound,
                        placement: SoundPlacement::Recipients,
                    }));
                }
                if age < SPARKLE_TICKS {
                    let points = context
                        .recipient_points
                        .first()
                        .and_then(|point| point.as_ref())
                        .map_or(0, |point| point.points);
                    // A recipient without model points spawns no sparkles.
                    if points > 0 {
                        for _ in 0..2 {
                            // The cursor advances by 1 + (random & 3) points before each birth.
                            let step = 1 + context.random.random_range(0..4);
                            *cursor = (*cursor + step) % points;
                            operations.push(host_quads::sparkle(*cursor, *palette));
                        }
                    }
                }
                let mut branch = context.branch(Some(0), 0);
                branch.start_all(operations)?;
                if age == SPARKLE_TICKS - 1 {
                    context.reveal_recipients()?;
                }
                // The last sparkles draw nine frames.
                Ok(age >= SPARKLE_TICKS + 8)
            }
            Finish::Club1 => {
                if age == 0 {
                    let extent = context
                        .recipient_points
                        .first()
                        .cloned()
                        .flatten()
                        .context("club1 needs the first recipient's attachment")?
                        .extent;
                    // The extent converts back from Bevy units to native units.
                    let step = ((extent / BATTLE_SCALE) as i32 + 0xe0).min(0x76c) / 8;
                    let mut branch = context.branch(Some(0), 0);
                    branch.start(EffectOperation::sound(SoundRecipe {
                        sound: 0x47,
                        placement: SoundPlacement::Recipients,
                    }))?;
                    branch.start(magic::rock(step, ROCK))?;
                }
                if age == 14 {
                    context.reveal_recipients()?;
                }
                Ok(age >= 22)
            }
            Finish::Joker1 => {
                let mut branch = context.branch(Some(0), 0);
                match age {
                    1 => {
                        branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                            slot: FrameSlot(RECIPIENT),
                            origin: EffectAnchor::recipient(PointSelection::Attachment(10)),
                            axes: Vec3::ONE,
                            heading: FrameHeading::Facing,
                            offset: Vec3::ZERO,
                            reach: None,
                            floor: false,
                        }))?;
                        branch.start(EffectOperation::Model(ModelRecipe {
                            asset: ModelAssetId(0),
                            slot: ModelSlot(0),
                            // Termination on finish age 32 plus the 15-frame cleanup fade: 32 - 1 + 16.
                            ticks: 47,
                            anchor: EffectAnchor::frame(RECIPIENT, Vec3::ZERO),
                            vanish: 14,
                            ..ModelRecipe::DEFAULT
                        }))?;
                    }
                    17 => branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x1a4,
                        EffectAnchor::frame(RECIPIENT, Vec3::ZERO),
                    )))?,
                    36 => context.reveal_recipients()?,
                    _ => {}
                }
                Ok(age >= 49)
            }
        }
    }
}

/// Defines the sparkle emitter's spawning ages.
const SPARKLE_TICKS: u32 = 30;

impl EffectBehavior for Card {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        self.prelude(context, age)?;
        let done = match age.checked_sub(FINISH_AGE) {
            Some(finish_age) => self.finish(context, finish_age)?,
            None => false,
        };
        // Delayed clips start after this age's own operations, in schedule order.
        self.pending.start_due(context, age)?;
        let done = done && self.pending.is_empty();
        Ok(Flow::until(done && age >= PRELUDE_END))
    }
}

/// Builds common impact row `visual` at the branch recipient's attachment zero, mirrored as code bit `0x100` does.
fn hitmark(visual: u8, mirror: bool) -> EffectOperation {
    EffectOperation::ActorVisual(ActorVisual::Impact {
        visual,
        scale: 1.0,
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
        mirror,
    })
}

/// Holds the first recipient's placement for finishes drawn in front of it.
struct FacingPose {
    /// Native attachment 0 point when the finish starts.
    point: IVec3,
    /// Native base yaw in `0x1000` units per turn.
    yaw: i32,
    /// Native model extent.
    extent: i32,
}

impl FacingPose {
    /// Samples the first recipient's placement.
    fn first(context: &EffectContext) -> Result<Self> {
        let recipient = context
            .recipient_points
            .first()
            .cloned()
            .flatten()
            .context("card finishes need the first recipient's attachment")?;
        Ok(Self {
            point: native(recipient.position),
            yaw: native_yaw(recipient.rotation),
            // The extent converts from Bevy units to native units.
            extent: (recipient.extent / BATTLE_SCALE) as i32,
        })
    }

    /// Builds a world-space sample at native `distance` in front of the point, Z angle `angle` and Q12 `scale`.
    ///
    /// The position is `P + Ry(yaw) * (0, 0, -distance)` with Q12 matrix
    /// entries; the rotation is native Euler `(0, yaw, angle)`. A zero scale
    /// keeps one Q12 unit to stay invertible.
    fn sample(&self, distance: i32, angle: i32, scale: i32) -> MeshSample {
        let (sin, cos) = (
            Trig::F32Trunc.sin(Angle(self.yaw)),
            Trig::F32Trunc.sin(Angle(self.yaw + 0x400)),
        );
        let offset = IVec3::new(sin.mul(-distance), 0, cos.mul(-distance));
        let scale = if scale == 0 { 1 } else { scale };
        MeshSample {
            transform: Transform {
                translation: world(self.point + offset),
                rotation: euler_xyz(IVec3::new(0, self.yaw, angle)),
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            ..MeshSample::IDENTITY
        }
    }
}

/// Converts a Bevy facing to the native yaw in `0x1000` units per turn, in `0..0x1000`.
///
/// Bevy yaw about +Y is the negated native yaw.
fn native_yaw(rotation: Quat) -> i32 {
    let (yaw, _, _) = rotation.to_euler(EulerRot::YXZ);
    (Angle::units_from_radians(-yaw).round() as i32).rem_euclid(4096)
}

/// Builds a clip of mesh `mesh` from world-space samples.
fn world_clip(mesh: MeshAssetId, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor: EffectAnchor::frame(WORLD, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the display mix of a static-mesh request Q12 control word with the inverse flag `0x80`.
///
/// The RGB factor is `(255 - (word >> 4)) / 255` for `word >> 4` below `0x100`
/// and zero otherwise.
fn inverse_mix(word: i32) -> Vec4 {
    let level = word >> 4;
    let factor = if level < 0x100 {
        (255 - level) & 0xff
    } else {
        0
    };
    Vec4::new(0.0, 0.0, 0.0, 1.0 - factor as f32 / 255.0)
}
