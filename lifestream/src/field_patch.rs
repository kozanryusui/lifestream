//! Installs development field patches from the command line.
//!
//! `--field-patch <FILE>` parses a patch file at startup and registers a
//! field data transform that applies it whenever its field loads. Reward
//! dialogs of the patch get a fixed test text. A log system reports every
//! script signal, so scene scripts can check that patched code ran. The
//! randomizer session replaces this development path with its own patches.

use lifestream_field::data::{FieldDataTransform, FieldDataTransforms};
use lifestream_field::vm::FieldScriptSignal;

use anyhow::{Context, Result};
use bevy::prelude::{App, MessageReader, Update};
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_formats::FLD;
use lifestream_lang::field::patch::{self, Patch};
use log::info;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

/// Text that replaces the reward dialogs of development patches.
const REWARD_TEXT: &str = "Received Test Item!";

/// Parses the patch files and registers their field data transform and the signal log.
///
/// Call it before the field plugins are added. Fails when a patch file cannot
/// be read or parsed.
pub fn install(app: &mut App, paths: &[PathBuf]) -> Result<()> {
    let mut patches: Vec<Patch> = Vec::with_capacity(paths.len());
    for path in paths {
        let text =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        patches.push(patch::parse(path.clone(), text)?);
    }
    let patches = Arc::new(patches);
    let transform: FieldDataTransform = Arc::new(move |name, _memory, vfs, field| {
        for patch in patches.iter().filter(|patch| patch.field == name) {
            let applied = patch::apply(patch, field, &|other| {
                vfs.get_parsed::<FLD>(&format!("ff7/data/field/{other}"))
            })?;
            for reward in &applied.rewards {
                let dialog = field
                    .dialogs
                    .get_mut(usize::from(reward.dialog))
                    .with_context(|| format!("reward dialog {} is missing", reward.dialog))?;
                *dialog = Text::<FieldText>::from_str_lossy(REWARD_TEXT);
            }
            info!(
                "Applied field patch {} to {name}",
                patch.source.path.display()
            );
        }
        Ok(())
    });
    app.world_mut()
        .get_resource_or_insert_with(FieldDataTransforms::default)
        .0
        .push(transform);
    app.add_systems(Update, log_script_signals);
    Ok(())
}

/// Logs the script signals of patched fields.
fn log_script_signals(mut signals: MessageReader<FieldScriptSignal>) {
    for FieldScriptSignal(signal) in signals.read() {
        info!(
            "Field script signal {} from entity {} at {:#06x} in field {}",
            signal.id,
            signal.entity.name(),
            signal.offset,
            signal.field_id
        );
    }
}
