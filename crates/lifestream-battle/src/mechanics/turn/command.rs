//! Defines player command selection and retained scheduling work.
//!
//! Input submits intents to the battle root. Fixed acceptance transfers readiness
//! and item ownership into pending commands. Selection moves eligible work into
//! the active command; deferred work retains its original scheduling class.

use crate::{
    action::{
        result::{ActionId, ActionResult},
        ActionInvocation, PreparationFailure,
    },
    combatant::ActorId,
    inventory::ItemReservation,
    message::{MessageWait, QueuedMessage},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::CharacterState;

use anyhow::{ensure, Error, Result};
use bevy::prelude::*;
use lifestream_formats::{
    battle::action::TargetScope, ItemId, LimitAttackSlot, LimitLevel, MagicId, SummonId,
};
use lifestream_vm_battle::ScriptKind;
use std::collections::VecDeque;

/// Maximum pending commands accepted before queue admission fails.
pub(crate) const PENDING_CAPACITY: usize = 64;

/// Identifies a scheduling class from zero through six.
///
/// Classes sort in ascending order, with FIFO order inside each class. Class 5
/// carries Limit commands; class 6 carries ordinary player commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SchedulingClass(
    /// Ascending priority index in the fixed zero-through-six class domain.
    u8,
);

impl SchedulingClass {
    /// Class 0 used by enemy reaction scripts and Final Attack; its work acts while its member is dead.
    pub const REACTION: Self = Self(0);
    /// Class 3 used by status countdown actions and Added Cut follow-ups.
    pub const STATUS: Self = Self(3);
    /// Class 5 used by player Limit commands.
    pub const LIMIT: Self = Self(5);
    /// Class 6 used by ordinary player selection and automatic turn selection.
    pub const ORDINARY: Self = Self(6);
}

impl TryFrom<u8> for SchedulingClass {
    /// Reports an incoming priority outside the supported class domain.
    type Error = Error;

    /// Checks an incoming scheduling class before queue indexing.
    fn try_from(value: u8) -> Result<Self> {
        ensure!(value <= 6, "battle scheduling class {value} exceeds six");
        Ok(Self(value))
    }
}

impl From<&SchedulingClass> for usize {
    /// Converts a checked scheduling class into its queue position.
    fn from(value: &SchedulingClass) -> Self {
        usize::from(value.0)
    }
}

/// Selects a Slash-All materia command.
///
/// | Command | Passes | Actor streams | Mechanics |
/// | --- | --- | --- | --- |
/// | Slash-All `0x18` | 1 | `0x15` | Weapon attack against the enemy group |
/// | 2x-Cut `0x19` | 2 | `0x16`, `0x17` | The second pass repeats the first pass's recipient |
/// | Flash `0x1a` | 1 | `0x1c` | Death against the enemy group at half weapon accuracy, without damage |
/// | 4x-Cut `0x1b` | 4 | `0x18` through `0x1b` | Each pass strikes a random enemy |
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slash {
    /// Command 0x18 attacks every enemy once.
    All,
    /// Command 0x19 attacks twice.
    Double,
    /// Command 0x1a inflicts Death on every enemy.
    Flash,
    /// Command 0x1b attacks four times.
    Quadruple,
}

impl Slash {
    /// Returns the kernel command byte.
    pub(crate) fn command(&self) -> u8 {
        match self {
            Self::All => 0x18,
            Self::Double => 0x19,
            Self::Flash => 0x1a,
            Self::Quadruple => 0x1b,
        }
    }

    /// Returns the number of weapon attack passes.
    pub(crate) fn passes(&self) -> u8 {
        match self {
            Self::Double => 2,
            Self::Quadruple => 4,
            Self::All | Self::Flash => 1,
        }
    }

    /// Returns the acting actor's stream for a zero-based pass.
    pub(crate) fn stream(&self, pass: u8) -> u8 {
        match self {
            Self::All => 0x15,
            Self::Double => 0x16 + pass,
            Self::Flash => 0x1c,
            Self::Quadruple => 0x18 + pass,
        }
    }
}

