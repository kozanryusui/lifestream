//! Defines battle timer policy and holds independently of actor gauges.
//!
//! Preparation latches saved settings and the party Dexterity denominator.
//! Input and action scheduling update holds before fixed timer advancement.
//! The scene root owns these components until teardown.

use crate::{
    action::result::ResultMessage,
    actor::ActorAttachments,
    ai::status::ScriptScratch,
    catalog::FormationId,
    combatant::{ActorIdentity, ActorSource},
    message,
};

use bevy::prelude::*;
use lifestream_formats::BattleLayout;
use lifestream_state::AtbMode;
use lifestream_vm_battle::actor::ActorSlot;
use log::error;
use std::num::NonZeroU32;

/// Holds the battle-opening phase for `0x3d` (61) fixed battle frames.
///
/// Turn spawning inserts it with [`TimerHolds::phase`] set; a formation
/// transition inserts it with its own countdown. [`release_entry`] counts it
/// down and removes it, so timers, menus and AI start after the opening camera
/// has run for that time.
#[derive(Component)]
pub(crate) struct EntryHold {
    /// Remaining opening ticks at 15 Hz, from the start value down to one.
    pub remaining: u8,
    /// Battle text entry that [`release_entry`] shows when the hold ends.
    ///
    /// The formation layout selects it: "Pre-emptive Attack!" (`0x32`), "Back
    /// Attack" (`0x33`), "Side Attack!" (`0x34`) or "Attack from both sides!"
    /// (`0x35`). Normal and forced front-row layouts have none.
    pub message: Option<usize>,
}

impl EntryHold {
    /// Starts the hold with the layout message of the formation that begins.
    ///
    /// Layouts normalize to styles `[0,1,2,3,4,3,3,3,5]` for raw types `0..=8`,
    /// so the pincer variant (type 5) and both side variants (types 6 and 7)
    /// show the side attack message. Formation `0x3d6` shows no message.
    pub(crate) fn new(remaining: u8, layout: &BattleLayout, formation: &FormationId) -> Self {
        let message = match layout {
            _ if formation.value == 0x3d6 => None,
            BattleLayout::Preemptive => Some(0x32),
            BattleLayout::BackAttack => Some(0x33),
            BattleLayout::SideAttack
            | BattleLayout::PincerAttack2
            | BattleLayout::SideAttack2
            | BattleLayout::SideAttack3 => Some(0x34),
            BattleLayout::PincerAttack => Some(0x35),
            BattleLayout::Normal | BattleLayout::ForcedFrontRow | BattleLayout::None => None,
        };
        Self { remaining, message }
    }
}

/// Publishes eligible timer steps after ATB advancement for other combat clocks.
#[derive(Component)]
pub(crate) struct TimerSteps {
    /// ATB-owned count of eligible 60 Hz steps in this fixed tick, from zero through two.
    pub count: u8,
    /// Whether the last 60 Hz step was held, latched until the next unpaused step.
    ///
    /// Starts `true`, so the panel shows WAIT until the first step that runs.
    pub held: bool,
}

impl Default for TimerSteps {
    fn default() -> Self {
        Self {
            count: 0,
            held: true,
        }
    }
}

/// Retains the rate policy authoritative for the accepted battle.
#[derive(Component)]
pub(crate) struct TimerPolicy {
    /// Saved ATB selection mode latched at preparation.
    pub mode: AtbMode,
    /// Status-clock increment per 60 Hz timer step, derived from saved battle speed.
    pub base: u32,
    /// Rounded-up mean persistent party Dexterity plus 0x32; never zero.
    pub dexterity_denominator: NonZeroU32,
}

/// Holds timer progress while input or action scheduling requires it.
#[derive(Component, Default)]
pub(crate) struct TimerHolds {
    /// Explicit pause, authoritative until input clears it.
    pub paused: bool,
    /// Battle-phase hold with one flag per interlude owner.
    pub phase: PhaseHolds,
    /// Menu-owned list or recipient focus; Wait mode holds timers until selection releases it.
    pub selection: bool,
    /// Timer-owned command prompt timeout, retained until logical command completion clears it.
    pub prompt: bool,
    /// Visual hold, set while visual-control byte 0 is nonzero; actor streams and
    /// camera scripts write it, and the writer clears it.
    pub visual: bool,
    /// Battle lock set by an actor stream before a scripted sequence.
    ///
    /// The release of an effect lock lease ([`crate::effect::lock::advance`])
    /// clears it, as the owner of the following effect does in the original.
    /// Completion of the setting action also clears it, so a sequence without a
    /// lock-releasing effect cannot hold the battle after its action.
    /// [`TimerHolds::battle_locked`] reads it together with [`TimerHolds::locked`].
    pub effect: bool,
    /// Effect-owned battle lock; [`crate::effect::lock::advance`] publishes it
    /// on every battle frame from the live leases.
    pub locked: bool,
    /// Effect-owned hold of the recipient selection that leaves the timers running;
    /// [`crate::effect::lock::advance`] publishes it like [`Self::locked`].
    pub untargetable: bool,
    /// End condition sampled at the last action boundary of an undecided battle.
    ///
    /// [`crate::outcome::advance`] writes it whenever no command is active, like
    /// the original's end-flag update at each action commit. While it is set,
    /// selection admits only class-0 work, so death counters still run but
    /// queued turns, Limits and player commands do not. Timers keep running.
    pub decided: bool,
}

