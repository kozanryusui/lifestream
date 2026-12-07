//! Prints the level and stats of every enemy of `scene.bin` as a table.
//!
//! The command reads `scene.bin` through the VFS. Each enemy id prints once,
//! from the first collection that holds it, with the formations that place
//! it. The output is tab-separated with a header row, for analysis of how the
//! stats grow with the level.

use crate::data::DataPath;

use lifestream_formats::Scene;
use lifestream_vfs::VFSPath;

use anyhow::Result;
use clap::Args;
use std::collections::BTreeMap;

/// Takes no options.
#[derive(Args)]
pub struct Options {}

/// Prints the table.
pub fn run(_args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    // Formations that place each enemy, by enemy id.
    let mut formations: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        for (slot, members) in collection.formations.iter().enumerate() {
            let used = collection
                .battle_configs
                .get(slot)
                .is_some_and(|config| config.location_id.is_some());
            if !used {
                continue;
            }
            for id in members.iter().filter_map(|member| member.enemy_id) {
                let list = formations.entry(id).or_default();
                let formation = index * 4 + slot;
                if !list.contains(&formation) {
                    list.push(formation);
                }
            }
        }
    }
    println!("id\tname\tlevel\thp\tmp\tstrength\tdefense\tmagic\tmagic_defense\tspeed\tluck\tevade\texp\tap\tgil\tformations");
    let mut printed = BTreeMap::new();
    for collection in &scene.battle_collections {
        for (id, enemy) in collection.enemy_ids.iter().zip(&collection.enemy_data) {
            if printed.contains_key(id) {
                continue;
            }
            let Some(used) = formations.get(id) else {
                continue;
            };
            printed.insert(*id, ());
            let used: Vec<String> = used.iter().map(ToString::to_string).collect();
            println!(
                "{id}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                enemy.name,
                enemy.level,
                enemy.hp,
                enemy.mp,
                enemy.strength,
                enemy.defense_physical,
                enemy.magic,
                enemy.defense_magic,
                enemy.speed,
                enemy.luck,
                enemy.evade,
                enemy.exp,
                enemy.ap,
                enemy.gil,
                used.join(",")
            );
        }
    }
    Ok(())
}
