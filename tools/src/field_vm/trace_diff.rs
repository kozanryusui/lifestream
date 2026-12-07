//! Compares two field script traces that the game wrote with `--vm-trace`.
//!
//! A trace holds one section per field load. Each entity line records the tick
//! and the busy script contexts after a change. The command pairs the sections
//! in order and compares each entity's sequence of contexts up to the last
//! change that both sections cover:
//!
//! | Result | Meaning |
//! | --- | --- |
//! | identical | same contexts at the same ticks |
//! | shifted | the shared changes match; some happen at other ticks, or one run has more changes |
//!
//! A change's shift is the tick distance to the nearest change with the same
//! contexts within two positions, so a short loop that runs once more in one
//! run does not count as a long shift.
//! | diverged | a shared change differs; the first difference is printed |
//!
//! The command fails when the field sequences differ or an entity diverged.

use anyhow::{bail, Context, Result};
use clap::Args;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// CLI arguments for the trace comparison.
#[derive(Args)]
pub struct Options {
    /// Reference trace, such as a baseline run.
    a: PathBuf,
    /// Trace to compare with the reference.
    b: PathBuf,
}

/// Holds the changes of one field load, keyed by entity slot.
struct Section {
    /// Field name of the load.
    field: String,
    /// Entity name and its changes as tick and contexts, per slot.
    entities: BTreeMap<usize, (String, Vec<(u64, String)>)>,
}

/// Changes before and after a change's position that can pair with it, one
/// iteration of a two-step loop.
const LOOP_WINDOW: usize = 2;

/// VM ticks before the shorter section's last change that bound the comparison.
const HORIZON_MARGIN: u64 = 5;

impl Section {
    /// Returns the tick of the latest change in the section.
    fn last_tick(&self) -> u64 {
        self.entities
            .values()
            .filter_map(|(_, changes)| changes.last().map(|(tick, _)| *tick))
            .max()
            .unwrap_or(0)
    }
}

/// Compares the traces and prints one line per entity that is not identical.
pub fn run(options: Options) -> Result<()> {
    let a = read(&options.a)?;
    let b = read(&options.b)?;
    let fields_a: Vec<&str> = a.iter().map(|section| section.field.as_str()).collect();
    let fields_b: Vec<&str> = b.iter().map(|section| section.field.as_str()).collect();
    if fields_a != fields_b {
        bail!("field sequences differ: {fields_a:?} and {fields_b:?}");
    }
    let (mut identical, mut shifted, mut diverged, mut max_shift) = (0, 0, 0, 0);
    for (section_a, section_b) in a.iter().zip(&b) {
        // One run can end a few VM ticks earlier, for example after a slower
        // load. Changes after the shorter section's last change, less a margin
        // for shifted changes, are not compared.
        let horizon = section_a
            .last_tick()
            .min(section_b.last_tick())
            .saturating_sub(HORIZON_MARGIN);
        let slots: Vec<&usize> = section_a
            .entities
            .keys()
            .chain(section_b.entities.keys())
            .collect();
        for slot in slots.into_iter().collect::<BTreeSet<_>>() {
            let empty = (String::new(), Vec::new());
            let (name, changes_a) = section_a.entities.get(slot).unwrap_or(&empty);
            let (_, changes_b) = section_b.entities.get(slot).unwrap_or(&empty);
            let changes_a: Vec<_> = changes_a
                .iter()
                .filter(|(tick, _)| *tick <= horizon)
                .collect();
            let changes_b: Vec<_> = changes_b
                .iter()
                .filter(|(tick, _)| *tick <= horizon)
                .collect();
            let first_difference = changes_a
                .iter()
                .zip(&changes_b)
                .position(|((_, context_a), (_, context_b))| context_a != context_b);
            match first_difference {
                Some(index) => {
                    diverged += 1;
                    println!(
                        "diverged {} {slot} {name}: change {index}: {:?} and {:?}",
                        section_a.field,
                        changes_a.get(index),
                        changes_b.get(index)
                    );
                }
                None => {
                    // Each change pairs with the nearest change of the same
                    // contexts within one loop iteration, so a short loop that
                    // runs once more before a long wait in one run does not
                    // count as a shift of the whole wait.
                    let shift = changes_a
                        .iter()
                        .enumerate()
                        .map(|(index, (tick_a, context_a))| {
                            changes_b
                                .iter()
                                .enumerate()
                                .skip(index.saturating_sub(LOOP_WINDOW))
                                .take(2 * LOOP_WINDOW + 1)
                                .filter(|(_, (_, context_b))| context_b == context_a)
                                .map(|(_, (tick_b, _))| tick_a.abs_diff(*tick_b))
                                .min()
                                .unwrap_or(0)
                        })
                        .max()
                        .unwrap_or(0);
                    if changes_a.len() != changes_b.len() {
                        // Waits that end on wall-clock time can run a loop once
                        // more in one run; the shared changes still match.
                        shifted += 1;
                        max_shift = max_shift.max(shift);
                        println!(
                            "shifted {} {slot} {name}: {} and {} changes, up to {shift} ticks",
                            section_a.field,
                            changes_a.len(),
                            changes_b.len()
                        );
                    } else if shift == 0 {
                        identical += 1;
                    } else {
                        shifted += 1;
                        max_shift = max_shift.max(shift);
                        println!(
                            "shifted {} {slot} {name}: up to {shift} ticks",
                            section_a.field
                        );
                    }
                }
            }
        }
    }
    println!(
        "{identical} identical, {shifted} shifted (up to {max_shift} ticks), {diverged} diverged"
    );
    if diverged > 0 {
        bail!("{diverged} entities diverged");
    }
    Ok(())
}

/// Reads a trace file into its field sections.
fn read(path: &Path) -> Result<Vec<Section>> {
    let text =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut sections: Vec<Section> = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if let Some(field) = line.strip_prefix("field ") {
            sections.push(Section {
                field: field.to_string(),
                entities: BTreeMap::new(),
            });
            continue;
        }
        let mut parts = line.splitn(4, ' ');
        let (Some(tick), Some(slot), Some(name)) = (parts.next(), parts.next(), parts.next())
        else {
            bail!("{}:{} is not a trace line", path.display(), number + 1);
        };
        let contexts = parts.next().unwrap_or_default().to_string();
        let tick: u64 = tick
            .parse()
            .with_context(|| format!("{}:{} has an invalid tick", path.display(), number + 1))?;
        let slot: usize = slot
            .parse()
            .with_context(|| format!("{}:{} has an invalid slot", path.display(), number + 1))?;
        let Some(section) = sections.last_mut() else {
            bail!(
                "{}:{} precedes the first field line",
                path.display(),
                number + 1
            );
        };
        section
            .entities
            .entry(slot)
            .or_insert_with(|| (name.to_string(), Vec::new()))
            .1
            .push((tick, contexts));
    }
    Ok(sections)
}
