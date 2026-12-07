//! Groups the summon definitions.
//!
//! Summons frame their timelines on a heading captured between the invocation
//! and source actor 0.
//!
//! Path velocities and model-point offsets use world axes. [`heading`] gives
//! definitions the world Z sign of the frame's forward axis so that they can
//! turn frame-local offsets into those axes.
//!
//! # Summon start and party restoration
//!
//! Every summon script plays its definition through [`Summon`], which adds the
//! cast delay before the definition's main age 0 and the party restoration
//! after the definition returns. Ages are invocation ages in battle frames.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Fades the party out over 14 frames and plays sound `0x29`. Titan also fades out the enemies that are neither recipients nor at a recipient's X/Z position. |
//! | 15 | Sets the battle lock ([`SUMMON_LOCK`]), freezes the party's status presentation and starts the definition on its age 0. |
//! | Definition returns or releases | The root releases the action; the party restoration guard continues. |
//! | Update after the effect parts ended | Fades the party (and Titan's enemies) in over 14 frames, ends the status freeze and returns. |
//! | 16 frames after the parts ended | The battle lock releases. |
//!
//! The start sets the party's disappear request on its first update, counts
//! 14 updates and starts the summon on the next one: 1 + 14 = 15 frames
//! before the definition's age 0. The definition's main worker runs in the
//! same frame as that start. The guard sets the appear request and ends the
//! freeze when the primary effect task pool is empty, counts 14 updates and
//! clears the lock on the next one. Knights of the Round's definition returns
//! at main frame 1130, where its owner starts the guard; the other summons
//! start it when the summon model retires, and it waits for the same empty
//! pool. The auxiliary actor's ready flag that the guard sets is already set
//! when the summon model's stream ends, so the guard does not delay the next
//! action. The freeze stops the party's animation programs, so the caster
//! finishes its summon program only after the guard ends the freeze; the next
//! action waits for the caster.
//!
//! # Differences
//!
//! - The original's start skips Titan's enemies whose model is hidden and
//!   its restoration fades in the same selection again. Lifestream skips every
//!   actor that is hidden at the start ([`ActorVisibility::Vanish`] with a lease), also a hidden
//!   party member, and fades in only the actors that the start faded out
//!   ([`ActorVisibility::AppearLeased`]).
//! - The root returns on the restoration; [`SUMMON_LOCK`] keeps the lock for
//!   the guard's countdown.
//! - The guard restores the party after [`GUARD_WAIT`] frames even when parts
//!   still run, and a canceled summon shows the party at once; the original
//!   waits without a limit and has no cancellation.

mod alexander;
mod bahamut;
mod bahamut_zero;
mod choco_mog;
mod fat_chocobo;
mod hades;
mod ifrit;
mod knights;
mod kujata;
mod leviathan;
mod neo_bahamut;
mod odin_lance;
mod odin_sword;
mod phoenix;
mod ramuh;
mod shiva;
mod spike;
mod titan;
mod typhon;

use lifestream_battle::authoring::schema::EffectScript;
use lifestream_battle::authoring::{
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ActorVisibility, ActorVisibilityFade,
        EffectOperation, LockRelease, SoundRecipe, SoundVoice, StageCoincident, StageSelection,
    },
};

use anyhow::Result;

/// Defines the battle frames from the summon start to the definition's age 0: the first update and 14 countdown updates.
const CAST_DELAY: u32 = 15;
/// Defines the party fade-out and fade-in in battle frames: the scene wait preset `0x0e`.
const PARTY_FADE: u8 = 14;
/// Defines the cast sound that the summon start plays without a channel or pan.
const CAST_SOUND: u16 = 0x29;
/// Defines the battle frames the guard waits for the effect's parts before it restores the party anyway.
///
/// The original waits without a limit. The longest holding tail after a
/// definition returns is 40 frames.
const GUARD_WAIT: u32 = 240;
/// Defines the vanish lease cap in battle frames; it stays above the 3600-frame effect deadline.
const VANISH_CAP: u16 = 4096;

/// Plays a summon definition between the original's summon start and party restoration.
///
/// The wrapped definition sees its own ages: its age 0 is invocation age
/// [`CAST_DELAY`]. When the definition returns or releases, the root releases
/// the action and continues as the party restoration guard. Definitions must
/// not hide the party, freeze its status presentation or set the battle lock
/// themselves; the module header lists the timeline.
#[derive(Clone)]
pub(crate) struct Summon<B> {
    /// Definition-owned summon timeline.
    main: B,
    /// Fades out the enemies outside the recipients at the start, as Titan's start does.
    enemies: bool,
    /// Invocation age on which the definition returned or released; `None` before.
    ended: Option<u32>,
}

impl<B> Summon<B> {
    /// Wraps a summon definition.
    const fn new(main: B) -> Self {
        Self {
            main,
            enemies: false,
            ended: None,
        }
    }

    /// Wraps Titan's definition, whose start also fades out the enemies outside the recipients.
    const fn with_enemies(main: B) -> Self {
        Self {
            main,
            enemies: true,
            ended: None,
        }
    }