/// Selects battle mechanics and their recipient identities.
#[derive(Clone, Debug)]
pub(crate) enum BattleCommand {
    /// Selects the actor's ordinary AI turn script when scheduling reaches this work.
    AiTurn,
    /// Presents an enemy's model-selected disappearance after a death script.
    DeathResponse,
    /// Applies a Poison countdown's self-target damage without consuming readiness.
    PoisonTick,
    /// Executes the self-target kernel attack queued by Death Sentence expiry.
    DeathSentence,
    /// Shows the visual effect of a kernel attack on the actor without a result.
    ///
    /// Battle Square queues it for the next-round status and HP effects.
    SelfEffect {
        /// Kernel attack identity whose effect plays; its mechanics do not apply.
        attack: u16,
    },
    /// Executes an AI-selected attack using its scene or kernel mechanics.
    SceneAttack {
        /// Actual attack identity retained from script selection.
        attack: u16,
        /// Scene-owned recipient identities latched in ascending lane order.
        targets: Vec<ActorId>,
    },
    /// Runs a selected AI script kind for the requested actors.
    ActorScripts {
        /// Group-owned kind selected by the accepted command argument.
        kind: ScriptKind,
        /// Scene-owned recipient identities latched in ascending lane order.
        targets: Vec<ActorId>,
    },
    /// Requests physical weapon damage against selected actors.
    Attack {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Casts a learned kernel Magic ability against selected actors.
    Magic {
        /// Learned spell identity supplied by player selection.
        ability: MagicId,
        /// Player-selected individual or group mode, retained even with one recipient.
        scope: TargetScope,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Continues a command with the second attack of its follow-up additional effect.
    ///
    /// Retirement replaces the first action with this command under the same ownership.
    FollowUp {
        /// Kernel attack identity of the second action.
        attack: u16,
        /// Recipients chosen when the first action resolved; empty selects the actor itself.
        targets: Vec<ActorId>,
        /// Continues a summon with the summon's actor stream and effect family.
        summon: bool,
    },
    /// Uses a learned Limit attack of the selected level against selected actors.
    ///
    /// Preparation empties the actor's Limit gauge and counts the use.
    Limit {
        /// Limit attack identity from `0x80` through `0xb7`.
        attack: u16,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Strikes with the attacks that Tifa's stopped Limit reels select.
    ///
    /// Each pass strikes with the next attack against the recipient that the first
    /// pass chose at random for it. Enemies that die during the combo stay recipients,
    /// and a dead enemy collapses at the last strike that hits it. The pass after the
    /// last strike plays the closing stream without results. The first pass empties
    /// the Limit gauge and counts the use.
    Reels {
        /// Attacks of the reels that stopped on a hit, in reel order; at most seven.
        strikes: Vec<ReelStrike>,
        /// Zero-based pass index; retirement advances it until it passes the last strike.
        pass: usize,
    },
    /// Plays stream 3 of a transformed member that died, which returns it to its own model.
    ///
    /// The command resolves without results; death has already restored its values.
    RestoreModel,
    /// Uses a transformed member's kernel attack that the party AI selects.
    Transformed {
        /// Kernel attack identity from `0x70` through `0x77`.
        attack: u16,
        /// AI-requested recipients; preparation applies the attack's targeting to them.
        targets: Vec<ActorId>,
    },
    /// Plays Cait Sith's Slots; the stopped symbols select the attack.
    ///
    /// Preparation empties the Limit gauge, counts the use and latches the summon
    /// roll of the summon row.
    Slots {
        /// Learned Limit attack that opened the slots, from `0x80` through `0xb7`.
        attack: u16,
        /// Stopped symbols of the three reels, each from 0 through 5.
        symbols: [u8; 3],
        /// Summon index from 0 through 15 rolled by preparation for row `(1, 1, 1)`.
        summon: Option<u8>,
    },
    /// Uses a learned Enemy Skill against selected actors.
    EnemySkill {
        /// Zero-based skill index from 0 through 23; kernel attack `0x48 + skill`.
        skill: u8,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Attempts to steal an item from selected actors without damage.
    Steal {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Replays the party's last recorded action without its costs.
    Mime,
    /// Attempts to take control of the selected enemy.
    Manipulate {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Throws a reserved weapon at the selected actor.
    Throw {
        /// Inventory weapon, at or above identity 0x80, reserved at admission.
        item: ItemId,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Throws gil at the selected actors; power is the spent gil divided by ten.
    Coin {
        /// Player-selected gil, at most 600000; execution caps it at the party's gil.
        amount: u32,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Requests a Slash-All family command's current weapon attack pass.
    Slash {
        /// Command family member selecting passes, streams and mechanics.
        slash: Slash,
        /// Scene-owned recipient identities requested for the first pass.
        targets: Vec<ActorId>,
        /// Zero-based index of the presented pass.
        ///
        /// Resolution computes every pass while it is 0; retirement advances it
        /// until [`Slash::passes`] is reached, which selects each pass's stream
        /// and camera.
        pass: u8,
    },
    /// Requests a weapon attack with a third of its accuracy that always lands critically.
    Deathblow {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Requests reduced weapon damage that turns a killed enemy into its Morph item.
    Morph {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Reports the selected actors' level, HP, MP and weaknesses without damage.
    Sense {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Requests physical weapon damage that also attempts to steal from selected actors.
    Mug {
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Calls a learned summon against its kernel-selected recipients.
    Summon {
        /// Learned summon identity supplied by player selection; kernel attack `0x38 + summon`.
        summon: SummonId,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
    },
    /// Enables physical damage reduction until another ordinary command is accepted.
    Defend,
    /// Switches the acting party member between the front and back row.
    ///
    /// Resolution toggles back-row flag `0x40` in layouts that allow row changes;
    /// the member plays stream 4 into the back row or stream 3 into the front row.
    Change,
    /// Uses a kernel-permitted item against selected actors.
    Item {
        /// Unified inventory identity supplied by command selection.
        item: ItemId,
        /// Scene-owned recipient identities in selection order.
        targets: Vec<ActorId>,
        /// Whether the menu already took the unit out of stock (the first W-Item pick).
        ///
        /// Admission then reserves no further unit.
        taken: bool,
    },
}

impl BattleCommand {
    /// Returns the command of the next pass of the same action, or [`None`] when
    /// the action ends with the pass that produced `result`.
    ///
    /// Slash and reel commands continue until their last pass; any other command
    /// continues with the follow-up attack of its result. Quadra Magic casts are
    /// counted in [`QueuedCommand::quadra`]. Later Slash passes resolved with
    /// the first one, so they keep its recipients. A failed pass, such as an
    /// out-of-reach target, ends the action, so its closing streams, including
    /// the step back, play as for a single attack.
    pub(crate) fn next_pass(&self, result: &ActionResult) -> Option<BattleCommand> {
        if result.failure.is_some() {
            return None;
        }
        match self {
            Self::Slash {
                slash,
                targets,
                pass,
            } if pass + 1 < slash.passes() => Some(Self::Slash {
                slash: *slash,
                targets: targets.clone(),
                pass: pass + 1,
            }),
            // The reel command strikes once per pass, then closes.
            Self::Reels { strikes, pass } if *pass < strikes.len() => Some(Self::Reels {
                strikes: strikes.clone(),
                pass: pass + 1,
            }),
            // A follow-up additional effect continues the command with its second attack.
            _ => result.follow_up.as_ref().map(|follow_up| Self::FollowUp {
                attack: follow_up.attack,
                targets: follow_up.targets.clone(),
                summon: follow_up.summon,
            }),
        }
    }

    /// Returns the kernel command byte of a party command; automatic work has none.
    pub(crate) fn kernel_command(&self) -> Option<u8> {
        Some(match self {
            Self::Attack { .. } => 0x01,
            Self::Magic { .. } => 0x02,
            Self::Summon { .. } => 0x03,
            Self::Item { .. } => 0x04,
            Self::Steal { .. } => 0x05,
            Self::Sense { .. } => 0x06,
            Self::Coin { .. } => 0x07,
            Self::Throw { .. } => 0x08,
            Self::Morph { .. } => 0x09,
            Self::Deathblow { .. } => 0x0a,
            Self::Manipulate { .. } => 0x0b,
            Self::Mime => 0x0c,
            Self::EnemySkill { .. } => 0x0d,
            Self::Limit { .. }
            | Self::Reels { .. }
            | Self::Slots { .. }
            | Self::Transformed { .. } => 0x14,
            Self::Mug { .. } => 0x11,
            Self::Defend => 0x13,
            Self::Change => 0x12,
            Self::Slash { slash, .. } => slash.command(),
            Self::AiTurn
            | Self::FollowUp { .. }
            | Self::RestoreModel
            | Self::DeathResponse
            | Self::PoisonTick
            | Self::DeathSentence
            | Self::SelfEffect { .. }
            | Self::SceneAttack { .. }
            | Self::ActorScripts { .. } => return None,
        })
    }
}

/// Describes the attack of a Limit reel that stopped on a hit.
#[derive(Clone, Debug)]
pub(crate) struct ReelStrike {
    /// Kernel attack identity from `0x62` through `0x68`.
    pub attack: u16,
    /// Forces a critical hit; set when the reel stopped on its improved symbol.
    pub critical: bool,
    /// Recipients that preparation latches for every strike when the command's first pass
    /// starts; empty before that or when the strike found no recipient.
    pub targets: Vec<ActorId>,
}

/// Selects the symbol on which a Limit reel stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReelSymbol {
    /// Symbol 0: the reel's attack does not strike.
    Miss,
    /// Symbol 1: the reel's attack strikes.
    Hit,
    /// Symbol 2: the reel's attack strikes critically.
    Yeah,
}

/// Lists the symbol rows of Cait Sith's Slots that select an attack.
///
/// Row 0 calls a summon; rows 1 through 6 select kernel attacks `0x69` through `0x6e`.
/// Other combinations select kernel attack `0x6f`.
pub(crate) const SLOT_ROWS: [[u8; 3]; 7] = [
    [1, 1, 1],
    [0, 0, 0],
    [0, 0, 1],
    [2, 2, 2],
    [3, 3, 3],
    [4, 4, 4],
    [5, 5, 5],
];

/// Returns the kernel attack that Slots symbols select.
///
/// The summon row selects summon attack `0x38 + summon`; it selects `0x38` until
/// preparation rolls the summon.
pub(crate) fn slot_attack(symbols: &[u8; 3], summon: Option<u8>) -> u16 {
    match SLOT_ROWS.iter().position(|row| row == symbols) {
        Some(0) => 0x38 + u16::from(summon.unwrap_or(0)),
        Some(row) => 0x68 + row as u16,
        None => 0x6f,
    }
}

/// Describes a Limit reel of Tifa's reel window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LimitReel {
    /// Assignment cell `3 * level + position` that selects the reel's symbol sequence.
    pub candidate: usize,
    /// Kernel attack that a hit strikes with; absent when the reel's attack lies seven or
    /// more assignments after the character's first Limit attack.
    pub attack: Option<u16>,
}

impl LimitReel {
    /// Lists the learned reels at the selected level in reel order.
    ///
    /// A reel attack at assignment offset `n` from the character's first Limit attack
    /// strikes with kernel attack `0x62 + n`.
    pub(crate) fn list(
        catalog: &ItemCatalog,
        record: &CharacterState,
        level: &LimitLevel,
    ) -> Vec<Self> {
        let first = catalog.limit_attack(
            &record.character_id,
            &LimitLevel::First,
            &LimitAttackSlot::First,
        );
        catalog
            .limit_reels(record, level)
            .map(|(candidate, attack)| Self {
                candidate,
                attack: first
                    .and_then(|first| attack.id.checked_sub(first.id))
                    .filter(|offset| *offset < 7)
                    .map(|offset| 0x62 + offset),
            })
            .collect()
    }
}

impl ReelStrike {
    /// Builds the strikes of the reels that stopped on `symbols`, in reel order.
    ///
    /// `symbols` pairs with `reels`; unpaired entries of either list are ignored.
    pub(crate) fn from_symbols(reels: &[LimitReel], symbols: &[ReelSymbol]) -> Vec<Self> {
        reels
            .iter()
            .zip(symbols)
            .filter(|(_, symbol)| **symbol != ReelSymbol::Miss)
            .filter_map(|(reel, symbol)| {
                Some(Self {
                    attack: reel.attack?,
                    critical: *symbol == ReelSymbol::Yeah,
                    targets: Vec::new(),
                })
            })
            .collect()
    }
}

/// Requests a player command for an actor retained in player readiness.
#[derive(Debug)]
pub(crate) struct PlayerIntent {
    /// Scene-owned identity of the selecting actor.
    pub actor: ActorId,
    /// Selected mechanics and recipient identities.
    pub command: BattleCommand,
    /// Follows the preceding intent of a double command under the same readiness.
    ///
    /// Admission rejects it when the preceding intent was rejected.
    pub follow: bool,
}

/// Retains player intents until fixed acceptance consumes them.
#[derive(Component, Default)]
pub(crate) struct CommandIntents {
    /// Input-produced intents consumed in arrival order at the next fixed tick.
    pub queue: VecDeque<PlayerIntent>,
}

/// Owns accepted command work through pending, deferred and active phases.
#[derive(Debug)]
pub(crate) struct QueuedCommand {
    /// Scene-owned acting identity, retained through completion or cancellation.
    pub actor: ActorId,
    /// Mechanics selected during acceptance.
    pub command: BattleCommand,
    /// Priority retained when an actor resumes deferred work.
    pub class: SchedulingClass,
    /// Item unit owned until preparation consumes it or cancellation returns it.
    pub reservation: Option<ItemReservation>,
    /// Waives MP, summon-use and All-use costs for a Mime replay, which owns no reservation.
    pub mimed: bool,
    /// Party member whose turn a Manipulate attack consumes; completion empties its gauge.
    pub controller: Option<ActorId>,
    /// Second action of a double command, recorded beside the first for Mime.
    pub follow: bool,
    /// Quadra Magic casts remaining after the current one; absent outside Quadra Magic.
    ///
    /// Preparation of the first cast sets three remaining casts. Later casts cost
    /// nothing and strike a random recipient. Resolution clears the count of a first
    /// cast that leaves no living recipient, and zeroes it in a later cast.
    pub quadra: Option<u8>,
}

impl QueuedCommand {
    /// Returns whether this command plays a Quadra Magic cast after the first.
    pub(crate) fn quadra_repeat(&self) -> bool {
        self.quadra.is_some_and(|remaining| remaining < 3)
    }

    /// Returns whether another pass of the same action follows the pass that
    /// produced `result`: a [`BattleCommand::next_pass`] or a remaining Quadra
    /// Magic cast.
    pub(crate) fn continues(&self, result: &ActionResult) -> bool {
        self.command.next_pass(result).is_some()
            || self.quadra.is_some_and(|remaining| remaining > 0)
    }
}

/// Retains command-lane work in arrival order within its scheduling class.
#[derive(Debug)]
pub(crate) enum QueuedWork {
    /// Executes mechanics for a combat actor.
    Command(
        /// Actor-owned mechanics and unconsumed inventory ownership.
        QueuedCommand,
    ),
    /// Presents text emitted by an actor or formation script.
    Message(
        /// Script-owned text and scheduling priority retained until selection.
        QueuedMessage,
    ),
    /// Holds later command selection until timed message display drains.
    WaitMessages(
        /// Script-owned barrier and command-hook context.
        MessageWait,
    ),
}

/// Retains accepted actor commands and messages until priority selection.
#[derive(Component, Default)]
#[require(TurnOwner)]
pub(crate) struct PendingCommands {
    /// Fixed scheduling classes, each retaining FIFO insertion order.
    pub lanes: [VecDeque<QueuedWork>; 7],
    /// Commands held by actor statuses, in deferral order.
    pub deferred: Vec<QueuedCommand>,
}

/// Remembers the actor whose turn the selector started last.
///
/// [`select`](super::select::select) sets it when it starts a turn command
/// (classes 5 and 6), naming the Manipulate controller for a controlled
/// enemy's attack. The turn ends, and the actor's ATB gauge empties, when the
/// selector starts another actor's turn or a selection pass finds no work, and
/// the actor has no turn command left. Counters, replays and messages run in
/// lower classes first, so the gauge stays full until they are done.
#[derive(Component, Default)]
pub(crate) struct TurnOwner(
    /// Actor whose turn ends next; `None` when no turn is open.
    pub Option<ActorId>,
);

/// Selects the execution phase owned by an accepted command.
#[derive(Debug)]
pub(crate) enum CommandPhase {
    /// Retains work awaiting definition and recipient preparation.
    Selected,
    /// Retains the preparation outcome until resolution consumes it.
    Prepared(
        /// Mechanics or preparation failure latched for this command.
        Result<ActionInvocation, PreparationFailure>,
    ),
    /// Retains the committed action identity until playback releases command ownership.
    Resolved(
        /// Resolution-owned action identity consumed by playback completion.
        ActionId,
    ),
}

/// Retains accepted work together with its current execution phase.
#[derive(Debug)]
pub(crate) struct CommandExecution {
    /// Accepted actor, selection, scheduling class and remaining item ownership.
    pub queued: QueuedCommand,
    /// Fixed-clock phase, cleared with the command on cancellation.
    pub phase: CommandPhase,
}

/// Retains selected mechanics until resolution and presentation release them.
#[derive(Component, Default)]
pub(crate) struct ActiveCommand {
    /// Selected execution, authoritative until completion or cancellation consumes it.
    pub current: Option<CommandExecution>,
}
