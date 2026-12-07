//! Interactive command-line harness for basic field VM behavior checks.

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use clap::Args;
use lifestream_formats::{Kernel1, MapList, FLD};
use lifestream_state::FF7Memory;
use lifestream_vfs::{VFSPath, VFS};
use lifestream_vm_field::{
    AnimationCommand, BackgroundCommand, BattleCommand, CameraCommand, EntityCommand,
    EntityCompletion, EntityIndex, EntityPoses, EntityPosition, FadeCommand, FieldHost,
    FieldOperation, FieldRotation, FieldVM, HeldFieldKeys, HostCall, KawaiCommand, MapCommand,
    MovementCommand, MovieCommand, OperationCommand, OperationStatus, PartyCommand, QuirkCommand,
    ScriptAnswers, ScriptSignal, SoundCommand, TriggerRequest, UiCommand, UninitializedFieldVM,
    VmSignal,
};
use std::io::{self, Write};

/// CLI arguments for the field VM interactive harness.
#[derive(Args)]
pub struct Options {
    /// Optional field name to load at startup.
    #[arg(short, long)]
    field: Option<String>,
}

/// Runtime VM state for the interactive session.
#[derive(Debug)]
enum CliVmState {
    /// No field is loaded.
    Unloaded,
    /// A field is parsed but init scripts have not run.
    Uninitialized(UninitializedFieldVM),
    /// A field is initialized and ready for tick execution.
    Idle(FieldVM),
}

/// Runs the interactive field VM CLI.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let kernel = vfs.get_parsed::<Kernel1>("ff7/data/lang-en/kernel/kernel.bin")?;
    let initial_memory = FF7Memory::from_kernel(&kernel);
    let mut memory = initial_memory.clone();
    let mut host = ConsoleHost::default();
    let mut state = CliVmState::Unloaded;

    if let Some(field_name) = args.field.as_deref() {
        match load_field_vm(&vfs, field_name) {
            Ok(vm) => {
                state = CliVmState::Uninitialized(vm);
                println!("loaded field: {field_name}");
            }
            Err(load_error) => {
                println!("failed to load field {field_name}: {load_error}");
            }
        }
    }

    loop {
        print!("vm> ");
        io::stdout().flush()?;

        let mut line = String::new();
        let bytes_read = io::stdin().read_line(&mut line)?;
        if bytes_read == 0 {
            break;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut parts = trimmed.split_whitespace();
        let Some(command) = parts.next() else {
            continue;
        };

        match command {
            "load" => {
                let Some(field_name) = parts.next() else {
                    println!("usage: load <field>");
                    continue;
                };
                if parts.next().is_some() {
                    println!("usage: load <field>");
                    continue;
                }

                match load_field_vm(&vfs, field_name) {
                    Ok(vm) => {
                        memory = initial_memory.clone();
                        host = ConsoleHost::default();
                        state = CliVmState::Uninitialized(vm);
                        println!("loaded field: {field_name}");
                    }
                    Err(load_error) => {
                        println!("failed to load field {field_name}: {load_error}");
                    }
                }
            }
            "init" => {
                if parts.next().is_some() {
                    println!("usage: init");
                    continue;
                }

                state = match std::mem::replace(&mut state, CliVmState::Unloaded) {
                    CliVmState::Unloaded => {
                        println!("init failed: no field loaded");
                        CliVmState::Unloaded
                    }
                    CliVmState::Uninitialized(uninitialized_vm) => {
                        match uninitialized_vm.init(&mut memory, false, 0, ScriptAnswers::default())
                        {
                            Ok((vm_idle, calls)) => {
                                for call in &calls {
                                    println!("  init host call: {call:?}");
                                    if let HostCall::Movement(command) = call {
                                        host.poses.record(command);
                                    }
                                }
                                CliVmState::Idle(vm_idle)
                            }
                            Err(error) => {
                                println!("init failed: {error:#}");
                                CliVmState::Unloaded
                            }
                        }
                    }
                    CliVmState::Idle(vm_idle) => {
                        println!(
                            "init skipped: field is already initialized; use `load <field>` to reset"
                        );
                        CliVmState::Idle(vm_idle)
                    }
                };
            }
            "tick" => {
                let tick_count = match parts.next() {
                    None => 1usize,
                    Some(raw_count) => match raw_count.parse::<usize>() {
                        Ok(parsed) if parsed > 0 => parsed,
                        Ok(_) => {
                            println!("tick failed: count must be >= 1");
                            continue;
                        }
                        Err(parse_error) => {
                            println!("tick failed: invalid count `{raw_count}` ({parse_error})");
                            continue;
                        }
                    },
                };

                if parts.next().is_some() {
                    println!("usage: tick [n]");
                    continue;
                }

                state = match std::mem::replace(&mut state, CliVmState::Unloaded) {
                    CliVmState::Unloaded => {
                        println!("tick failed: no field loaded");
                        CliVmState::Unloaded
                    }
                    CliVmState::Uninitialized(uninitialized_vm) => {
                        println!("tick failed: field is not initialized; run `init` first");
                        CliVmState::Uninitialized(uninitialized_vm)
                    }
                    CliVmState::Idle(vm_idle) => {
                        let mut vm_idle = vm_idle;
                        for tick_index in 0..tick_count {
                            println!("tick {}", tick_index.saturating_add(1));
                            vm_idle.tick(&mut memory, &mut host);
                        }
                        CliVmState::Idle(vm_idle)
                    }
                };
            }
            "fields" => {
                if parts.next().is_some() {
                    println!("usage: fields");
                    continue;
                }

                match collect_field_names(&vfs) {
                    Ok(field_names) => {
                        for field_name in field_names {
                            println!("{field_name}");
                        }
                    }
                    Err(field_error) => {
                        println!("failed to list fields: {field_error}");
                    }
                }
            }
            "quit" => {
                break;
            }
            _ => {
                println!(
                    "unknown command: {command}; commands: fields, load <field>, init, tick [n], quit"
                );
            }
        }
    }

    Ok(())
}

