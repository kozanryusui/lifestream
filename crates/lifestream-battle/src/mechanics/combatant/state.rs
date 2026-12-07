//! Defines actor-owned combat values consumed by fixed-clock battle systems.
//!
//! Construction installs these components after roster registration. Resolution
//! and AI mutate live values; party snapshots retain the starting loadout.
//! Scene teardown releases every combat component with its actor.

use super::{affinities::Affinities, modifiers::StatModifiers, status::StatusState};
use crate::actor::pose::{HurtAction, IdlePose};

use bevy::prelude::*;
use lifestream_formats::battle::action::StatLane;
use lifestream_vm_battle::actor::ActorSlot;

/// Holds current and maximum HP and MP values.
///
/// Hit snapshots, display levels and resource commits carry it as a value. The
/// live values of an actor sit in [`LiveVitals`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Vitals {
    /// Current HP in points; construction clamps it to the maximum.
    pub hp: u32,
    /// Maximum HP in points, supplied by the character projection or enemy definition.
    pub hp_max: u32,
    /// Current MP in points; construction clamps it to the maximum.
    pub mp: u16,
    /// Maximum MP in points, supplied by the character projection or enemy definition.
    pub mp_max: u16,
}

/// Retains an actor's live HP and MP.
///
/// Resolution, AI, status clocks and the battle rules change it when an action
/// starts. The values are visible only inside [`crate::mechanics`]; presentation
/// shows HP and MP through [`DisplayedActor`](crate::presentation::resources::DisplayedActor).
#[derive(Component, Clone, Debug)]
pub(crate) struct LiveVitals(pub(in crate::mechanics) Vitals);

/// Retains base combat statistics before temporary battle modifiers.
#[derive(Component, Clone, Debug)]
pub(crate) struct CombatStats {
    /// Experience level supplied by the actor's starting definition.
    pub level: u8,
    /// Physical attack strength in points.
    pub attack: u16,
    /// Magical attack strength in points.
    pub magic: u16,
    /// Physical defense in points; enemy construction doubles the scene value.
    pub defense: u16,
    /// Magical defense in points; enemy construction doubles the scene value.
    pub magic_defense: u16,
    /// Dexterity in points, used by accuracy and ATB.
    pub dexterity: u16,
    /// Luck in points, used by accuracy and critical chance.
    pub luck: u16,
    /// Physical evasion in percentage points; party values include Dexterity/4.
    pub evasion: u16,
    /// Magical evasion in percentage points.
    pub magic_evasion: u16,
}

/// Binds the actor's combat entity to its checked AI lane.
#[derive(Component, Clone, Debug)]
pub(crate) struct AiActor {
    /// Party lane zero through two or enemy lane four through nine.
    pub slot: ActorSlot,
}

/// Selects the source of ordinary commands for a combat actor.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) enum ControlOwner {
    /// Receives commands through player selection.
    Player,
    /// Receives commands through enemy turn scripts.
    EnemyAi,
}

/// Retains script-visible combat flags independently of model transforms.
///
/// Formation or party setup initializes the flags; AI scripts and action
/// resolution change them. The AI status image converts them to and from the
/// actor flag word with [`From`]; [`ActorFlags::other`] keeps the bits without
/// a known meaning.
#[derive(Component, Clone, Debug, Default)]
pub(crate) struct ActorFlags {
    /// Shows the model at battle start; presentation reads the setup snapshot only (raw `0x0001`).
    pub visible_at_start: bool,
    /// Places the actor in the second outer side group of a pincer layout (raw `0x0002`).
    pub second_outer_group: bool,
    /// Lets other actors start streams in this model; read from the setup snapshot (raw `0x0004`).
    pub hosts_child_streams: bool,
    /// Lets actions target the actor; Death clears it for enemies (raw `0x0008`).
    pub targetable: bool,
    /// Drives the actor's turns by AI scripts; party members skip the command prompt (raw `0x0010`).
    pub ai_controlled: bool,
    /// Halves physical damage while the actor defends (raw `0x0020`).
    pub defending: bool,
    /// Places the actor in the back row, which halves short-range damage (raw `0x0040`).
    pub back_row: bool,
    /// Selects the logical facing that back attacks compare (raw `0x0080`).
    pub facing: bool,
    /// Nullifies the amounts of physical actions against the actor (raw `0x0100`).
    pub nullifies_physical: bool,
    /// Nullifies the amounts of magical actions against the actor (raw `0x0200`).
    pub nullifies_magical: bool,
    /// Lets the actor's actions skip the status gate and the MP cost (raw `0x0400`).
    pub free_actions: bool,
    /// Marks an enemy behind a front-row enemy of the same cover category (raw `0x0800`).
    pub covered: bool,
    /// Makes the actor immune to Death; the death entry queues no death action (raw `0x1000`).
    pub death_immune: bool,
    /// Records that the death entry ran; revival clears it (raw `0x2000`).
    pub death_entry_ran: bool,
    /// Makes every action against the actor fail before the hit test (raw `0x4000`).
    pub untouchable: bool,
    /// Keeps the script-written bits without a known meaning, in their word positions.
    other: u32,
}

