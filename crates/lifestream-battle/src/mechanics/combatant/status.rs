//! Owns combat status bits and their transition snapshot on actor entities.
//!
//! Construction supplies starting statuses. AI, hit application and timer expiry
//! update current bits on the fixed clock. Transition processing advances the
//! preceding snapshot; presentation consumes status changes separately.

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Returns the set member of a status for the constant sets below.
const fn bit(effect: StatusEffect) -> u32 {
    1 << effect as u32
}

/// Selects a set of combat statuses.
///
/// The set holds statuses [`StatusEffect::Death`] through
/// [`StatusEffect::Imprisoned`]. [`StatusEffect::None`] is never a member.
/// The AI status image converts it to and from its 32-bit word with [`From`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusSet {
    /// Member statuses, one bit per [`StatusEffect`] discriminant.
    bits: u32,
}

impl StatusSet {
    /// Lets physical actions hit for sure (raw `0x02404445`).
    ///
    /// The hit removes Sleep, Confusion and Manipulate later.
    pub const PHYSICAL_SURE_HIT: Self = Self {
        bits: bit(StatusEffect::Death)
            | bit(StatusEffect::Sleep)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Manipulate)
            | bit(StatusEffect::Paralysis),
    };
    /// Lets magic actions skip the accuracy rejection (raw `0x02004445`).
    pub const MAGIC_SURE_HIT: Self = Self {
        bits: bit(StatusEffect::Death)
            | bit(StatusEffect::Sleep)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Paralysis),
    };
    /// Stops an actor from reacting to hits with scripts or counters (raw `0x02404404`).
    pub const REACTION_BLOCKING: Self = Self {
        bits: bit(StatusEffect::Sleep)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Manipulate)
            | bit(StatusEffect::Paralysis),
    };
    /// Stops an actor from covering an ally (raw `0x86805c45`).
    pub const COVER_BLOCKING: Self = Self {
        bits: bit(StatusEffect::Death)
            | bit(StatusEffect::Sleep)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Frog)
            | bit(StatusEffect::Small)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Berserk)
            | bit(StatusEffect::Paralysis)
            | bit(StatusEffect::Darkness)
            | bit(StatusEffect::Imprisoned),
    };
    /// Stops counters and Sneak Attack from triggering (raw `0x82804c44`).
    pub const TRIGGER_BLOCKING: Self = Self {
        bits: bit(StatusEffect::Sleep)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Frog)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Berserk)
            | bit(StatusEffect::Paralysis)
            | bit(StatusEffect::Imprisoned),
    };
    /// Forces damage and healing amounts to zero and skips drains (raw `0x01004000`).
    pub const AMOUNT_IMMUNE: Self = Self {
        bits: bit(StatusEffect::Petrify) | bit(StatusEffect::Peerless),
    };
    /// Always lands when a party action requests it on a party target (raw `0x00900100`).
    pub const PARTY_FORCED: Self = Self {
        bits: bit(StatusEffect::Haste) | bit(StatusEffect::Shield) | bit(StatusEffect::Berserk),
    };
    /// Changes the actor speed; immunity to one implies immunity to both (raw `0x300`).
    pub const SPEED: Self = Self {
        bits: bit(StatusEffect::Haste) | bit(StatusEffect::Slow),
    };
    /// Lists the statuses that Resist blocks: all except Resist and Imprisoned (raw `0x5fffffff`).
    pub const RESIST_IMMUNITY: Self = Self {
        bits: !(bit(StatusEffect::Resist) | bit(StatusEffect::Imprisoned)),
    };
    /// Lists the statuses that Peerless blocks: all except Imprisoned (raw `0x7fffffff`).
    pub const PEERLESS_IMMUNITY: Self = Self {
        bits: !bit(StatusEffect::Imprisoned),
    };

    /// Lists the statuses that Petrify entry clears.
    pub const PETRIFY_CLEARED: Self = Self {
        bits: bit(StatusEffect::Sleep)
            | bit(StatusEffect::Poison)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Regenerate)
            | bit(StatusEffect::Manipulate)
            | bit(StatusEffect::DualDrain),
    };
    /// Lists the statuses that Death keeps besides the protected ones (raw `0x80001801`).
    pub const DEATH_KEPT: Self = Self {
        bits: bit(StatusEffect::Death)
            | bit(StatusEffect::Frog)
            | bit(StatusEffect::Small)
            | bit(StatusEffect::Imprisoned),
    };
    /// Lists the statuses that a transformation clears and blocks (raw `0x00800840`).
    pub const TRANSFORM_BLOCKED: Self = Self {
        bits: bit(StatusEffect::Confusion) | bit(StatusEffect::Frog) | bit(StatusEffect::Berserk),
    };
    /// Lists the statuses that select the weak idle pose (raw `0x0e20008c`).
    pub const WEAK_POSE: Self = Self {
        bits: bit(StatusEffect::Sleep)
            | bit(StatusEffect::Poison)
            | bit(StatusEffect::Silence)
            | bit(StatusEffect::DeathSentence)
            | bit(StatusEffect::Paralysis)
            | bit(StatusEffect::Darkness)
            | bit(StatusEffect::DualDrain),
    };
    /// Lists the statuses that the target-detail window names (raw `0x079cc7fc`).
    pub const LISTED: Self = Self {
        bits: bit(StatusEffect::Sleep)
            | bit(StatusEffect::Poison)
            | bit(StatusEffect::Sadness)
            | bit(StatusEffect::Fury)
            | bit(StatusEffect::Confusion)
            | bit(StatusEffect::Silence)
            | bit(StatusEffect::Haste)
            | bit(StatusEffect::Slow)
            | bit(StatusEffect::Stop)
            | bit(StatusEffect::Petrify)
            | bit(StatusEffect::Regenerate)
            | bit(StatusEffect::Reflect)
            | bit(StatusEffect::Dual)
            | bit(StatusEffect::Shield)
            | bit(StatusEffect::Berserk)
            | bit(StatusEffect::Peerless)
            | bit(StatusEffect::Paralysis)
            | bit(StatusEffect::Darkness),
    };

    /// Combines borrowed status identities into a set.
    pub fn from_effects<'effect>(effects: impl IntoIterator<Item = &'effect StatusEffect>) -> Self {
        let mut set = Self::default();
        for effect in effects {
            set.insert(effect);
        }
        set
    }

    /// Returns the set member of a status, or nothing for [`StatusEffect::None`].
    fn member(effect: &StatusEffect) -> u32 {
        1u32.checked_shl(u32::from(*effect as u8)).unwrap_or(0)
    }

    /// Reports whether the selected combat status is active.
    pub fn contains(&self, effect: &StatusEffect) -> bool {
        self.bits & Self::member(effect) != 0
    }

    /// Adds a status to the set.
    pub fn insert(&mut self, effect: &StatusEffect) {
        self.bits |= Self::member(effect);
    }

    /// Removes a status from the set.
    pub fn remove(&mut self, effect: &StatusEffect) {
        self.bits &= !Self::member(effect);
    }

    /// Reports whether the set has no statuses.
    pub fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// Reports whether both sets share a status.
    pub fn intersects(&self, other: &Self) -> bool {
        self.bits & other.bits != 0
    }

    /// Returns the statuses present in both sets.
    pub fn intersection(&self, other: &Self) -> Self {
        Self {
            bits: self.bits & other.bits,
        }
    }

    /// Returns the statuses present in either set.
    pub fn union(&self, other: &Self) -> Self {
        Self {
            bits: self.bits | other.bits,
        }
    }

    /// Returns the statuses of this set that `other` does not contain.
    pub fn difference(&self, other: &Self) -> Self {
        Self {
            bits: self.bits & !other.bits,
        }
    }

    /// Returns the statuses present in exactly one of the sets.
    pub fn symmetric_difference(&self, other: &Self) -> Self {
        Self {
            bits: self.bits ^ other.bits,
        }
    }

    /// Adds every status of `other`.
    pub fn insert_all(&mut self, other: &Self) {
        self.bits |= other.bits;
    }

    /// Removes every status of `other`.
    pub fn remove_all(&mut self, other: &Self) {
        self.bits &= !other.bits;
    }
}

impl From<u32> for StatusSet {
    /// Reads a status word of the AI status image.
    fn from(bits: u32) -> Self {
        Self { bits }
    }
}

impl From<&StatusSet> for u32 {
    /// Writes a status word of the AI status image.
    fn from(set: &StatusSet) -> Self {
        set.bits
    }
}

/// Retains authoritative statuses and the preceding transition state.
#[derive(Component, Clone, Debug)]
pub(crate) struct StatusState {
    /// Current combat statuses, authoritative until the next logic mutation.
    pub(in crate::mechanics) current: StatusSet,
    /// Statuses consumed by the preceding transition pass.
    pub(in crate::mechanics) previous: StatusSet,
    /// Statuses settled at the last action boundary.
    ///
    /// An action writes [`StatusState::current`] when it resolves, but the timer
    /// rates, readiness, command deferral, escape mobility, idle poses and menu
    /// readiness change only when no command is active, like the original's
    /// post-action state. [`crate::status::settle`] copies the current set then.
    pub settled: StatusSet,
    /// Remaining [`StatusEffect::Reflect`] bounces before the next bounce removes the status.
    ///
    /// Reflect entry sets three, so a temporary Reflect bounces four actions. Permanent Reflect ignores the count.
    pub reflections: u8,
}