/// Lists the interlude owners that hold the battle phase.
///
/// Each owner sets and clears only its own flag. The phase is held while any
/// flag is set, so the end of one interlude cannot release the hold of
/// another.
#[derive(Default)]
pub(crate) struct PhaseHolds {
    /// Entry countdown of the opening or of a follower formation, while [`EntryHold`] exists.
    pub entry: bool,
    /// Formation transition from [`crate::mechanics::wave::begin`] until the
    /// next formation starts its entry countdown.
    pub wave: bool,
    /// Battle Square window 28, and after a quit until the ending.
    pub square: bool,
    /// Party switch window 9, and after an accepted switch until the ending.
    pub switch: bool,
    /// Ending or ending fault, until scene teardown.
    pub ending: bool,
}

impl PhaseHolds {
    /// Reports whether an owner holds the battle phase.
    pub(crate) fn any(&self) -> bool {
        self.entry || self.wave || self.square || self.switch || self.ending
    }
}

/// Counts down the opening hold and starts combat at zero.
///
/// Runs in FixedUpdate before ATB advancement. Combat start releases the entry
/// hold of [`PhaseHolds`], queues the layout message of [`EntryHold::message`]
/// with the default message duration, and applies each enemy's AI model-point
/// override (field `0x4f`) to its first attachment selector; later writes to
/// that field have no effect. An ending, a Battle Square window or a party
/// switch prompt keeps the phase held through its own flag.
pub(crate) fn release_entry(
    mut commands: Commands,
    mut roots: Query<(Entity, &mut EntryHold, &mut TimerHolds)>,
    mut enemies: Query<(&ActorIdentity, &ScriptScratch, &mut ActorAttachments)>,
) {
    for (root, mut entry, mut holds) in &mut roots {
        if holds.paused {
            continue;
        }
        entry.remaining = entry.remaining.saturating_sub(1);
        if entry.remaining == 0 {
            holds.phase.entry = false;
            for (identity, scratch, mut attachments) in &mut enemies {
                if let (ActorSource::Enemy { .. }, Some(point)) =
                    (&identity.source, scratch.model_point)
                {
                    if let Some(selector) = attachments.selectors.first_mut() {
                        *selector = Some(usize::from(point));
                    }
                }
            }
            if let Some(entry) = entry.message {
                // The layout message has no source actor, so lane zero stands in as its source.
                commands.queue(move |world: &mut World| {
                    let shown = ActorSlot::try_from(0).and_then(|source| {
                        message::announce(
                            world,
                            source,
                            &ResultMessage {
                                entry,
                                parameters: Vec::new(),
                                duration: None,
                                delay: 0,
                                sound: false,
                            },
                            None,
                        )
                    });
                    if let Err(failure) = shown {
                        error!("Battle layout message {entry:#x} failed: {failure:#}");
                    }
                });
            }
            commands.entity(root).remove::<EntryHold>();
        }
    }
}

impl TimerHolds {
    /// Reports whether an actor stream or an effect lease holds the recipient selection.
    ///
    /// While it is set, the menu refuses recipient confirmation, recipient hands
    /// blink at a fixed anchor, recipient help is empty and the selection does not
    /// move the camera. Every such hold except [`Self::untargetable`] is the battle
    /// lock and also stops the timers.
    pub fn battle_locked(&self) -> bool {
        self.effect || self.locked || self.untargetable
    }

    /// Reports whether the current holds suppress battle timer advancement.
    pub fn active(&self, policy: &TimerPolicy) -> bool {
        self.paused
            || self.phase.any()
            || self.prompt
            || self.visual
            || self.effect
            || self.locked
            || (self.selection && matches!(policy.mode, AtbMode::Wait))
    }
}
