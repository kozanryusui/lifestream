//! Defines HIKARI2's eye glow, blue screen flash and recipient hits.
//!
//! Eyesight, Smog Alert and Blue Light play [`HIKARI2`](crate::enemy::hikari2::HIKARI2) (enemy
//! effect `0x64`). [`Hikari2`] runs a branch for each result recipient, starting four ticks apart.
//! The branches share the stage fade, the blue overlay counter and the overlay workers, as the
//! original does.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the `HIKARI1` glow near attacker selector 9. |
//! | 2 | Clears the stage color to black, sets the stage fade to `0x1000` and freezes the party's status presentation. |
//! | 4 | Sets the stage fade to zero, starts the fade-in and ends the status freeze. |
//! | 20 | Starts the fade-out. |
//! | 30 | Reveals the recipient's result and plays sound `0x95` at the recipient. |
//! | 31..=34 | Starts two `HIT1` sprites near the recipient's current point each tick. |
//! | 40 | Ends the branch. |
//!
//! The effect start plays sound `0x6b` at attacker selector 9.
//!
//! # Fades and overlay
//!
//! - Fade-in: sets the blue counter `B` to 0 and its step to `trunc(255 / 15)
//!   = 17`, starts an overlay worker and fades the stage to `0x1000` over 15 ticks.
//! - Fade-out: sets `B` to 255 and the step to -17 and fades the stage to zero
//!   over 15 ticks. It starts no worker.
//! - Stage fade: a fade starts only when no other stage fade runs. It moves a
//!   Q16 accumulator from the current stage fade by `(target << 16 - start) /
//!   15` per tick and publishes its high word. The arena mixes toward black by
//!   [`color::stage_weight`].
//! - Overlay worker: draws the additive screen overlay `(0, 0, B & 0xff)`, then
//!   adds the step to `B` with signed 16-bit wrapping. It ends when `B` becomes
//!   exactly zero.
//!
//! Branches, overlay workers and stage fades run in registration order on each
//! tick, and a task runs on its registration tick. For a single recipient the
//! overlay draws `0, 17, ..., 255` on branch ages 4..=19 and `255, 238, ...,
//! 17` on ages 20..=34. With several recipients, every fade-in starts another
//! worker that adds the shared step, so `B` changes faster and the workers
//! draw stacked overlays.
//!
//! # Sprites
//!
//! | Sprite | Q12 scale | Raw gray | Groups | Palette row |
//! | --- | --- | --- | --- | --- |
//! | `HIKARI1` glow | `0x1800` | 128 | 6 | 0 (`0x7808 >> 6 = 480`, image row 480) |
//! | `HIT1` hit | `0x1800` | 64 | 8 | 0 (`0x7848 >> 6 = 481`, image row 481) |
//!
//! The hits sit at the recipient's selector 0 point plus native offsets in
//! `[-500, 499]` per axis.
//!
//! # Differences
//!
//! - The glow sits at native offset `(0, 0, 100)` from the source point turned
//!   by a heading and roll that the original reads from uninitialized values.
//!   Here both angles are zero.
//! - Task order follows registration order. The original runs tasks in pool
//!   slot order, which depends on the slots that other tasks leave free.
//! - With several recipients, the last fade-out can leave a worker whose `B`
//!   never becomes zero; the original then holds the action for about 65536
//!   ticks. Here such workers end when the last branch ends.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ArenaFadeRecipe, ArenaTarget, EffectAnchor,
        EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, StageCoincident,
        StageSelection, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares HIKARI2's sprite banks, overlay quad and its dispatch entry.
