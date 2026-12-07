//! Prints scene action mappings and named kernel attack records.

use anyhow::{Context, Result};
use lifestream_formats::{
    common::text::{Battle, Text},
    kernel::{kernel1::attack::Attack, Kernel1, Kernel2},
};
use lifestream_vfs::{VFSPath, VFS};

/// Preferred virtual path for English `kernel.bin`.
const LANG_EN_KERNEL_PATH: &str = "/ff7/data/lang-en/kernel/kernel.bin";

/// Preferred virtual path for English `kernel2.bin`.
const LANG_EN_KERNEL2_PATH: &str = "/ff7/data/lang-en/kernel/kernel2.bin";

/// Prints action table rows with their attack, camera, and actor stream ids.
pub(super) fn print_action_animation_table(
    scene_enemy_index: usize,
    enemy_name: &str,
    action_animation_ids: &[u8],
    attack_ids: &[Option<u16>],
    attack_camera_ids: &[Option<u16>],
    scene_attack_ids: &[Option<u16>],
    attack_names: &[Text<Battle>],
    attack_data: &[Attack],
    print_attack_data: bool,
) {
    println!("  action animations for scene enemy {scene_enemy_index} \"{enemy_name}\":");
    for (action_index, animation_id) in action_animation_ids.iter().enumerate() {
        let (Some(attack_id), Some(camera_id)) = (
            attack_ids.get(action_index),
            attack_camera_ids.get(action_index),
        ) else {
            continue;
        };
        let Some(attack_id) = attack_id else {
            continue;
        };
        let attack_index = scene_attack_ids
            .iter()
            .position(|scene_attack_id| *scene_attack_id == Some(*attack_id));
        let attack_name = attack_index
            .and_then(|index| attack_names.get(index))
            .map(|name| name.to_utf8())
            .unwrap_or_default();
        println!(
            "    action {action_index:02}: stream {animation_id:02} attack 0x{attack_id:04x} \"{attack_name}\" camera {camera_id:?}"
        );
        if print_attack_data {
            if let Some(attack) = attack_index.and_then(|index| attack_data.get(index)) {
                println!("      {attack:#?}");
            }
        }
    }
}

/// Prints kernel attack records whose skill names match requested filters.
pub(super) fn print_kernel_skill_attacks(vfs: &VFS, filters: &[String]) -> Result<()> {
    if filters.is_empty() {
        return Ok(());
    }

    let kernel_path = VFSPath::from(LANG_EN_KERNEL_PATH);
    let kernel2_path = VFSPath::from(LANG_EN_KERNEL2_PATH);
    let kernel1 = vfs
        .get_parsed::<Kernel1>(&kernel_path)
        .with_context(|| format!("failed to parse {LANG_EN_KERNEL_PATH}"))?;
    let kernel2 = vfs
        .get_parsed::<Kernel2>(&kernel2_path)
        .with_context(|| format!("failed to parse {LANG_EN_KERNEL2_PATH}"))?;
    let attacks = &kernel1.attacks;

    println!();
    println!("kernel skill attacks:");
    for filter in filters {
        let needle = filter.to_ascii_lowercase();
        println!("  filter: {filter}");
        let mut found = false;
        for (skill_index, skill_name) in kernel2.skill_names.iter().enumerate() {
            let name = skill_name.to_utf8();
            if !name.to_ascii_lowercase().contains(needle.as_str()) {
                continue;
            }

            found = true;
            println!("    skill {skill_index:03}: \"{name}\"");
            if let Some(attack) = attacks.get(skill_index) {
                println!("      {attack:#?}");
            } else {
                println!("      attack data: unavailable");
            }
        }
        if !found {
            println!("    no matching skill names");
        }
    }

    Ok(())
}
