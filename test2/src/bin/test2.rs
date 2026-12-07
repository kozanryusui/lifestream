//! Runs the test2 compiler and decompiler from the command line.
//!
//! | Command | Effect |
//! | --- | --- |
//! | `test2 check <folder>` | Checks every script, text, and configuration file of a catalog folder, then compiles every language without writing files |
//! | `test2 format <folder>` | Rewrites script and text files in the canonical layout; `--check` lists the files that differ |
//! | `test2 decompile --output <folder>` | Writes the stock data of a language as source into a catalog folder; `--symbols <file>` gives generated names descriptive names |
//! | `test2 compile <folder> --output <folder>` | Compiles the source into native files and archives and writes the build report |
//! | `test2 rebuild` | Decompiles, compiles, and compares the stock data of a language |
//! | `test2 references` | Compares the command tables of the languages with the reference documents |
//! | `test2 symbols extract --catalog <folder> --output <file>` | Writes a symbols file from the descriptive names of an edited catalog |
//! | `test2 inventory` | Lists the resources of the game data with their family and test2 status |
//!
//! `--data` (default `./ff7`) selects the game data. `--language` selects
//! the language: `tutorial`, `camera`, `actor`, `battle-ai`, `world`,
//! `field`, or `field-models` (field models, textures, and animations). `decompile` takes several `--language` options; battle AI,
//! world, and field scripts decompiled together place the saved memory that
//! several of them use in the catalog `definitions.def`. Diagnostics go to
//! standard error. The exit status is 1 when a file has an error or a unit
//! fails to rebuild.

use test2::asset::{
    battle_effect, battle_model, battle_square, credits, disc, menu, model, movie, music, sound,
    world_map,
};
use test2::diagnostic::Severity;
use test2::inventory;
use test2::lang::{actor, battle_ai, camera, field, tutorial, world};
use test2::memory::Placement;
use test2::output::{self, Archives, Output};
use test2::project::{self, CheckedFile};
use test2::references;
use test2::report::{BuildReport, LanguageResult};
use test2::symbols;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use lifestream_vfs::VFS;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Holds the command-line arguments.
#[derive(Parser)]
#[command(name = "test2", about = "Compiles and decompiles the test2 languages")]
struct Arguments {
    /// The command to run.
    #[command(subcommand)]
    command: Command,
}

/// Lists the symbols commands.
#[derive(Subcommand)]
enum SymbolsCommand {
    /// Writes a symbols file from the descriptive names of an edited catalog.
    Extract {
        /// Catalog folder to read.
        #[arg(long)]
        catalog: PathBuf,
        /// Symbols file to write.
        #[arg(long)]
        output: PathBuf,
    },
}

