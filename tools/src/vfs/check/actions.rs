//! Inspects battle action projections while checking kernel and scene archives.
//!
//! The compatibility scanner drives record projection and reports formula and
//! status-mode coverage. Scene summaries exclude unused attack identities.

use super::report::CheckOutcome;

use anyhow::{bail, Result};
use lifestream_formats::battle::action::{ActionDefinition, StatusDefinition};
use lifestream_formats::common::compression::gzip_sections;
use lifestream_formats::kernel::kernel1::raw::KernelFile;
use lifestream_formats::scene_file::{decompressed_collections, SceneFile};
use lifestream_formats::{Kernel1, Scene};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeMap;

/// Counts definition behavior across a source table.
#[derive(Default)]
struct Coverage {
    /// Number of source records projected during this scan.
    records: usize,
    /// Record counts keyed by effective formula name.
    formulas: BTreeMap<String, usize>,
    /// Record counts keyed by status mutation mode.
    statuses: BTreeMap<String, usize>,
    /// Record counts keyed by additional mechanical effect, without its argument.
    additional: BTreeMap<String, usize>,
}

impl Coverage {
    /// Adds a definition's formula, status mode and additional selector to the scan.
    fn include(&mut self, action: &ActionDefinition) {
        self.records += 1;
        *self
            .formulas
            .entry(format!("{:?}", action.damage.calculation.formula))
            .or_default() += 1;
        let mode = match &action.statuses {
            StatusDefinition::None => "None".to_owned(),
            StatusDefinition::Change { operation, .. } => format!("{operation:?}"),
            StatusDefinition::Captivity { mode, .. } => format!("Captivity({mode})"),
        };
        *self.statuses.entry(mode).or_default() += 1;
        if let Some(additional) = &action.additional {
            let name = format!("{additional:?}");
            let name = name.split([' ', '{']).next().unwrap_or_default().to_owned();
            *self.additional.entry(name).or_default() += 1;
        }
    }

    /// Prints source coverage for the compatibility scan.
    fn print(&self, source: &str) {
        println!("{source}: {} action definitions", self.records);
        println!("  formulas: {:?}", self.formulas);
        println!("  statuses: {:?}", self.statuses);
        println!("  additional: {:?}", self.additional);
    }
}

/// Checks kernel records and reports action projection coverage.
pub(super) fn kernel(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    match inspect_kernel(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Projects attack, item and weapon tables before the kernel owner is dropped.
///
/// Also checks the lossless layer: every section must write back to its
/// stock decompressed bytes, and the canonical packing must read back to the
/// same sections.
fn inspect_kernel(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = vfs.get(path)?;
    let sections: Vec<Vec<u8>> = gzip_sections(&stock)?
        .into_iter()
        .map(|(_, payload)| payload)
        .collect();
    let file = KernelFile::from_packed(&stock)?;
    for (index, (stock, written)) in sections.iter().zip(file.section_payloads()?).enumerate() {
        if *stock != written {
            bail!("KERNEL.BIN section {index} does not write back to its stock bytes");
        }
    }
    let repacked: Vec<Vec<u8>> = gzip_sections(&file.to_bytes()?)?
        .into_iter()
        .map(|(_, payload)| payload)
        .collect();
    if repacked != sections {
        bail!("the packed KERNEL.BIN does not read back to the stock sections");
    }
    let kernel = vfs.get_parsed::<Kernel1>(path)?;
    let mut attacks = Coverage::default();
    for attack in &kernel.attacks {
        attacks.include(&attack.action_definition());
    }
    attacks.print("Kernel attacks");
    let mut items = Coverage::default();
    for (index, item) in kernel.items.iter().enumerate() {
        let action = item.action_definition();
        items.include(&action);
        if index < 4 {
            println!("  item {index}: {action:?}");
        }
    }
    items.print("Kernel items");
    let mut weapons = Coverage::default();
    for (index, weapon) in kernel.weapons.iter().enumerate() {
        let attack = weapon.attack_definition();
        weapons.include(&attack.action);
        if matches!(index, 0 | 11 | 29) {
            println!("  weapon {index}: {attack:?}");
        }
    }
    weapons.print("Kernel weapons");
    Ok(())
}

/// Checks scene records and reports projection coverage for occupied attack slots.
pub(super) fn scene(vfs: &VFS, path: &VFSPath) -> CheckOutcome {
    match inspect_scene(vfs, path) {
        Ok(()) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Projects each scene attack whose archive identity is present.
///
/// Also checks the lossless layer: every collection must write back to its
/// stock decompressed bytes, and the canonical packing must read back to the
/// same collections.
fn inspect_scene(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = vfs.get(path)?;
    let collections = decompressed_collections(&stock)?;
    let file = SceneFile::from_packed(&stock)?;
    for (index, (bytes, record)) in collections.iter().zip(&file.collections).enumerate() {
        if record.to_bytes()? != *bytes {
            bail!("scene collection {index} does not write back to its stock bytes");
        }
    }
    let packed = file.to_bytes()?;
    if decompressed_collections(&packed)? != collections {
        bail!("the packed scene.bin does not read back to the stock collections");
    }
    file.block_lookup()?;
    let scene = vfs.get_parsed::<Scene>(path)?;
    let mut coverage = Coverage::default();
    for collection in &scene.battle_collections {
        for (id, attack) in collection.attack_id.iter().zip(&collection.attack_data) {
            if id.is_some() {
                coverage.include(&attack.action_definition());
            }
        }
    }
    coverage.print("Scene attacks");
    'formations: for (collection_index, collection) in scene.battle_collections.iter().enumerate() {
        for (slot, formation) in collection.formations.iter().enumerate() {
            if formation.iter().any(|actor| {
                actor.enemy_id.is_some()
                    && actor.targetable
                    && formation.iter().any(|earlier| {
                        earlier.enemy_id.is_some()
                            && earlier.targetable
                            && earlier.row < actor.row
                            && earlier.cover_categories & actor.cover_categories != 0
                    })
            }) {
                println!(
                    "Depth cover example: formation {}",
                    collection_index * 4 + slot
                );
                for (index, actor) in formation.iter().enumerate() {
                    if let Some(enemy_id) = actor.enemy_id {
                        println!(
                            "  slot {index}: enemy={} row={} cover={:#06x} targetable={}",
                            enemy_id, actor.row, actor.cover_categories, actor.targetable
                        );
                    }
                }
                break 'formations;
            }
        }
    }
    Ok(())
}