impl ActorFlags {
    /// Reports whether the actor still takes part in combat: targetable or AI-driven.
    pub fn in_combat(&self) -> bool {
        self.targetable || self.ai_controlled
    }

    /// Removes the actor from combat: neither targetable nor AI-driven.
    pub fn leave_combat(&mut self) {
        self.targetable = false;
        self.ai_controlled = false;
    }

    /// Reports whether the actor nullifies the amounts of actions on the given stat lane.
    pub fn nullifies(&self, lane: &StatLane) -> bool {
        if matches!(lane, StatLane::Physical) {
            self.nullifies_physical
        } else {
            self.nullifies_magical
        }
    }
}

/// Lists the actor flag word bits that [`ActorFlags`] names.
const NAMED_FLAGS: u32 = 0x7fff;

impl From<u32> for ActorFlags {
    /// Reads the actor flag word of the AI status image.
    fn from(word: u32) -> Self {
        Self {
            visible_at_start: word & 0x0001 != 0,
            second_outer_group: word & 0x0002 != 0,
            hosts_child_streams: word & 0x0004 != 0,
            targetable: word & 0x0008 != 0,
            ai_controlled: word & 0x0010 != 0,
            defending: word & 0x0020 != 0,
            back_row: word & 0x0040 != 0,
            facing: word & 0x0080 != 0,
            nullifies_physical: word & 0x0100 != 0,
            nullifies_magical: word & 0x0200 != 0,
            free_actions: word & 0x0400 != 0,
            covered: word & 0x0800 != 0,
            death_immune: word & 0x1000 != 0,
            death_entry_ran: word & 0x2000 != 0,
            untouchable: word & 0x4000 != 0,
            other: word & !NAMED_FLAGS,
        }
    }
}

impl From<&ActorFlags> for u32 {
    /// Writes the actor flag word of the AI status image.
    fn from(flags: &ActorFlags) -> Self {
        [
            (flags.visible_at_start, 0x0001),
            (flags.second_outer_group, 0x0002),
            (flags.hosts_child_streams, 0x0004),
            (flags.targetable, 0x0008),
            (flags.ai_controlled, 0x0010),
            (flags.defending, 0x0020),
            (flags.back_row, 0x0040),
            (flags.facing, 0x0080),
            (flags.nullifies_physical, 0x0100),
            (flags.nullifies_magical, 0x0200),
            (flags.free_actions, 0x0400),
            (flags.covered, 0x0800),
            (flags.death_immune, 0x1000),
            (flags.death_entry_ran, 0x2000),
            (flags.untouchable, 0x4000),
        ]
        .into_iter()
        .filter(|(set, _)| *set)
        .fold(flags.other, |word, (_, bit)| word | bit)
    }
}

/// Retains formation selection metadata and directional damage strength.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct TargetProperties {
    /// Formation row identifier; party construction selects row zero.
    pub row: u16,
    /// Formation cover-category mask; party construction starts without a category.
    pub cover: u16,
    /// Directional damage multiplier in eighths; party setup supplies 0x10.
    pub back_multiplier: u8,
}

/// Groups independently owned combat components for actor construction.
#[derive(Bundle, Clone)]
pub(crate) struct CombatBundle {
    /// Requested idle presentation retained for action playback.
    pub idle_pose: IdlePose,
    /// Default hurt response retained for action playback.
    pub hurt_action: HurtAction,
    /// Live resource values initialized from the starting actor definition.
    pub vitals: LiveVitals,
    /// Base combat statistics retained until battle mechanics alter them.
    pub stats: CombatStats,
    /// Temporary stat percentages initialized to zero for the accepted actor.
    pub modifiers: StatModifiers,
    /// Current statuses and the preceding transition snapshot.
    pub statuses: StatusState,
    /// Base element and status defenses.
    pub affinities: Affinities,
    /// Script-lane binding retained across presentation replacements.
    pub ai: AiActor,
    /// Owner supplying ordinary commands.
    pub control: ControlOwner,
    /// Live action and targeting flags.
    pub flags: ActorFlags,
    /// Formation row, covering categories and directional damage strength.
    pub target: TargetProperties,
}
