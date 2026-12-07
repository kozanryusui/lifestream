//! Lists scene attack records with their names and mechanical selectors.
//!
//! The tool reads `scene.bin` through the VFS and prints each occupied attack
//! slot as collection, slot, attack id, name, calculation, power, additional
//! effect, statuses and targeting. Filters narrow the listing to an attack id or an
//! additional-effect selector. `--enemy-effects` instead prints a markdown
//! table of enemy-family effect ids (attack ids from `0x100`) with their
//! attacks, the enemies that list them and the formations those enemies join.

use crate::data::DataPath;

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{battle::action::AdditionalEffect, Scene};
use lifestream_vfs::VFSPath;

/// Selects installation data and attack filters.
#[derive(Args)]
pub struct Options {
    /// Prints only records with this attack id.
    #[arg(long)]
    attack: Option<u16>,
    /// Prints only records whose additional-effect selector has this hexadecimal value.
    #[arg(long, value_parser = |value: &str| u8::from_str_radix(value, 16))]
    additional: Option<u8>,
    /// Prints a markdown table of enemy-family effect ids instead of the records.
    #[arg(long)]
    enemy_effects: bool,
}

/// Collects the scene users of an enemy-family effect id.
#[derive(Default)]
struct EffectUsers {
    /// Attack ids with their names.
    attacks: BTreeMap<u16, String>,
    /// Enemy ids with their names, for enemies that list one of the attacks.
    enemies: BTreeMap<u16, String>,
    /// Formation ids (collection index times four plus formation index) that contain such an enemy.
    formations: BTreeSet<usize>,
}

/// Prints the enemy-family effect ids with their attacks, enemies and formations.
///
/// An enemy counts as a user when its action list holds the attack; the AI may
/// never select it.
fn print_enemy_effects(scene: &Scene) {
    let mut users = BTreeMap::<u8, EffectUsers>::new();
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        for (slot, (attack, id)) in collection
            .attack_data
            .iter()
            .zip(&collection.attack_id)
            .enumerate()
        {
            // Attack ids below 0x100 select the Magic, summon, Enemy Skill and Limit families.
            let Some(id) = id.filter(|id| *id >= 0x100) else {
                continue;
            };
            let Some(effect) = attack.action_definition().presentation.effect else {
                continue;
            };
            let entry = users.entry(effect).or_default();
            let name = collection
                .attack_names
                .get(slot)
                .map(|name| name.to_string())
                .unwrap_or_default();
            entry.attacks.entry(id).or_insert(name);
            for (enemy_id, enemy) in collection.enemy_ids.iter().zip(&collection.enemy_data) {
                if !enemy.attack_ids.contains(&Some(id)) {
                    continue;
                }
                entry
                    .enemies
                    .entry(*enemy_id)
                    .or_insert_with(|| enemy.name.to_string());
                for (formation, slots) in collection.formations.iter().enumerate() {
                    if slots.iter().any(|slot| slot.enemy_id == Some(*enemy_id)) {
                        entry.formations.insert(index * 4 + formation);
                    }
                }
            }
        }
    }
    println!("| Effect | Attacks | Enemies | Formations | First formation |");
    println!("| --- | --- | --- | ---: | ---: |");
    for (effect, entry) in &users {
        let attacks = entry
            .attacks
            .iter()
            .map(|(id, name)| format!("{id:#x} {name}"))
            .collect::<Vec<_>>()
            .join(", ");
        let enemies = entry
            .enemies
            .iter()
            .map(|(id, name)| format!("{name} ({id})"))
            .collect::<Vec<_>>()
            .join(", ");
        let first = entry
            .formations
            .first()
            .map(|formation| formation.to_string())
            .unwrap_or_else(|| "-".to_string());
        println!(
            "| `{effect:#04x}` | {attacks} | {enemies} | {} | {first} |",
            entry.formations.len()
        );
    }
}

/// Prints the occupied scene attack slots that pass the filters.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    if args.enemy_effects {
        print_enemy_effects(&scene);
        return Ok(());
    }
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        for (slot, (attack, id)) in collection
            .attack_data
            .iter()
            .zip(&collection.attack_id)
            .enumerate()
        {
            let Some(id) = id.filter(|id| args.attack.is_none_or(|wanted| wanted == *id)) else {
                continue;
            };
            let definition = attack.action_definition();
            let additional = definition.additional.as_ref();
            // The selector filter compares effect variants, whatever their arguments.
            if args.additional.is_some_and(|wanted| {
                additional.is_none_or(|effect| {
                    mem::discriminant(effect)
                        != mem::discriminant(&AdditionalEffect::from_raw(wanted, 0))
                })
            }) {
                continue;
            }
            let name = collection
                .attack_names
                .get(slot)
                .map(|name| name.to_string())
                .unwrap_or_default();
            println!(
                "{index}/{slot} attack {id} {name:?}: effect={:x?} calculation={:?} power={} elements={:?} mp={} additional={additional:x?} statuses={:?} targets={:?}",
                definition.presentation.effect, definition.damage.calculation, definition.damage.power, definition.damage.elements, definition.mp_cost, definition.statuses, definition.targets
            );
        }
    }
    Ok(())
}