    /// Freezes the party's status presentation through the next update.
    ///
    /// Each tick starts a two-update lease, so that the leases overlap and the
    /// freeze lasts until the tick after the last start. The lease stands for
    /// an actor flag, so it does not hold the action.
    fn freeze_party(context: &mut EffectContext) -> Result<()> {
        context
            .branch(None, 0)
            .start(EffectOperation::detached(EffectOperation::LeaseActors {
                kind: ActorLeaseKind::FreezeStatus,
                lease: ActorLease {
                    selection: StageSelection::Group(ActorGroup::Party),
                    coincident: StageCoincident::Exclude,
                    ticks: 2,
                },
            }))
    }
}

impl<B: EffectBehavior> EffectBehavior for Summon<B> {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut faded = vec![ActorVisibilityFade {
                selection: StageSelection::Group(ActorGroup::Party),
                coincident: StageCoincident::Exclude,
                ticks: PARTY_FADE,
            }];
            if self.enemies {
                // Enemies at a recipient's X/Z position count as recipients and stay visible.
                faded.push(ActorVisibilityFade {
                    selection: StageSelection::Outside(ActorGroup::Enemies),
                    coincident: StageCoincident::Own,
                    ticks: PARTY_FADE,
                });
            }
            let mut effect = context.branch(None, 0);
            for fade in faded {
                // The lease stands for actor flags, so it does not hold the action.
                effect.start(EffectOperation::detached(EffectOperation::ActorVisibility(
                    ActorVisibility::Vanish {
                        fade,
                        lease: Some(VANISH_CAP),
                    },
                )))?;
            }
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Group,
                recipe: SoundRecipe::center(CAST_SOUND),
            })?;
        }
        if age < CAST_DELAY {
            return Ok(Flow::Running);
        }
        let Some(ended) = self.ended else {
            if age == CAST_DELAY {
                context
                    .branch(None, 0)
                    .start(EffectOperation::LockBattle(SUMMON_LOCK))?;
            }
            Self::freeze_party(context)?;
            context.age = age - CAST_DELAY;
            let flow = self.main.tick(context);
            context.age = age;
            return Ok(match flow? {
                Flow::Running => Flow::Running,
                Flow::Release | Flow::Return => {
                    self.ended = Some(age);
                    Flow::Release
                }
            });
        };
        if context.drained || context.wait_expired(ended, GUARD_WAIT, "the summon's parts to end") {
            // The guard's countdown after this point only delays the lock release,
            // which `SUMMON_LOCK` counts, so the root returns at once.
            context
                .branch(None, 0)
                .start(EffectOperation::ActorVisibility(
                    ActorVisibility::AppearLeased { ticks: PARTY_FADE },
                ))?;
            return Ok(Flow::Return);
        }
        Self::freeze_party(context)?;
        Ok(Flow::Running)
    }
}

/// Releases a summon's battle lock 16 battle frames after its holding parts end.
///
/// [`Summon`] sets the lock on the frame of the definition's age 0. Party restoration
/// waits until no effect worker remains, counts down 14 battle frames and
/// clears the lock on the next frame: 1 + 14 + 1 = 16 battle frames after the
/// last worker retires. Recipient confirmation in the menu is refused until then.
const SUMMON_LOCK: LockRelease = LockRelease::Drained { tail: 16 };

/// Returns the world Z sign of a frame whose forward axis points toward the source along world Z.
///
/// The first recipient point stands in for the frame origin. A source in front
/// of it in native Z (native source Z below the point's) gives 1; an equal or
/// larger native Z gives -1, the native yaw `0x800`. Bevy Z is native Z negated.
/// The result is 1 when the source pose or every recipient point is absent.
fn heading(context: &EffectContext) -> f32 {
    let target = context
        .recipient_points
        .iter()
        .flatten()
        .map(|point| point.position.z)
        .next();
    match (&context.source, target) {
        (Some(source), Some(target)) if source.position.z <= target => -1.0,
        _ => 1.0,
    }
}

/// Resolves a Summon selector to its script.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x00 => &choco_mog::CHOCO_MOG,
        0x01 => &shiva::SHIVA,
        0x02 => &ifrit::IFRIT,
        0x03 => &ramuh::RAMUH,
        0x04 => &titan::TITAN,
        0x05 => &odin_sword::ODIN_SWORD,
        0x06 => &leviathan::LEVIATHAN,
        0x07 => &bahamut::BAHAMUT,
        0x08 => &kujata::KUJATA,
        0x09 => &alexander::ALEXANDER,
        0x0a => &phoenix::PHOENIX,
        0x0b => &neo_bahamut::NEO_BAHAMUT,
        0x0c => &hades::HADES,
        0x0d => &typhon::TYPHON,
        0x0e => &bahamut_zero::BAHAMUT_ZERO,
        0x0f => &knights::KNIGHTS,
        0x10 => &fat_chocobo::FAT_CHOCOBO,
        0x11 => &odin_lance::ODIN_LANCE,
        _ => return None,
    })
}
