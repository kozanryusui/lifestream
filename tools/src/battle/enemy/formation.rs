//! Resolves formation slots to enemy packages and action stream selections.

use super::attacks::print_action_animation_table;

use anyhow::{bail, Context, Result};
use lifestream_formats::Scene;
use lifestream_vfs::{VFSPath, VFS};

/// Preferred virtual path for English `scene.bin`.
const LANG_EN_SCENE_PATH: &str = "/ff7/data/lang-en/battle/scene.bin";

/// Fallback virtual path for `scene.bin` in battle data roots.
const BATTLE_SCENE_PATH: &str = "/ff7/data/battle/scene.bin";

/// Formation enemy package target with optional action animation ids.
pub(super) struct FormationEnemyInfo {
    /// Raw enemy id from `scene.bin`.
    pub(super) enemy_id: u16,
    /// Actor animation stream ids referenced by this enemy's action table.
    pub(super) animation_stream_ids: Vec<u8>,
}
/// Resolves unique enemy package targets for a global formation id.
pub(super) fn resolve_formation_enemies(
    vfs: &VFS,
    formation_id: usize,
    print_animations: bool,
    print_attack_data: bool,
) -> Result<Vec<FormationEnemyInfo>> {
    let scene_path = scene_path(vfs).context("scene.bin was not found in the VFS")?;
    let scene = vfs
        .get_parsed::<Scene>(&scene_path)
        .with_context(|| format!("failed to parse {scene_path}"))?;
    let collection_index = formation_id / 4;
    let formation_index = formation_id % 4;
    let collection = scene.battle_collections.get(collection_index).with_context(|| {
        format!(
            "formation {formation_id} uses scene collection {collection_index}, but scene.bin contains {} collections",
            scene.battle_collections.len()
        )
    })?;
    let formation = collection
        .formations
        .get(formation_index)
        .with_context(|| format!("formation index {formation_index} is out of range"))?;
    let mut enemies: Vec<FormationEnemyInfo> = Vec::new();

    println!("formation id: {formation_id} (0x{formation_id:x})");
    println!("scene path: {scene_path}");
    println!("battle collection: {collection_index}");
    println!("formation index: {formation_index}");
    if let Some(config) = collection.battle_configs.get(formation_index) {
        println!(
            "layout: {:?}, escapable: {}, victory pose: {}, preemptive allowed: {}, escape counter: {}",
            config.layout,
            config.escapable,
            config.victory_pose,
            config.preemptive_allowed,
            config.escape_counter
        );
    }
    println!("scene enemy ids: {:?}", collection.enemy_ids);
    println!("slots:");

    for (slot_index, slot) in formation.iter().enumerate() {
        let Some(enemy_id) = slot.enemy_id else {
            println!("  [{slot_index}] empty");
            continue;
        };

        let scene_enemy_index = collection.enemy_ids.iter().position(|id| *id == enemy_id);
        let scene_enemy_index_text = scene_enemy_index
            .map(|index| index.to_string())
            .unwrap_or_else(|| "not in scene enemy table".to_owned());
        let enemy_name = scene_enemy_index
            .and_then(|index| collection.enemy_data.get(index))
            .map(|enemy| enemy.name.to_utf8())
            .unwrap_or_else(|| "unknown".to_owned());
        println!(
            "  [{slot_index}] enemy {} \"{}\" scene-index {} pos ({}, {}, {}) row {} cover categories 0x{:04x} visible {} targetable {} face-away {} main-script {} unknown-4 {}",
            enemy_id,
            enemy_name,
            scene_enemy_index_text,
            slot.position.x,
            slot.position.y,
            slot.position.z,
            slot.row,
            slot.cover_categories,
            slot.visible,
            slot.targetable,
            slot.face_away,
            slot.main_script_active,
            slot.display_eligible
        );
        if let Some(enemy) = scene_enemy_index.and_then(|index| collection.enemy_data.get(index)) {
            let items: Vec<String> = enemy
                .items
                .iter()
                .map(|slot| format!("{:?} {:?}", slot.kind, slot.item))
                .collect();
            println!(
                "      items: [{}] morph: {:?}",
                items.join(", "),
                enemy.morph
            );
        }

        let animation_stream_ids = if let Some(index) = scene_enemy_index {
            let enemy = collection
                .enemy_data
                .get(index)
                .context("scene enemy index resolved outside enemy data table")?;
            if print_animations || print_attack_data {
                print_action_animation_table(
                    index,
                    enemy_name.as_str(),
                    enemy.action_animation_ids.as_slice(),
                    enemy.attack_ids.as_slice(),
                    enemy.attack_camera_ids.as_slice(),
                    collection.attack_id.as_slice(),
                    collection.attack_names.as_slice(),
                    collection.attack_data.as_slice(),
                    print_attack_data,
                );
            }
            unique_animation_stream_ids(enemy.action_animation_ids.as_slice())
        } else {
            Vec::new()
        };

        if let Some(enemy) = enemies.iter_mut().find(|enemy| enemy.enemy_id == enemy_id) {
            merge_animation_stream_ids(&mut enemy.animation_stream_ids, animation_stream_ids);
        } else {
            enemies.push(FormationEnemyInfo {
                enemy_id,
                animation_stream_ids,
            });
        }
    }

    if enemies.is_empty() {
        bail!("formation {formation_id} does not contain enemy slots");
    }

    let enemy_ids = enemies
        .iter()
        .map(|enemy| enemy.enemy_id)
        .collect::<Vec<_>>();
    println!("unique enemy ids: {:?}", enemy_ids);

    Ok(enemies)
}

/// Returns the first known `scene.bin` path present in the [`VFS`].
fn scene_path(vfs: &VFS) -> Option<VFSPath> {
    for path in [LANG_EN_SCENE_PATH, BATTLE_SCENE_PATH] {
        let vfs_path = VFSPath::from(path);
        if vfs.file_exists(&vfs_path) {
            return Some(vfs_path);
        }
    }

    None
}
/// Collects unique actor animation stream ids in scene action order.
fn unique_animation_stream_ids(action_animation_ids: &[u8]) -> Vec<u8> {
    let mut stream_ids = Vec::new();
    for animation_id in action_animation_ids {
        if *animation_id == u8::MAX {
            continue;
        }
        if !stream_ids.contains(animation_id) {
            stream_ids.push(*animation_id);
        }
    }

    stream_ids
}

/// Appends actor animation stream ids that are not already present.
fn merge_animation_stream_ids(target: &mut Vec<u8>, source: Vec<u8>) {
    for animation_id in source {
        if !target.contains(&animation_id) {
            target.push(animation_id);
        }
    }
}
