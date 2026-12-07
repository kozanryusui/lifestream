//! Writes a trace of field script positions for regression comparison.
//!
//! The application inserts [`VmTrace`] when the game starts with `--vm-trace`.
//! After each VM tick, [`field_vm_trace`] writes one line for every entity
//! whose busy script contexts changed since the previous tick. A field change
//! writes a `field` line and restarts the tick count, so load times do not
//! shift later lines. `tools field-vm trace-diff` compares two traces.
//!
//! | Line | Content |
//! | --- | --- |
//! | `field <name>` | the VM of a newly loaded field ticks for the first time |
//! | `<tick> <slot> <name> <contexts>` | VM ticks since the field line, entity slot and name, then each busy context as `p<priority>:s<script>:<pc>:<wait>` |

use super::FieldVmResource;

use bevy::prelude::*;
use lifestream_vm_field::EntityScriptDebugSnapshot;
use log::error;
use std::fs::File;
use std::io::{LineWriter, Write};
use std::path::Path;

/// Holds the trace file and the last written state of each entity.
#[derive(Resource)]
pub struct VmTrace {
    /// Output file; each line is written when it is complete.
    file: LineWriter<File>,
    /// Field whose VM wrote the latest lines.
    field: String,
    /// VM ticks since the field line.
    tick: u64,
    /// Last written contexts per entity slot.
    entities: Vec<String>,
}

impl VmTrace {
    /// Creates the trace file at `path`, replacing an existing file.
    pub fn create(path: &Path) -> std::io::Result<Self> {
        Ok(Self {
            file: LineWriter::new(File::create(path)?),
            field: String::new(),
            tick: 0,
            entities: Vec::new(),
        })
    }
}

/// Writes the changed script positions after the VM tick of the fixed frame.
pub(super) fn field_vm_trace(field_vm: Res<FieldVmResource>, mut trace: ResMut<VmTrace>) {
    let trace = &mut *trace;
    let name = field_vm.field_name();
    if trace.field != name {
        trace.field = name.to_owned();
        trace.tick = 0;
        trace.entities.clear();
        if let Err(error) = writeln!(trace.file, "field {name}") {
            error!("VM trace write failed: {error}");
        }
    }
    let mut lines = Vec::new();
    for (slot, snapshot) in field_vm.vm.entity_debug_snapshots().iter().enumerate() {
        let contexts = snapshot
            .scripts
            .iter()
            .map(context)
            .collect::<Vec<_>>()
            .join(" ");
        if trace.entities.len() <= slot {
            trace.entities.resize(slot + 1, String::new());
        }
        if trace.entities[slot] != contexts {
            lines.push(format!(
                "{} {slot} {} {contexts}",
                trace.tick, snapshot.identity.name
            ));
            trace.entities[slot] = contexts;
        }
    }
    for line in lines {
        if let Err(error) = writeln!(trace.file, "{line}") {
            error!("VM trace write failed: {error}");
        }
    }
    trace.tick += 1;
}

/// Formats a busy context as `p<priority>:s<script>:<pc>:<wait>`.
///
/// The wait keeps its kind only; counters such as remaining frames would make
/// every tick a change.
fn context(script: &EntityScriptDebugSnapshot) -> String {
    let wait = script.wait.as_ref().map_or_else(
        || "run".to_owned(),
        |wait| {
            let text = format!("{wait:?}");
            text.split([' ', '{', '('])
                .next()
                .unwrap_or_default()
                .to_owned()
        },
    );
    let script_slot = script
        .script_slot
        .map_or_else(|| "-".to_owned(), |slot| slot.to_string());
    let pc = script
        .program_counter
        .map_or_else(|| "-".to_owned(), |pc| pc.to_string());
    format!("p{}:s{script_slot}:{pc}:{wait}", script.priority)
}
