//! Determines battle end conditions from live combatants and retained flags.
//!
//! The scene owns ending progress. Required command work finishes before the
//! controller samples terminal actors; end scripts precede result normalization.
//! Rewards and source return consume the retained result separately.
//!
//! [`EndFlags`] record why combat ends. Normalization adds the Battle Square
//! and reward-suppression modes when it determines reward eligibility. In a
//! Battle Square battle an escape becomes a defeat, unless the player ends the
//! rounds at the handicap window.

use crate::{
    action::target::{TargetRelations, TargetingPolicy},
    ai::globals::{AiGlobals, SetupFlags},
    combatant::{
        state::{ActorFlags, AiActor},
        status::StatusState,
    },
    mode::BattleMode,
    state::BattleRules,
};
use lifestream_app::game::GameMemory;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_state::BattleResult;
use lifestream_state::CountdownTimer;
use lifestream_vm_battle::memory::MemoryAccess;

/// Records why combat ends.
///
/// The AI scripts see these flags as the end flag word of the AI globals; the
/// controller converts them with [`From`] and keeps unnamed bits in
/// [`EndFlags::other`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EndFlags {
    /// The party lost (raw `0x02`).
    pub defeat: bool,
    /// The party escaped; a Battle Square battle turns it into a defeat (raw `0x04`).
    pub escape: bool,
    /// An escape command or item, or a removed party, ended the battle (raw `0x08`).
    pub removal: bool,
    /// The countdown of a timed battle expired (raw `0x10`).
    pub timeout: bool,
    /// Combat ended; without another reason it is a victory (raw `0x20`).
    pub ended: bool,
    /// The battle is a Battle Square round (raw `0x40`).
    pub square: bool,
    /// The battle rules suppress the rewards (raw `0x80`).
    pub no_rewards: bool,
    /// Keeps the script-written bits without a known meaning, in their word positions.
    other: u32,
}

impl EndFlags {
    /// Reports whether no end flag is set, named or not.
    pub fn is_empty(&self) -> bool {
        u32::from(self) == 0
    }

    /// Reports whether a defeat, escape, removal or timeout ends combat (raw `0x1e`).
    pub fn interrupted(&self) -> bool {
        self.defeat || self.escape || self.removal || self.timeout
    }

    /// Reports whether any end condition holds, which latches the ending (raw `0x3e`).
    pub fn latched(&self) -> bool {
        self.interrupted() || self.ended
    }

    /// Reports whether the ending grants no rewards (raw `0xde`).
    pub fn blocks_rewards(&self) -> bool {
        self.interrupted() || self.square || self.no_rewards
    }
}

/// Lists the end flag word bits that [`EndFlags`] names.
const NAMED_END_FLAGS: u32 = 0xfe;

impl From<u32> for EndFlags {
    /// Reads the end flag word of the AI globals.
    fn from(word: u32) -> Self {
        Self {
            defeat: word & 0x02 != 0,
            escape: word & 0x04 != 0,
            removal: word & 0x08 != 0,
            timeout: word & 0x10 != 0,
            ended: word & 0x20 != 0,
            square: word & 0x40 != 0,
            no_rewards: word & 0x80 != 0,
            other: word & !NAMED_END_FLAGS,
        }
    }
}

impl From<&EndFlags> for u32 {
    /// Writes the end flag word of the AI globals.
    fn from(flags: &EndFlags) -> Self {
        [
            (flags.defeat, 0x02),
            (flags.escape, 0x04),
            (flags.removal, 0x08),
            (flags.timeout, 0x10),
            (flags.ended, 0x20),
            (flags.square, 0x40),
            (flags.no_rewards, 0x80),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .fold(flags.other, |word, (_, bit)| word | bit)
    }
}

/// Locates the end flag word in the AI globals.
const END_FLAG_WORD: MemoryAccess = MemoryAccess::Word { byte: 0x22 };

impl EndFlags {
    /// Reads the end flags from the AI globals; a scene without globals has none.
    pub fn read(world: &World, root: Entity) -> Result<Self> {
        world
            .get::<AiGlobals>(root)
            .map_or(Ok(Self::default()), Self::read_globals)
    }

    /// Writes the end flags to the AI globals of the scene, if it has them.
    pub fn write(&self, world: &mut World, root: Entity) -> Result<()> {
        if let Some(mut globals) = world.get_mut::<AiGlobals>(root) {
            self.write_globals(&mut globals)?;
        }
        Ok(())
    }

    /// Reads the end flags from AI globals.
    pub fn read_globals(globals: &AiGlobals) -> Result<Self> {
        Ok(Self::from(END_FLAG_WORD.read(&globals.bytes)?))
    }

