//! Rebuilds the randomizer outputs after a change of its data or code.
//!
//! Run it as `cargo run -p tools -- randomizer refresh`: cargo builds the
//! tools first, so the embedded patches and definition files are current.
//! The command then runs these steps and stops at the first failure:
//!
//! | Step | Work |
//! | --- | --- |
//! | `game` | `cargo build -p lifestream` |
//! | `world` | `tools randomizer world` |
//! | `build` | `tools randomizer build`, also against the other data sets |
//! | `generate` | `tools randomizer generate` with the selected counts |
//! | `apworld` | `tools randomizer apworld` |
//! | `install` | Copies the `.apworld` file into the Archipelago folder |

use super::{apworld, build, generate, world};
use crate::data::DataPath;

use anyhow::{bail, Context, Result};
use clap::{Args, Command, FromArgMatches};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::iter;
use std::path::PathBuf;
use std::process;

/// Environment variable with a second data set, such as the Steam
/// installation, for runs without `--also-data-path`.
const OTHER_DATA_VARIABLE: &str = "LIFESTREAM_STEAM_DATA";

/// Archive that `tools randomizer apworld` writes by default.
const APWORLD: &str = "randomizer/generated/lifestream.apworld";

/// Options of the command.
#[derive(Args)]
pub struct Options {
    /// Another data set that every patch must accept as well; repeatable.
    /// Without it, the data set in `LIFESTREAM_STEAM_DATA` is used when set.
    #[arg(long, value_name = "PATH")]
    also_data_path: Vec<PathBuf>,
    /// Seeds per option set of the generation check.
    #[arg(long, default_value_t = 5)]
    seeds: u64,
    /// Option sets with random values of the generation check, after the default set.
    #[arg(long, default_value_t = 3)]
    option_sets: u64,
    /// Folder of the Archipelago worlds that receives the `.apworld` file.
    #[arg(long, default_value = "debug/archipelago/custom_worlds")]
    install: PathBuf,
}

/// Returns the options of a command from its command line arguments.
fn options<T: Args + FromArgMatches>(arguments: &[OsString]) -> Result<T> {
    let command = T::augment_args(Command::new("step"));
    let matches = command.try_get_matches_from(
        iter::once(OsString::from("step")).chain(arguments.iter().cloned()),
    )?;
    Ok(T::from_arg_matches(&matches)?)
}

/// Runs the steps.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    println!("== game");
    // `cargo run` sets CARGO; a direct start of the tools finds cargo in PATH.
    let cargo = env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let status = process::Command::new(cargo)
        .args(["build", "-p", "lifestream"])
        .status()
        .context("game: cannot start cargo")?;
    if !status.success() {
        bail!("game: cargo build failed with {status}");
    }

    println!("== world");
    world::run(options(&[])?, data).context("world")?;

    println!("== build");
    let mut others = args.also_data_path;
    if others.is_empty() {
        others.extend(env::var_os(OTHER_DATA_VARIABLE).map(PathBuf::from));
    }
    let build_arguments: Vec<OsString> = others
        .into_iter()
        .flat_map(|path| [OsString::from("--also-data-path"), path.into_os_string()])
        .collect();
    build::run(options(&build_arguments)?, data).context("build")?;

    println!("== generate");
    let generate_arguments = [
        OsString::from("--seeds"),
        OsString::from(args.seeds.to_string()),
        OsString::from("--option-sets"),
        OsString::from(args.option_sets.to_string()),
    ];
    generate::run(options(&generate_arguments)?).context("generate")?;

    println!("== apworld");
    apworld::run(options(&[])?).context("apworld")?;

    println!("== install");
    let target = args.install.join("lifestream.apworld");
    fs::copy(APWORLD, &target)
        .with_context(|| format!("install: cannot copy {APWORLD} to {}", target.display()))?;
    println!("wrote {}", target.display());
    Ok(())
}