/// Lists the commands.
#[derive(Subcommand)]
enum Command {
    /// Checks the syntax of the files of a catalog folder, then compiles every language without writing files.
    Check {
        /// Catalog folder to check.
        folder: PathBuf,
        /// Number of diagnostics to print at most.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Rewrites the script and text files of a catalog folder in the canonical layout.
    Format {
        /// Catalog folder to format.
        folder: PathBuf,
        /// Lists the files that differ from the layout without changing them.
        #[arg(long)]
        check: bool,
        /// Number of diagnostics to print at most.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Writes the stock data of a language as source into a catalog folder.
    Decompile {
        /// Game data folder.
        #[arg(long, default_value = "./ff7")]
        data: PathBuf,
        /// Catalog folder to write.
        #[arg(long)]
        output: PathBuf,
        /// Languages to decompile; repeat the option for several languages.
        ///
        /// Battle AI and world scripts share saved memory: decompile them
        /// together so that memory that both use goes to the catalog.
        #[arg(long, value_enum, required = true)]
        language: Vec<Language>,
        /// Symbols files with names for generated names; repeat the option for several files.
        #[arg(long)]
        symbols: Vec<PathBuf>,
    },
    /// Compiles the source of the catalog into native files and writes the build report.
    Compile {
        /// Catalog folder to read.
        catalog: PathBuf,
        /// Game data folder; archive members that no source produces come from its archives.
        #[arg(long, default_value = "./ff7")]
        data: PathBuf,
        /// Folder for the native files, laid out like the game data.
        #[arg(long)]
        output: PathBuf,
        /// Folder for the build report; defaults to `reports` next to the output folder.
        #[arg(long)]
        report: Option<PathBuf>,
        /// Languages to compile; repeat the option for several languages.
        /// Without the option, every language that has a catalog folder.
        #[arg(long, value_enum)]
        language: Vec<Language>,
        /// Number of diagnostics to print at most.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Compares the command tables of the languages with the reference documents.
    References {
        /// Folder of the language documents.
        #[arg(long, default_value = "test2/doc/languages")]
        docs: PathBuf,
    },
    /// Lists the resources of the game data with their family and test2 status.
    Inventory {
        /// Game data folder.
        #[arg(long, default_value = "./ff7")]
        data: PathBuf,
        /// Markdown file for the inventory with a row per resource.
        #[arg(long)]
        output: Option<PathBuf>,
    },
    /// Works with symbols files.
    Symbols {
        /// The symbols command to run.
        #[command(subcommand)]
        command: SymbolsCommand,
    },
    /// Decompiles, compiles, and compares the stock data of a language.
    Rebuild {
        /// Game data folder.
        #[arg(long, default_value = "./ff7")]
        data: PathBuf,
        /// Language to rebuild.
        #[arg(long, value_enum)]
        language: Language,
    },
}

/// Lists the languages that the commands support.
#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Language {
    /// Menu tutorials and their captions.
    Tutorial,
    /// Battle camera banks.
    Camera,
    /// Battle actor streams.
    Actor,
    /// Enemy, formation, and party AI.
    BattleAi,
    /// World map events and messages.
    World,
    /// Field scripts and dialog.
    Field,
    /// Field models, textures, and animations.
    FieldModels,
    /// World models and textures.
    WorldModels,
    /// World terrain and tables.
    WorldMap,
    /// Music track list and tracks.
    Music,
    /// Movies and movie cameras.
    Movies,
    /// Sound effects.
    Sounds,
    /// Menu textures and glyph widths.
    Menu,
    /// Ending credits lines, fonts, and attract artwork.
    Credits,
    /// Battle Square handicap table.
    BattleSquare,
    /// Disc change and game over screens.
    Disc,
    /// Battle model packages: skeletons, meshes, textures, motions, and stages.
    BattleModels,
    /// Battle effect resources of `magic.lgp` and the loose battle files.
    BattleEffects,
}

/// Lists every language with its name and the catalog folder that holds its source.
const LANGUAGES: [(Language, &str, &str); 18] = [
    (Language::Tutorial, "tutorial", "tutorials"),
    (Language::Camera, "camera", "battle/cameras"),
    (Language::Actor, "actor", "models/battle"),
    (Language::BattleAi, "battle-ai", "battle"),
    (Language::World, "world", "world"),
    (Language::Field, "field", "fields"),
    (Language::FieldModels, "field-models", "models/field"),
    (Language::WorldModels, "world-models", "models/world"),
    (Language::WorldMap, "world-map", "world"),
    (Language::Music, "music", "music"),
    (Language::Movies, "movies", "movies"),
    (Language::Sounds, "sounds", "sound"),
    (Language::Menu, "menu", "menu"),
    (Language::Credits, "credits", "credits"),
    (Language::BattleSquare, "battle-square", "battle"),
    (Language::Disc, "disc", "disc"),
    (Language::BattleModels, "battle-models", "models/battle"),
    (Language::BattleEffects, "battle-effects", "effects"),
];

/// Compiles a language of a catalog into `output`.
fn compile(language: Language, catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    match language {
        Language::Tutorial => tutorial::compile_all(catalog, output),
        Language::Camera => camera::compile_all(catalog, output),
        Language::Actor => actor::compile_all(catalog, output),
        Language::BattleAi => battle_ai::compile_all(catalog, output),
        Language::World => world::compile_all(catalog, output),
        Language::Field => field::compile_all(catalog, output),
        Language::FieldModels => model::compile_all(catalog, output, &model::FIELD),
        Language::WorldModels => model::compile_all(catalog, output, &model::WORLD),
        Language::WorldMap => world_map::compile_all(catalog, output),
        Language::Music => music::compile_all(catalog, output),
        Language::Movies => movie::compile_all(catalog, output),
        Language::Sounds => sound::compile_all(catalog, output),
        Language::Menu => menu::compile_all(catalog, output),
        Language::Credits => credits::compile_all(catalog, output),
        Language::BattleSquare => battle_square::compile_all(catalog, output),
        Language::Disc => disc::compile_all(catalog, output),
        Language::BattleModels => battle_model::compile_all(catalog, output),
        Language::BattleEffects => battle_effect::compile_all(catalog, output),
    }
}

/// Returns the languages that have a catalog folder.
fn present(catalog: &Path) -> Vec<(Language, &'static str)> {
    LANGUAGES
        .iter()
        .filter(|(_, _, folder)| catalog.join(folder).is_dir())
        .map(|(language, name, _)| (*language, *name))
        .collect()
}

/// Runs the selected command and returns the exit status.
fn main() -> Result<ExitCode> {
    let arguments = Arguments::parse();
    match arguments.command {
        Command::Check { folder, limit } => {
            let (mut files, summary) = project::check(&folder)?;
            // The compilers repeat syntax errors; they run only on valid syntax.
            if files.is_empty() {
                for (language, _) in present(&folder) {
                    let mut output = Output::new(None);
                    files.append(&mut compile(language, &folder, &mut output)?);
                }
            }
            let (errors, warnings) = print_diagnostics(&files, limit);
            println!(
                "checked {} script files, {} text files, {} configuration files: {errors} errors, {warnings} warnings",
                summary.scripts, summary.texts, summary.configurations,
            );
            Ok(status(errors == 0))
        }
        Command::Format {
            folder,
            check,
            limit,
        } => {
            let (changed, failed) = project::format(&folder, !check)?;
            let (errors, _) = print_diagnostics(&failed, limit);
            for path in &changed {
                println!("{}", path.display());
            }
            let verb = if check { "differ from" } else { "now follow" };
            println!("{} files {verb} the layout; {errors} errors", changed.len());
            Ok(status(errors == 0 && !(check && !changed.is_empty())))
        }
        Command::Decompile {
            data,
            output,
            language,
            symbols: symbol_files,
        } => {
            let symbols = symbols::read(&symbol_files)?;
            let vfs = open(&data)?;
            let mut placement = Placement::default();
            let mut definitions = Vec::new();
            for language in &language {
                match language {
                    Language::Tutorial => tutorial::decompile_all(&vfs, &output)?,
                    Language::Camera => camera::decompile_all(&vfs, &output)?,
                    Language::Actor => {
                        for (member, reason) in actor::decompile_all(&vfs, &output)? {
                            eprintln!("skipped {member}: {reason}");
                        }
                    }
                    Language::BattleAi => definitions.append(&mut battle_ai::decompile_all(
                        &vfs,
                        &output,
                        &mut placement,
                    )?),
                    Language::World => definitions.append(&mut world::decompile_all(
                        &vfs,
                        &output,
                        &mut placement,
                    )?),
                    Language::Field => definitions.append(&mut field::decompile_all(
                        &vfs,
                        &output,
                        &mut placement,
                    )?),
                    Language::FieldModels => model::decompile_all(&vfs, &output, &model::FIELD)?,
                    Language::WorldModels => model::decompile_all(&vfs, &output, &model::WORLD)?,
                    Language::WorldMap => world_map::decompile_all(&vfs, &output)?,
                    Language::Music => music::decompile_all(&vfs, &output)?,
                    Language::Movies => movie::decompile_all(&vfs, &output)?,
                    Language::Sounds => sound::decompile_all(&vfs, &output)?,
                    Language::Menu => menu::decompile_all(&vfs, &output)?,
                    Language::Credits => credits::decompile_all(&vfs, &output)?,
                    Language::BattleSquare => battle_square::decompile_all(&vfs, &output)?,
                    Language::Disc => disc::decompile_all(&vfs, &output)?,
                    Language::BattleModels => battle_model::decompile_all(&vfs, &output)?,
                    Language::BattleEffects => battle_effect::decompile_all(&data, &output)?,
                }
            }
            if !definitions.is_empty() {
                for file in &definitions {
                    file.write(&placement)?;
                }
                fs::write(output.join("definitions.def"), placement.render_catalog())?;
            }
            if !symbols.is_empty() {
                for warning in symbols::apply(&output, &symbols)? {
                    eprintln!("warning: {warning}");
                }
            }
            println!("decompiled into {}", output.display());
            Ok(ExitCode::SUCCESS)
        }
        Command::Symbols {
            command: SymbolsCommand::Extract { catalog, output },
        } => {
            fs::write(&output, symbols::extract(&catalog)?)
                .with_context(|| format!("writing {}", output.display()))?;
            println!(
                "extracted the symbols of {} into {}",
                catalog.display(),
                output.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Compile {
            catalog,
            data,
            output,
            report,
            language,
            limit,
        } => {
            let languages: Vec<(Language, &str)> = match language.is_empty() {
                true => present(&catalog),
                false => LANGUAGES
                    .iter()
                    .filter(|(known, _, _)| language.contains(known))
                    .map(|(known, name, _)| (*known, *name))
                    .collect(),
            };
            let mut results = Vec::new();
            let mut all = Vec::new();
            let mut archives = Archives::new();
            for (language, name) in languages {
                let mut sink = Output::new(Some(&output));
                let mut files = compile(language, &catalog, &mut sink)?;
                results.push(LanguageResult::new(
                    name,
                    sink.files,
                    sink.capacities,
                    &files,
                ));
                all.append(&mut files);
                for (path, members) in sink.archives {
                    archives.entry(path).or_default().extend(members);
                }
            }
            let archives = output::pack(&output, &archives, &data)?;
            let (errors, warnings) = print_diagnostics(&all, limit);
            let folder = report.unwrap_or_else(|| {
                output
                    .parent()
                    .map_or_else(|| PathBuf::from("reports"), |parent| parent.join("reports"))
            });
            let build = BuildReport {
                catalog: &catalog,
                output: &output,
                languages: results,
                archives,
            };
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("build.md"), build.markdown())?;
            fs::write(folder.join("build.toml"), build.toml())?;
            println!(
                "compiled into {}: {errors} errors, {warnings} warnings; report in {}",
                output.display(),
                folder.display()
            );
            Ok(status(errors == 0))
        }
        Command::References { docs } => {
            let mismatches = references::check(&docs)?;
            for mismatch in &mismatches {
                let side = match mismatch.in_compiler {
                    true => "the compiler accepts it; the reference does not list it",
                    false => "the reference lists it; the compiler does not accept it",
                };
                println!(
                    "{} `{}` ({}): {side}",
                    mismatch.language, mismatch.command, mismatch.document
                );
            }
            let opcode_differences = references::opcode_indexes(&docs)?;
            for difference in &opcode_differences {
                println!("{difference}");
            }
            let count = mismatches.len() + opcode_differences.len();
            println!("{count} differences");
            Ok(status(count == 0))
        }
        Command::Inventory { data, output } => {
            let resources = inventory::resources(&open(&data)?);
            print!("{}", inventory::summary(&resources));
            if let Some(path) = output {
                fs::write(&path, inventory::markdown(&resources))
                    .with_context(|| format!("cannot write {}", path.display()))?;
                println!(
                    "{} resources; inventory in {}",
                    resources.len(),
                    path.display()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Rebuild { data, language } => {
            let vfs = open(&data)?;
            let report = match language {
                Language::Tutorial => tutorial::rebuild_all(&vfs)?,
                Language::Camera => camera::rebuild_all(&vfs)?,
                Language::Actor => actor::rebuild_all(&vfs)?,
                Language::BattleAi => battle_ai::rebuild_all(&vfs)?,
                Language::World => world::rebuild_all(&vfs)?,
                Language::Field => field::rebuild_all(&vfs)?,
                Language::FieldModels => model::rebuild_all(&vfs, &model::FIELD)?,
                Language::WorldModels => model::rebuild_all(&vfs, &model::WORLD)?,
                Language::WorldMap => world_map::rebuild_all(&vfs)?,
                Language::Music => music::rebuild_all(&vfs)?,
                Language::Movies => movie::rebuild_all(&vfs)?,
                Language::Sounds => sound::rebuild_all(&vfs)?,
                Language::Menu => menu::rebuild_all(&vfs)?,
                Language::Credits => credits::rebuild_all(&vfs)?,
                Language::BattleSquare => battle_square::rebuild_all(&vfs)?,
                Language::Disc => disc::rebuild_all(&vfs)?,
                Language::BattleModels => battle_model::rebuild_all(&vfs)?,
                Language::BattleEffects => battle_effect::rebuild_all(&data)?,
            };
            print!("{}", report.render());
            Ok(status(report.passed()))
        }
    }
}

/// Opens the game data.
fn open(data: &PathBuf) -> Result<VFS> {
    VFS::from_path(data).with_context(|| format!("cannot open game data at {}", data.display()))
}

/// Prints up to `limit` diagnostics to standard error and returns the numbers of errors and warnings.
fn print_diagnostics(files: &[CheckedFile], limit: usize) -> (usize, usize) {
    let mut errors = 0;
    let mut warnings = 0;
    let mut printed = 0;
    for file in files {
        for diagnostic in &file.diagnostics {
            match diagnostic.severity == Severity::Error {
                true => errors += 1,
                false => warnings += 1,
            }
            if printed < limit {
                eprintln!("{}", diagnostic.render(&file.source));
                printed += 1;
            }
        }
    }
    (errors, warnings)
}

/// Returns the exit status for success or failure.
fn status(success: bool) -> ExitCode {
    match success {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
