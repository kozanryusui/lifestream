//! Resolves battle message substitutions against names and kernel text.
//!
//! Message start snapshots actor names and reads persistent character names.
//! Expansion produces encoded glyphs and formatting for the HUD. Bounded work
//! reports malformed references or cyclic kernel substitutions to the caller.

use crate::combatant::{enemy::EnemyMember, party::PartyMember, state::AiActor};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{ItemCatalog, KernelText};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Character, Field, Text},
    CharacterId, ItemId,
};

/// Maximum encoded characters or pending substitutions accepted per message.
const CHARACTER_LIMIT: usize = 4096;
/// Maximum nested kernel-entry substitutions accepted before reporting a cycle.
const DEPTH_LIMIT: u8 = 32;

/// Expands a message when its selected command starts on the fixed clock.
///
/// Numbers use unsigned decimal digits. Missing actor or character identities
/// emit no text. Kernel references must select an existing section and entry.
pub(super) fn resolve(world: &mut World, characters: &[Character]) -> Result<Vec<Character>> {
    ensure!(
        characters.len() <= CHARACTER_LIMIT,
        "battle text exceeds character limit"
    );
    let mut actors = world.query::<(&AiActor, Option<&PartyMember>, Option<&EnemyMember>)>();
    let names: Vec<_> = actors
        .iter(world)
        .filter_map(|(actor, party, enemy)| {
            let name = party
                .map(|party| party.initial.name.clone())
                .or_else(|| enemy.map(|enemy| enemy.name.clone()))?;
            Some((usize::from(&actor.slot), name))
        })
        .collect();
    let game = world
        .get_resource::<GameMemory>()
        .context("message memory is absent")?;
    let catalog = world
        .get_resource::<ItemCatalog>()
        .context("message item catalog is absent")?;
    let kernel = world
        .get_resource::<KernelText>()
        .context("message kernel text is absent")?;
    let mut pending: Vec<_> = characters
        .iter()
        .rev()
        .map(|character| (character, 0u8))
        .collect();
    let mut output = Vec::new();
    while let Some((character, depth)) = pending.pop() {
        ensure!(
            depth <= DEPTH_LIMIT,
            "battle text substitution exceeds nesting limit"
        );
        let entry = match character {
            Character::NameCharacterBattle(value) => {
                // A shared record names only the identity that it holds.
                let name = u8::try_from(*value)
                    .ok()
                    .and_then(CharacterId::from_raw)
                    .and_then(|id| {
                        game.memory
                            .character_record(&id)
                            .filter(|record| record.character_id == id)
                    })
                    .map(|record| record.name);
                if let Some(name) = name {
                    output.extend(Text::<Field>::parse(&name)?.text);
                }
                None
            }
            Character::Number(value) => {
                output.extend(Text::<Field>::from_str_lossy(value.to_string()).text);
                None
            }
            Character::NameTarget(value) => names
                .iter()
                .find_map(|(lane, name)| (*lane == usize::from(*value)).then_some(name.as_slice())),
            Character::NameTargetLetter(value) => {
                if *value < 26 {
                    // Designation values count upward from zero at A.
                    output.push(Character::Unicode(char::from(b'A' + *value as u8)));
                }
                None
            }
            Character::NameItem(value) => ItemId::new(*value)
                .and_then(|item| catalog.item(&item))
                .map(|item| item.name.as_slice()),
            Character::NameUsedSkill(value) | Character::NameWeakElement(value) => {
                let section = if matches!(character, Character::NameUsedSkill(_)) {
                    9
                } else {
                    16
                };
                Some(
                    kernel
                        .sections
                        .get(section)
                        .and_then(|entries| entries.get(usize::from(*value)))
                        .context("battle text references an absent kernel entry")?
                        .as_slice(),
                )
            }
            Character::NameText { family, index } => Some(
                kernel
                    .sections
                    .get(usize::from(*family))
                    .and_then(|entries| entries.get(usize::from(*index)))
                    .context("battle text references an absent kernel section entry")?
                    .as_slice(),
            ),
            Character::Compression(_) => {
                anyhow::bail!("battle message retains a compression token")
            }
            _ => {
                output.push(character.clone());
                None
            }
        };
        if let Some(entry) = entry {
            ensure!(
                pending.len().saturating_add(entry.len()) <= CHARACTER_LIMIT,
                "battle text substitution exceeds character limit"
            );
            pending.extend(entry.iter().rev().map(|character| (character, depth + 1)));
        }
        ensure!(
            output.len() <= CHARACTER_LIMIT,
            "battle text exceeds character limit"
        );
    }
    Ok(output)
}
