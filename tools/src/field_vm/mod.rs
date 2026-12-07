//! Groups the field script commands.

mod check;
mod dump;
mod offset;
mod operands;
mod run;
mod script;
mod search;
mod trace_diff;
mod usage;

use crate::data::DataPath;

use anyhow::Result;
use clap::Subcommand;

/// Commands of the group.
#[derive(Subcommand)]
pub enum Command {
    /// Dumps dialogs, entity metadata, model associations, script entry offsets and disassembled scripts of a field.
    Dump(dump::Options),
    /// Parses every field script arena and validates entity entrypoints and static jump targets.
    Check(check::Options),
    /// Prints raw bytes and decoded opcodes of an entity script slot.
    Script(script::Options),
    /// Prints the script slice and opcode that contain an absolute script byte offset.
    Offset(offset::Options),
    /// Lists every use of an opcode variant with field, entity, script slot, offset and operands.
    Search(search::Options),
    /// Prints a markdown table of opcode use counts across all fields.
    Usage(usage::Options),
    /// Prints a markdown report of observed operand values for an opcode.
    Operands(operands::Options),
    /// Runs an interactive field VM harness: load fields, run init scripts, tick frames and print actions.
    Run(run::Options),
    /// Compares two field script traces of `--vm-trace` and prints the first divergence per entity.
    TraceDiff(trace_diff::Options),
}

impl Command {
    /// Runs the selected command.
    pub fn run(self, data: &DataPath) -> Result<()> {
        match self {
            Self::Dump(options) => dump::run(options, data),
            Self::Check(options) => check::run(options, data),
            Self::Script(options) => script::run(options, data),
            Self::Offset(options) => offset::run(options, data),
            Self::Search(options) => search::run(options, data),
            Self::Usage(options) => usage::run(options, data),
            Self::Operands(options) => operands::run(options, data),
            Self::Run(options) => run::run(options, data),
            Self::TraceDiff(options) => trace_diff::run(options),
        }
    }
}
