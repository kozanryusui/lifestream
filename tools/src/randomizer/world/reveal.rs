//! Decides whether an enemy of a formation can die in the fight.
//!
//! An enemy check is credited when the enemy dies, so an enemy counts as a
//! source only when the player can defeat it:
//!
//! - A formation slot that starts visible and targetable counts.
//! - Any other slot counts when the scene AI reveals it: a script sets the
//!   visible (`0x01`), targetable (`0x08`) or AI (`0x10`) action flag of the
//!   actor. The enemy's own setup (kind 0) and pre-action (kind 7) scripts
//!   always run; its turn script (kind 1) runs only with the AI flag; its
//!   reaction and death scripts need it to be hit or to die first. A write in
//!   the script of another enemy or of the formation counts for every hidden
//!   enemy of the collection, because the target mask is not traced.
//! - `[[hidden_enemy]]` entries of `world.toml` decide what the data does not
//!   settle and override the rules above.
//!
//! The Appear action opcode (`e1`) shows only actors with the visible flag
//! and does not make them targetable, so it does not change the decision.

use super::input::HiddenEnemy;

use anyhow::{Context, Result};
use lifestream_formats::battle::{AiArenaLayout, AiScriptArena};
use lifestream_formats::{BattleCollection, FormationData};
use lifestream_vm_battle::instruction::Instruction;
use lifestream_vm_battle::BattleProgram;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

/// VM bit address of the first action flag bit of an actor: status offset
/// `0x04` times 8 above the status window at `0x4000`.
const ACTION_FLAGS: u16 = 0x4000 + 0x04 * 8;

/// Action flag bits that reveal an actor: visible (bit 0), targetable (bit 3)
/// and AI-driven (bit 4).
const REVEAL_BITS: [u16; 3] = [ACTION_FLAGS, ACTION_FLAGS + 3, ACTION_FLAGS + 4];

/// VM address of the mask of the script's own actor.
const SELF_MASK: u16 = 0x2060;

/// Script kinds of an enemy that run without the enemy being hit or dying:
/// setup (0) and pre-action (7). The turn script (1) needs the AI flag.
const UNCONDITIONAL_KINDS: [usize; 2] = [0, 7];

/// Turn script kind, which runs only for actors with the AI flag.
const TURN_KIND: usize = 1;

/// Holds the reveal writes of a scene collection.
#[derive(Default)]
struct Reveals {
    /// Scene enemy index 0 to 2 and script kind of the writes into the
    /// enemy's own flags.
    own: Vec<(usize, usize)>,
    /// Writers into the flags of other actors: an enemy index, or `None` for
    /// the formation scripts.
    others: Vec<Option<usize>>,
}

/// Decides the reveal of hidden formation slots, with the hand-reviewed
/// entries and a cache of the collection scripts.
pub struct RevealRules<'a> {
    /// Hand-reviewed decisions per enemy id.
    entries: &'a [HiddenEnemy],
    /// Reveal writes per collection index.
    collections: BTreeMap<usize, Reveals>,
    /// Enemy ids of the entries that a decision used.
    pub used: BTreeSet<u16>,
}

impl<'a> RevealRules<'a> {
    /// Creates the rules with the hand-reviewed entries.
    pub fn new(entries: &'a [HiddenEnemy]) -> Self {
        Self {
            entries,
            collections: BTreeMap::new(),
            used: BTreeSet::new(),
        }
    }

    /// Returns whether the enemy of a formation slot can die in the fight.
    ///
    /// `collection` is the scene collection of the formation and `index` its
    /// collection index.
    pub fn counts(
        &mut self,
        collection: &BattleCollection,
        index: usize,
        slot: &FormationData,
    ) -> Result<bool> {
        let Some(enemy) = slot.enemy_id else {
            return Ok(false);
        };
        if slot.visible && slot.targetable {
            return Ok(true);
        }
        if let Some(entry) = self.entries.iter().find(|entry| entry.enemy == enemy) {
            self.used.insert(enemy);
            return Ok(entry.counts);
        }
        let reveals = match self.collections.entry(index) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(
                reveals(collection).with_context(|| format!("scene collection {index} AI"))?,
            ),
        };
        let scene_index = collection.enemy_ids.iter().position(|id| *id == enemy);
        let own = reveals.own.iter().any(|(writer, kind)| {
            Some(*writer) == scene_index
                && (UNCONDITIONAL_KINDS.contains(kind)
                    || (*kind == TURN_KIND && slot.main_script_active))
        });
        let other = reveals
            .others
            .iter()
            .any(|writer| writer.is_none() || *writer != scene_index);
        Ok(own || other)
    }
}

/// Returns the writes of nonzero values into reveal bits in the formation
/// and enemy scripts of a collection.
///
/// A write is the sequence mask address, flag bit address, mask narrowing,
/// nonzero literal and store, which the shipped scripts use for every flag
/// write.
fn reveals(collection: &BattleCollection) -> Result<Reveals> {
    let mut found = Reveals::default();
    let arenas = [
        (
            false,
            AiScriptArena::from_parts(
                &collection.formation_script_offsets,
                &collection.formation_script_data,
                &AiArenaLayout::Formation,
            )?,
        ),
        (
            true,
            AiScriptArena::from_parts(
                &collection.enemy_script_offsets,
                &collection.enemy_script_data,
                &AiArenaLayout::Enemy,
            )?,
        ),
    ];
    for (enemy, arena) in arenas {
        let program = BattleProgram::compile(arena)?;
        for (group, kind, script) in program.entries() {
            let instructions: Vec<&Instruction> = script
                .listing()
                .map(|(_, entry)| &entry.instruction)
                .collect();
            for window in instructions.windows(5) {
                let [Instruction::Immediate {
                    width: 2,
                    value: mask,
                }, Instruction::Immediate {
                    width: 0,
                    value: bit,
                }, Instruction::NarrowMask, Instruction::Literal { value, .. }, Instruction::Store] =
                    window
                else {
                    continue;
                };
                if *value == 0 || !REVEAL_BITS.contains(bit) {
                    continue;
                }
                match (enemy, *mask == SELF_MASK) {
                    (true, true) => found.own.push((group, kind)),
                    (true, false) => found.others.push(Some(group)),
                    (false, _) => found.others.push(None),
                }
            }
        }
    }
    Ok(found)
}