pub(crate) static HIKARI2: EffectScript = EffectScript {
    name: "hikari2",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            GLOW.0,
            "ff7/data/battle/special/hikari2/hikari1.s",
            SpriteTextures::Single("ff7/data/battle/special/hikari2/hikari1.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/hikari2/hit1.s",
                SpriteTextures::Single("ff7/data/battle/special/hikari2/hit1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the `HIKARI1` glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(0);
/// Selects the `HIT1` hit bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Selects the `HIT1` palette row: the single-palette `HIT1` image loads at row 481.
const HIT_PALETTE: u8 = 0;
/// Selects the blue overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(0);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;
/// Defines the duration of the stage fades and the overlay ramps in ticks.
const FADE_TICKS: i32 = 15;

/// Holds the precomputed shared presentation of a cast.
#[derive(Clone)]
struct Shared {
    /// Arena mix weight toward black for each tick from the effect start.
    fade: Vec<f32>,
    /// Overlay workers in registration order: birth tick and the blue byte of each draw.
    workers: Vec<(u32, Vec<u8>)>,
}

/// Plays recipient-spaced glows, the shared blue flash and stage fade, and the hits.
#[derive(Clone)]
struct Hikari2 {
    /// Shared presentation computed at the effect start.
    shared: Option<Shared>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Hikari2 = Hikari2 { shared: None };

/// Identifies a task of the shared simulation.
enum Task {
    /// Recipient branch with its age.
    Branch(u32),
    /// Overlay worker with its index in [`Shared::workers`].
    Worker(usize),
    /// Stage fade with its Q16 accumulator, step and remaining ticks.
    Fade(i32, i32, i32),
    /// Ended task.
    Done,
}

/// Simulates the branches, overlay workers and stage fades of `recipients` branches.
///
/// The simulation ends when the last branch ends and no stage fade runs.
fn simulate(recipients: u32) -> Shared {
    let last = 4 * recipients.saturating_sub(1) + BRANCH_TICKS;
    let mut tasks: Vec<Task> = Vec::new();
    let mut stage: i32 = 0;
    let mut blue: i16 = 0;
    let mut step: i16 = 0;
    let mut fading = false;
    let mut shared = Shared {
        fade: Vec::new(),
        workers: Vec::new(),
    };
    let mut tick = 0;
    while tick < last || fading {
        // The scheduler runs before the branches it registers.
        if tick % 4 == 0 && tick / 4 < recipients {
            tasks.push(Task::Branch(0));
        }
        let mut index = 0;
        while index < tasks.len() {
            let mut started: Vec<Task> = Vec::new();
            if let Some(task) = tasks.get_mut(index) {
                match task {
                    Task::Branch(age) => {
                        let mut target = None;
                        match *age {
                            2 => stage = 0x1000,
                            4 => {
                                stage = 0;
                                blue = 0;
                                step = (255 / FADE_TICKS) as i16;
                                shared.workers.push((tick, Vec::new()));
                                started.push(Task::Worker(shared.workers.len() - 1));
                                target = Some(0x1000);
                            }
                            20 => {
                                blue = 255;
                                step = -((255 / FADE_TICKS) as i16);
                                target = Some(0);
                            }
                            _ => {}
                        }
                        if let Some(target) = target.filter(|_| !fading) {
                            fading = true;
                            let start = stage << 16;
                            started.push(Task::Fade(
                                start,
                                ((target << 16) - start) / FADE_TICKS,
                                FADE_TICKS,
                            ));
                        }
                        *age += 1;
                        if *age == BRANCH_TICKS {
                            *task = Task::Done;
                        }
                    }
                    Task::Worker(worker) => {
                        if tick >= last {
                            *task = Task::Done;
                        } else {
                            if let Some((_, draws)) = shared.workers.get_mut(*worker) {
                                draws.push((blue as u16 & 0xff) as u8);
                            }
                            blue = blue.wrapping_add(step);
                            if blue == 0 {
                                *task = Task::Done;
                            }
                        }
                    }
                    Task::Fade(accumulator, rate, remaining) => {
                        *accumulator += *rate;
                        stage = *accumulator >> 16;
                        *remaining -= 1;
                        if *remaining == 0 {
                            fading = false;
                            *task = Task::Done;
                        }
                    }
                    Task::Done => {}
                }
            }
            tasks.append(&mut started);
            index += 1;
        }
        shared.fade.push(color::stage_weight(stage));
        tick += 1;
    }
    shared
}

/// Builds an overlay worker's quad from its blue bytes, one per tick.
fn overlay(draws: &[u8]) -> EffectOperation {
    let samples: Vec<MeshSample> = draws
        .iter()
        .map(|blue| MeshSample {
            display_mix: Vec4::new(0.0, 0.0, color::flat(i32::from(*blue)), 1.0),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a sprite burst of `count` sprites at `anchor` plus a world offset spread `position`.
fn burst(
    anchor: EffectAnchor,
    asset: SpriteAssetId,
    palette: u8,
    color: f32,
    count: u16,
    position: VectorSpread,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: anchor.unshifted(),
            // Native Q12 scale 0x1800 is 1.5.
            scale: SpriteScale::uniform(1.5),
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            color: SpriteColor::gray(color),
            ..SpriteRecipe::DEFAULT
        },
        count,
        distribution: ParticleDistribution::Independent {
            position,
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Hikari2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            let shared = simulate(context.recipients as u32);
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x6b,
                EffectAnchor::source(PointSelection::Attachment(9)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(shared.fade.clone()),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
            self.shared = Some(shared);
        }
        let mut overlays = Vec::new();
        if let Some(shared) = &self.shared {
            for (birth, draws) in &shared.workers {
                if *birth == now && !draws.is_empty() {
                    overlays.push(overlay(draws));
                }
            }
        }
        context.branch(None, 0).start_all(overlays)?;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            match age {
                // Native offset (0, 0, 100) becomes Bevy (0, 0, -1) at 0.01.
                0 => branch.start(burst(
                    EffectAnchor::source(PointSelection::Attachment(9)),
                    GLOW,
                    0,
                    color::modulation(128),
                    1,
                    VectorSpread::Fixed {
                        value: Vec3::new(0.0, 0.0, -1.0),
                    },
                ))?,
                // The original sets party status presentation bit 2 on age 2 and restores it on age 4.
                2 => branch.start(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::FreezeStatus,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::Party),
                        coincident: StageCoincident::Exclude,
                        ticks: 2,
                    },
                })?,
                30 => {
                    branch.start(EffectOperation::RevealRecipient)?;
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0x95,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )))?;
                }
                // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                31..=34 => branch.start(burst(
                    EffectAnchor::recipient(PointSelection::Attachment(0)),
                    HIT,
                    HIT_PALETTE,
                    color::modulation(64),
                    2,
                    VectorSpread::BoxRange {
                        min: Vec3::new(-5.0, -4.99, -4.99),
                        max: Vec3::new(4.99, 5.0, 5.0),
                    },
                ))?,
                _ => {}
            }
        }
        let fade_ticks = self
            .shared
            .as_ref()
            .map_or(0, |shared| shared.fade.len() as u32);
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && now + 1 >= fade_ticks,
        ))
    }
}