/// Loads a field and builds an uninitialized VM for it.
fn load_field_vm(vfs: &VFS, field_name: &str) -> Result<UninitializedFieldVM> {
    let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
    if !vfs.file_exists(&field_path) {
        return Err(anyhow!("field does not exist: {field_name}"));
    }
    let field = vfs.get_parsed::<FLD>(&field_path)?;
    let map_id = map_id_for_field_name(vfs, field_name)?;
    FieldVM::from_field(&field, map_id)
}

/// Collects all field names from the field map list.
fn collect_field_names(vfs: &VFS) -> Result<Vec<String>> {
    let maplist_path = VFSPath::from("ff7/data/field/maplist");
    let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;

    Ok(maplist.fields)
}

/// Resolves a field archive name to its raw `maplist` id.
fn map_id_for_field_name(vfs: &VFS, field_name: &str) -> Result<u16> {
    let maplist_path = VFSPath::from("ff7/data/field/maplist");
    let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;
    let Some(index) = maplist.fields.iter().position(|name| name == field_name) else {
        return Err(anyhow!("field {field_name} is not present in maplist"));
    };
    let Ok(map_id) = u16::try_from(index) else {
        return Err(anyhow!(
            "field {field_name} has maplist index {index}, which is outside u16"
        ));
    };

    Ok(map_id)
}

/// Answers script reads in the harness and prints script requests.
///
/// No keys are held, no movie runs and no music plays; every operation is done.
#[derive(Default)]
struct ConsoleHost {
    /// Placements and facings of the loaded field's entities, read by later
    /// opcodes.
    poses: EntityPoses,
}

impl FieldHost for ConsoleHost {
    fn held_keys(&mut self) -> HeldFieldKeys {
        HeldFieldKeys::empty()
    }

    fn movie_frame(&mut self) -> u16 {
        0
    }

    fn music_playing(&mut self) -> bool {
        false
    }

    fn camera(&mut self, command: CameraCommand) {
        println!("  host camera: {command:?}");
    }

    fn fade(&mut self, command: FadeCommand) {
        println!("  host fade: {command:?}");
    }

    fn movement(&mut self, command: MovementCommand) {
        println!("  host movement: {command:?}");
        self.poses.record(&command);
    }

    fn operation(&mut self, command: OperationCommand) {
        println!("  host operation: {command:?}");
    }

    fn battle(&mut self, command: BattleCommand) {
        println!("  host battle: {command:?}");
    }

    fn movie(&mut self, command: MovieCommand) {
        println!("  host movie: {command:?}");
    }

    fn party(&mut self, command: PartyCommand) {
        println!("  host party: {command:?}");
    }

    fn quirk(&mut self, command: QuirkCommand) {
        println!("  host quirk: {command:?}");
    }

    fn map(&mut self, command: MapCommand) {
        println!("  host map: {command:?}");
    }

    fn ui(&mut self, command: UiCommand) {
        println!("  host ui: {command:?}");
    }

    fn sound(&mut self, command: SoundCommand) {
        println!("  host sound: {command:?}");
    }

    fn background(&mut self, command: BackgroundCommand) {
        println!("  host background: {command:?}");
    }

    fn entity(&mut self, command: EntityCommand) {
        println!("  host entity: {command:?}");
    }

    fn kawai(&mut self, command: KawaiCommand) {
        println!("  host kawai: {command:?}");
    }

    fn animation(&mut self, command: AnimationCommand) {
        println!("  host animation: {command:?}");
    }

    fn status(&mut self, _operation: FieldOperation) -> OperationStatus {
        OperationStatus::Done
    }

    fn entity_completions(&mut self) -> Vec<EntityCompletion> {
        Vec::new()
    }

    fn signals(&mut self) -> Vec<VmSignal> {
        Vec::new()
    }

    fn triggers(&mut self) -> Vec<TriggerRequest> {
        Vec::new()
    }

    fn entity_position(&self, entity: &EntityIndex) -> Option<EntityPosition> {
        self.poses.position(entity)
    }

    fn entity_direction(&self, entity: &EntityIndex) -> FieldRotation {
        self.poses.direction(entity)
    }

    fn script_signal(&mut self, signal: ScriptSignal) {
        println!(
            "signal {} from entity {} at {:#06x}",
            signal.id,
            signal.entity.name(),
            signal.offset
        );
    }
}