    /// Writes the end flags to AI globals.
    pub fn write_globals(&self, globals: &mut AiGlobals) -> Result<()> {
        END_FLAG_WORD.write(&mut globals.bytes, u32::from(self))
    }
}

/// Retains scene ending ownership from combat through reward preparation.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component, Debug, Default)]
pub(crate) enum BattleOutcome {
    /// Permits combat input and automatic readiness.
    #[default]
    Combat,
    /// Waits for end-script outputs after latching the terminal condition.
    Ending {
        /// Controller-owned end flags sampled before end scripts, retained until normalization.
        flags: EndFlags,
    },
    /// Supplies the result after required end work finishes.
    Ready {
        /// Controller-produced source-facing result, authoritative until scene teardown.
        result: BattleResult,
        /// Controller-produced permission for reward assembly from end and setup flags.
        rewards: bool,
        /// Whether an escape command or item, or a removed party, ended the
        /// battle. Such an ending shows no party poses and has no hold.
        removal: bool,
    },
    /// Retains an ending failure while timers and player selection remain held.
    Fault {
        /// Controller-owned diagnostic retained until scene teardown.
        description: String,
    },
}

/// Samples end flags after required command completion and before end scripts.
///
/// Returns the flags when an end condition holds.
pub(super) fn candidate(world: &mut World, root: Entity) -> Result<Option<EndFlags>> {
    let mut flags = EndFlags::read(world, root)?;
    // Defeat and the end of combat come from the live actors below.
    flags.defeat = false;
    flags.ended = false;
    let captivity = world
        .get::<TargetingPolicy>(root)
        .map_or(0, |policy| policy.captivity_mode);
    let mut party = false;
    let mut enemy = false;
    let mut actors = world.query::<(&AiActor, &ActorFlags, &StatusState, &TargetRelations)>();
    for (actor, actor_flags, statuses, relations) in actors.iter(world) {
        let party_actor = usize::from(&actor.slot) < 4;
        if relations.excluded
            || statuses.current.contains(&StatusEffect::Petrify)
            || statuses.current.contains(&StatusEffect::Death)
            || (party_actor
                && matches!(captivity, 0 | 3)
                && statuses.current.contains(&StatusEffect::Imprisoned))
        {
            continue;
        }
        if party_actor {
            party = true;
        } else if actor_flags.in_combat() {
            enemy = true;
        }
    }
    // Party defeat takes precedence when both sides lose their remaining combatants.
    if !party {
        flags.defeat = true;
        flags.ended = true;
    } else if !enemy {
        flags.ended = true;
    }
    // A timed battle ends without rewards when the shared countdown reaches zero.
    let timed = world
        .get::<BattleMode>(root)
        .is_some_and(|mode| matches!(mode, BattleMode::Timed));
    if timed
        && world
            .get_resource::<GameMemory>()
            .is_some_and(|memory| CountdownTimer::from_memory(&memory.memory).total_seconds() == 0)
    {
        flags.timeout = true;
        flags.ended = true;
    }
    // Battle Square turns an escape into a defeat at the end of the current battle.
    if world
        .get::<BattleMode>(root)
        .and_then(BattleMode::square)
        .is_some_and(|square| !square.quit)
        && flags.escape
    {
        flags.escape = false;
        flags.defeat = true;
    }
    flags.write(world, root)?;
    Ok(flags.latched().then_some(flags))
}

/// Normalizes a latched ending after end-script work and computes reward eligibility.
pub(super) fn normalize(
    world: &mut World,
    root: Entity,
    mut flags: EndFlags,
) -> Result<BattleOutcome> {
    // Battle Square and reward suppression block the rewards below.
    if world
        .get::<BattleMode>(root)
        .is_some_and(|mode| mode.square().is_some())
    {
        flags.square = true;
    }
    if world
        .get::<BattleRules>(root)
        .is_some_and(|rules| rules.suppress_rewards)
    {
        flags.no_rewards = true;
    }
    if flags.square {
        flags.ended = false;
    }
    if flags.ended {
        flags.escape = false;
    }
    let mut actors = world.query::<(&AiActor, &TargetRelations, &StatusState)>();
    let party: Vec<(&TargetRelations, &StatusState)> = actors
        .iter(world)
        .filter(|(actor, _, _)| usize::from(&actor.slot) < 4)
        .map(|(_, relations, statuses)| (relations, statuses))
        .collect();
    // A party whose members were all thrown out of the battle (additional
    // effect 0x11, such as the Ghost Ship's Goannai) with none dead returns
    // to the field instead of ending the game.
    let thrown_out = !party.is_empty()
        && party.iter().all(|(relations, statuses)| {
            relations.excluded
                && !statuses.current.contains(&StatusEffect::Death)
                && !statuses.current.contains(&StatusEffect::Petrify)
        });
    let removed_party = thrown_out || party.iter().any(|(relations, _)| relations.escaped);
    // A defeat with a removed party member becomes a removal.
    if flags.defeat {
        flags.removal = removed_party;
        flags.defeat = !removed_party;
    }
    let setup = SetupFlags::of_scene(world, root)?;
    let result = if flags.defeat {
        BattleResult::Defeat
    } else if flags.escape || flags.removal {
        BattleResult::Escape
    } else if flags.timeout {
        BattleResult::Timeout
    } else {
        BattleResult::Victory
    };
    Ok(BattleOutcome::Ready {
        result,
        rewards: !flags.blocks_rewards() && !setup.no_rewards,
        removal: flags.removal,
    })
}
