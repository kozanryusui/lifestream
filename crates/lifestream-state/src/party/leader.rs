//! The party leader and the seat that scripts know the leader by.
//!
//! Field scripts control Cloud. A game that lets other characters lead stores
//! its leader in the save extension, and the leader takes Cloud's seat: the
//! identity Cloud in a script means the leader, and the identity of the leader
//! means Cloud. The exchange is its own inverse, so
//! [`FF7Memory::seat`] translates in both directions.
//!
//! Field party slots hold script identities, because scripts also read and
//! write these bytes as variables. The menu party, records, PHS availability
//! and PHS locks hold real identities. Without a leader value both are equal.
//!
//! Scenes that put a certain character into the party rest the party of the
//! player first ([`FF7Memory::rest_party`]). Cloud then leads, so that every
//! script identity is the real one, until [`FF7Memory::return_party`].

use crate::FF7Memory;
use lifestream_formats::{CharacterId, PARTY_SLOT_COUNT};
use serde::{Deserialize, Serialize};
use std::array;

/// Holds the leader and the party of the player during a scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RestingParty {
    /// Party leader.
    leader: CharacterId,
    /// Members in PHS order, as real identities.
    members: [CharacterId; PARTY_SLOT_COUNT],
    /// Members in battle order.
    battle_order: [CharacterId; PARTY_SLOT_COUNT],
}

/// Returns whether a party slot holds a character.
fn is_member(member: &CharacterId) -> bool {
    !matches!(member, CharacterId::None | CharacterId::Blocked)
}

impl FF7Memory {
    /// Returns the party leader, or [`None`] when Cloud always leads.
    ///
    /// The leader stays set while scripts take the character out of the party.
    pub fn leader(&self) -> Option<CharacterId> {
        self.extension.leader
    }

    /// Returns whether the party of the player rests during a scene.
    pub fn party_rests(&self) -> bool {
        self.extension.resting_party.is_some()
    }

    /// Stores the leader and the party of the player and makes Cloud the leader.
    ///
    /// The members stay. Changes nothing while a party rests already or when
    /// Cloud always leads.
    pub fn rest_party(&mut self) {
        let Some(leader) = self.extension.leader else {
            return;
        };
        if self.party_rests() {
            return;
        }
        let members = self.phs_party();
        self.extension.resting_party = Some(RestingParty {
            leader,
            members,
            battle_order: self.party_members(),
        });
        self.extension.leader = Some(CharacterId::Cloud);
        self.set_field_party_members(members);
    }

    /// Returns the stored leader and party after a scene; changes nothing
    /// without a resting party.
    pub fn return_party(&mut self) {
        let Some(party) = self.extension.resting_party.take() else {
            return;
        };
        self.extension.leader = Some(party.leader);
        self.set_field_party_members(party.members.map(|member| self.seat(member)));
        self.set_party_members(party.battle_order);
    }

    /// Translates between a script identity and the real identity.
    pub fn seat(&self, character: CharacterId) -> CharacterId {
        match self.extension.leader {
            Some(leader) if character == CharacterId::Cloud => leader,
            Some(leader) if character == leader => CharacterId::Cloud,
            _ => character,
        }
    }

    /// Returns the names of the nine characters that scripts name, as encoded
    /// record bytes.
    pub fn script_names(&self) -> [[u8; 12]; 9] {
        array::from_fn(|index| {
            u8::try_from(index)
                .ok()
                .and_then(CharacterId::from_raw)
                .and_then(|character| self.character_name(&self.seat(character)))
                .unwrap_or([0xff; 12])
        })
    }

    /// Returns indices into [`Self::script_names`] in dialog choice order.
    ///
    /// With a selectable leader, the participant dialog in `coloin1` uses
    /// field slots. Battle positions can differ after a leader change.
    pub fn script_party_names(&self) -> [Option<usize>; PARTY_SLOT_COUNT] {
        let members = if self.extension.leader.is_some() {
            self.field_party_members()
        } else {
            self.party_members()
        };
        members.map(|member| {
            let index = usize::from(member.to_raw());
            (index < 9).then_some(index)
        })
    }

    /// Returns the real identities in the field party slots.
    pub fn phs_party(&self) -> [CharacterId; PARTY_SLOT_COUNT] {
        self.field_party_members().map(|member| self.seat(member))
    }

    /// Replaces the party of a game with a selectable leader.
    ///
    /// The members are real identities in PHS order. The character in the
    /// first slot becomes the leader. The leader stays when that slot is empty,
    /// while the leader is locked or not available, which is how scripts split
    /// the party, and while the party of the player rests. Menu members that
    /// stay keep their battle positions.
    pub fn set_phs_party(&mut self, members: [CharacterId; PARTY_SLOT_COUNT]) {
        let held = self.party_rests()
            || self.extension.leader.is_some_and(|leader| {
                self.is_character_locked(&leader) || !self.is_character_available(&leader)
            });
        if is_member(&members[0]) && !held {
            self.extension.leader = Some(members[0]);
        }
        let seats = members.map(|member| self.seat(member));
        self.set_field_party_members(seats);
        self.reconcile_menu_party_from_field();
    }

    /// Moves the first member to an empty first slot, so that the party has a
    /// leader when a party selection closes.
    ///
    /// A game without a leader value keeps its slots.
    pub(crate) fn fill_leader_slot(&mut self) {
        if self.extension.leader.is_none() {
            return;
        }
        let mut members = self.phs_party();
        if is_member(&members[0]) {
            return;
        }
        if let Some(next) = members.iter().position(is_member) {
            members.swap(0, next);
            self.set_phs_party(members);
        }
    }
}
