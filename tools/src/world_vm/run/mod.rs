//! Steps world scripts with an explicit console host.
//!
//! Console input advances logical ticks or supplies host feedback. Host inspection
//! does not advance time. Rendering, terrain, and vehicle simulation are unavailable.

mod console;

use crate::data::DataPath;

use console::Session;

use anyhow::Result;
use clap::{Args, ValueEnum};
use lifestream_formats::{world::WorldEvents, Kernel1};
use lifestream_state::FF7Memory;
use lifestream_vm_world::WorldProgram;
use std::io::{self, BufRead};

/// Selects an event resource family independently of arrival destination.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Family {
    /// Loads surface events from wm0.
    Surface,
    /// Loads underwater events from wm2.
    Underwater,
    /// Loads Great Glacier events from wm3.
    Glacier,
}

/// Configures the input resources and initial host arrival feedback.
#[derive(Args)]
pub struct Options {
    /// Resource family whose events are executed.
    #[arg(long, value_enum, default_value = "surface")]
    family: Family,
    /// Incoming destination exposed to lazy system reads.
    #[arg(long, default_value_t = 1)]
    arrival: i32,
}

/// Loads production resources and consumes commands until EOF or quit.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let family = match args.family {
        Family::Surface => 0,
        Family::Underwater => 2,
        Family::Glacier => 3,
    };
    let source: WorldEvents = vfs.get_parsed(format!("ff7/data/wm/wm{family}.ev"))?;
    let kernel: Kernel1 = vfs.get_parsed("ff7/data/lang-en/kernel/kernel.bin")?;
    let mut session = Session::new(
        WorldProgram::compile(source)?,
        FF7Memory::from_kernel(&kernel),
        args.arrival,
    );
    println!("world VM inspector: scalar state and recorded intent only; help lists commands");
    for line in io::stdin().lock().lines() {
        if !session.command(&line?)? {
            break;
        }
    }
    Ok(())
}
