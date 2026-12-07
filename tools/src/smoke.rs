//! Runs the game briefly and fails on panics or error logs.
//!
//! By default the tool builds the game and checks startup for 150 ticks
//! (5 seconds at 30 Hz):
//!
//! - The game starts a field.
//! - The game loads the world map test save, when the save exists.
//!
//! With `--battles` the tool also builds the battle inspector and runs these
//! checks instead:
//!
//! - The game starts a field, enters a battle and wins it with scripted confirm presses.
//! - The game loads the world map test save and enters a battle, when the save exists.
//! - The inspector runs the victory, defeat, escape and run scenarios.
//! - The inspector runs a formation sweep with the party, enemy AI and battle
//!   endings active, so a party wipe ends the battle as in the game.
//!   The sweep skips placeholder formations without a battle location.
//!
//! The builds use the selected cargo profile and the target directory in
//! `CARGO_TARGET_DIR`, or `target` when the variable is absent; the checks run
//! the binaries from that directory.
//!
//! Game runs save a screenshot at half of their duration in the output directory.
//! A check fails on a nonzero exit status, a panic, an `ERROR` log line or a
//! reported fault. The tool prints every failed check with its output lines and
//! returns a failing exit status.

use crate::data::DataPath;

use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::Scene;
use lifestream_vfs::VFSPath;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

/// Game executable built by `cargo build -p lifestream`, relative to the profile directory.
const GAME: &str = "lifestream";

/// Battle inspector built as the `battle_stage` example, relative to the profile directory.
const INSPECTOR: &str = "examples/battle_stage";

/// 30 Hz ticks of a startup game run: 5 seconds * 30 = 150.
const STARTUP_TICKS: u32 = 150;

/// 30 Hz ticks of a battle game run, long enough to win formation 32 with confirm presses.
const BATTLE_TICKS: u32 = 1200;

/// Ticks between scripted confirm presses that select commands and close the result screen.
const CONFIRM_INTERVAL: u32 = 12;

/// Command-line options for the smoke test.
#[derive(Args)]
pub struct Options {
    /// Field loaded for the game field check.
    #[arg(long, default_value = "md1stin")]
    field: String,
    /// Native save slot on the world map, as `<path>:<slot>` with slots counted from 1.
    #[arg(long, default_value = "saves/save00.ff7:1")]
    world_save: String,
    /// 30 Hz ticks each game run lasts; 150 by default and 1200 with `--battles`.
    #[arg(long)]
    game_ticks: Option<u32>,
    /// Enters battles from the game runs and runs the battle inspector checks.
    #[arg(long)]
    battles: bool,
    /// Formation started from the field and the world map with `--battles`.
    #[arg(long, default_value_t = 32)]
    formation: u16,
    /// Distance between swept formation IDs with `--battles`; zero skips the sweep.
    #[arg(long, default_value_t = 16)]
    sweep_step: u16,
    /// Plays every scene transition script in the scenes directory after the startup runs.
    #[arg(long)]
    scenes: bool,
    /// Directory of the scene transition scripts.
    #[arg(long, default_value = "tools/scenes")]
    scenes_dir: PathBuf,
    /// Language of the scene runs: `en`, `fr`, `de` or `es`. The data path must hold it.
    ///
    /// Game runs use a preferences file in the output directory with muted audio
    /// and default bindings, so they do not read or change the user's preferences.
    #[arg(long, requires = "scenes", value_parser = ["en", "fr", "de", "es", "ja"])]
    language: Option<String>,
    /// Writes a field script trace of each scene run to `<directory>/<script>.trace`.
    #[arg(long, value_name = "DIRECTORY")]
    vm_trace_dir: Option<PathBuf>,
    /// Skips the game runs; with `--battles` only the inspector checks run.
    #[arg(long)]
    skip_game: bool,
    /// Skips the build step and uses the existing binaries.
    #[arg(long)]
    no_build: bool,
    /// Cargo profile that builds and selects the binaries.
    #[arg(long, default_value = "dev")]
    profile: String,
    /// Directory for the input script and captures.
    #[arg(long, default_value = "debug/smoke")]
    output: PathBuf,
}

/// Runs the selected checks and reports every failure.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    fs::create_dir_all(&args.output)
        .with_context(|| format!("cannot create {}", args.output.display()))?;
    let data_path = data.data_path.display().to_string();
    // Cargo writes the `dev` profile into `debug` and every other profile into a directory of its name.
    let profile_directory = PathBuf::from(
        env::var_os("CARGO_TARGET_DIR").unwrap_or("target".into()),
    )
    .join(if args.profile == "dev" {
        "debug"
    } else {
        &args.profile
    });
    let game = profile_directory.join(GAME);
    let inspector = profile_directory.join(INSPECTOR);
    let game_ticks = args.game_ticks.unwrap_or(if args.battles {
        BATTLE_TICKS
    } else {
        STARTUP_TICKS
    });
    if !args.no_build {
        // The runs drive the game through the development tool options.
        build(&[
            "build",
            "--profile",
            &args.profile,
            "-p",
            "lifestream",
            "--features",
            "dev-tools",
        ])?;
    }
    // Scripts of a language run can select the inspector.
    if !args.no_build && (args.battles || args.language.is_some()) {
        build(&[
            "build",
            "--profile",
            &args.profile,
            "-p",
            "lifestream-battle",
            "--example",
            "battle_stage",
            "--features",
            "dev-tools",
        ])?;
    }
    let mut failures = Vec::new();
    if !args.skip_game {
        // Vsync presentation blocks while the display does not present frames,
        // such as a locked or sleeping screen.
        // A fixed window size keeps screenshots independent of the graphics preferences.
        // The repository saves keep the saves in the user data directory untouched.
        let mut common = vec![
            "--no-vsync".to_string(),
            "--window-size".to_string(),
            "640x448".to_string(),
            "--exit-after".to_string(),
            game_ticks.to_string(),
            "--save-dir".to_string(),
            "saves".to_string(),
        ];
        if args.battles {
            let script = args.output.join("confirm.txt");
            let lines: Vec<String> = (1..game_ticks / CONFIRM_INTERVAL)
                .map(|step| format!("{} press ok", step * CONFIRM_INTERVAL))
                .collect();
            fs::write(&script, lines.join("\n"))
                .with_context(|| format!("cannot write {}", script.display()))?;
            common.extend([
                "--encounter".to_string(),
                args.formation.to_string(),
                "--input-script".to_string(),
                script.display().to_string(),
            ]);
        }
        let kind = if args.battles { "battle" } else { "startup" };
        let mut field = vec![data_path.clone(), "--field".to_string(), args.field.clone()];
        field.extend(common.iter().cloned());
        field.extend(screenshot(&args.output, game_ticks, "field"));
        check(
            &mut failures,
            &format!("game field {kind}"),
            &game,
            &field,
            &[],
        )?;
        let save = args
            .world_save
            .rsplit_once(':')
            .map_or(args.world_save.as_str(), |(path, _)| path);
        if Path::new(save).exists() {
            let mut world = vec![
                data_path.clone(),
                "--load-native".to_string(),
                args.world_save.clone(),
            ];
            world.append(&mut common);
            world.extend(screenshot(&args.output, game_ticks, "world"));
            check(
                &mut failures,
                &format!("game world {kind}"),
                &game,
                &world,
                &[],
            )?;
        } else {
            println!("skip game world {kind}: {save} is absent");
        }
    }
    if args.scenes {
        run_scenes(&args, &data_path, &game, &inspector, &mut failures)?;
    }
    if !args.battles {
        return report(failures);
    }
    let capture = args.output.join("capture.png").display().to_string();
    for scenario in ["victory", "defeat", "escape", "run"] {
        let arguments: Vec<String> = [
            "--data-path",
            &data_path,
            "--formation",
            "100",
            "--actors",
            "--ai",
            "--party",
            "0",
            "1",
            "2",
            "--scenario",
            scenario,
            "--tick",
            "900",
            "--output",
            &capture,
        ]
        .iter()
        .map(|argument| argument.to_string())
        .collect();
        check(
            &mut failures,
            &format!("scenario {scenario}"),
            &inspector,
            &arguments,
            &[],
        )?;
    }
    if args.sweep_step > 0 {
        let vfs = data.vfs()?;
        let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
        // Formation IDs count four configurations per scene collection.
        let formations: Vec<usize> = scene
            .battle_collections
            .iter()
            .flat_map(|collection| &collection.battle_configs)
            .enumerate()
            .filter(|(_, config)| config.location_id.is_some())
            .map(|(formation, _)| formation)
            .collect();
        for formation in formations
            .into_iter()
            .filter(|formation| formation % usize::from(args.sweep_step) == 0)
        {
            let formation = formation.to_string();
            let arguments: Vec<String> = [
                "--data-path",
                &data_path,
                "--formation",
                &formation,
                "--actors",
                "--ai",
                "--party",
                "0",
                "1",
                "2",
                "--outcome",
                "--tick",
                "300",
                "--output",
                &capture,
            ]
            .iter()
            .map(|argument| argument.to_string())
            .collect();
            check(
                &mut failures,
                &format!("formation {formation}"),
                &inspector,
                &arguments,
                &[],
            )?;
        }
    }
    report(failures)
}

/// Prints every failed check and returns an error when a check failed.
fn report(failures: Vec<(String, Vec<String>)>) -> Result<()> {
    if failures.is_empty() {
        println!("smoke test passed");
        return Ok(());
    }
    for (name, lines) in &failures {
        println!("FAILED {name}");
        for line in lines {
            println!("    {line}");
        }
    }
    bail!("{} smoke checks failed", failures.len())
}

/// Returns arguments that capture the game window at half of the run for visual review.
fn screenshot(output: &Path, game_ticks: u32, name: &str) -> [String; 2] {
    [
        "--screenshot".to_string(),
        format!(
            "{}:{}",
            game_ticks / 2,
            output.join(format!("{name}.png")).display()
        ),
    ]
}

/// Runs a cargo build and fails when it does not succeed.
fn build(arguments: &[&str]) -> Result<()> {
    println!("cargo {}", arguments.join(" "));
    let status = Command::new("cargo")
        .args(arguments)
        .status()
        .context("cannot start cargo")?;
    if !status.success() {
        bail!("cargo {} failed with {status}", arguments.join(" "));
    }
    Ok(())
}

/// Plays each scene script in [`Options::scenes_dir`] in file name order.
///
/// A script is an input script whose `#` header lines configure the run:
///
/// | Header | Meaning |
/// |---|---|
/// | `# args: <arguments>` | game arguments after the data path, split at whitespace |
/// | `# ticks: <n>` | 30 Hz ticks the run lasts |
/// | `# expect: <text>` | a log line that must contain the text; repeatable |
/// | `# requires: <path>` | skips the run when the path is absent |
/// | `# languages: <codes>` | skips the run when `--language` selects another language |
/// | `# capture: <ticks>` | saves a screenshot at the tick as `<script>.png`, or at each of several comma-separated ticks as `<script>_<tick>.png` |
/// | `# inspector: true` | runs the battle inspector with the arguments instead of the game |
///
/// An inspector script holds no input lines: `# args` supplies its menu inputs.
/// It saves the final image at `# ticks` as `<script>.png`, and `# capture` takes
/// the comma-separated ticks of extra images, saved as `<script>_<tick>.png`.
fn run_scenes(
    args: &Options,
    data_path: &str,
    game: &Path,
    inspector: &Path,
    failures: &mut Vec<(String, Vec<String>)>,
) -> Result<()> {
    let config = args.output.join("config");
    if let Some(language) = &args.language {
        // Preferences store the language by its variant name, such as `De`.
        let (first, rest) = language.split_at(1);
        let preferences = format!(
            r#"{{"music_volume":0,"effects_volume":0,"custom_controller":false,"bindings":[],"language":"{}{rest}"}}"#,
            first.to_uppercase()
        );
        let path = config.join("lifestream");
        fs::create_dir_all(&path).with_context(|| format!("cannot create {}", path.display()))?;
        fs::write(path.join("preferences.json"), preferences)
            .with_context(|| format!("cannot write preferences in {}", path.display()))?;
    }
    let mut scripts: Vec<PathBuf> = fs::read_dir(&args.scenes_dir)
        .with_context(|| format!("cannot read {}", args.scenes_dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "txt"))
        .collect();
    scripts.sort();
    for script in scripts {
        let name = script
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().to_string());
        let text = fs::read_to_string(&script)
            .with_context(|| format!("cannot read {}", script.display()))?;
        let image = args.output.join(format!("{name}.png"));
        let uses_inspector = text.lines().any(|line| line.trim() == "# inspector: true");
        let mut arguments = if uses_inspector {
            vec![
                "--data-path".to_string(),
                data_path.to_string(),
                "--output".to_string(),
                image.display().to_string(),
            ]
        } else {
            vec![
                data_path.to_string(),
                "--no-vsync".to_string(),
                "--window-size".to_string(),
                "640x448".to_string(),
            ]
        };
        if let (true, Some(language)) = (uses_inspector, &args.language) {
            arguments.extend(["--language".to_string(), language.clone()]);
        }
        let mut expect = Vec::new();
        let mut ticks = STARTUP_TICKS;
        let mut skip = None;
        for line in text.lines() {
            let Some(header) = line.strip_prefix('#') else {
                continue;
            };
            let Some((key, value)) = header.trim().split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "args" => arguments.extend(value.split_whitespace().map(str::to_string)),
                "ticks" => {
                    ticks = value.parse().with_context(|| {
                        format!("{} has an invalid tick count", script.display())
                    })?;
                }
                "expect" => expect.push(value.to_string()),
                "requires" if !Path::new(value).exists() => {
                    skip = Some(format!("{value} is absent"));
                }
                "languages" => {
                    let selected = args.language.as_deref().unwrap_or("en");
                    if !value.split_whitespace().any(|code| code == selected) {
                        skip = Some(format!("language {selected} is not in {value}"));
                    }
                }
                "capture" if uses_inspector => {
                    arguments.extend(["--capture-ticks".to_string(), value.to_string()]);
                }
                "capture" => {
                    for tick in value.split(',') {
                        let path = match value.contains(',') {
                            true => args.output.join(format!("{name}_{tick}.png")),
                            false => image.clone(),
                        };
                        arguments.extend([
                            "--screenshot".to_string(),
                            format!("{tick}:{}", path.display()),
                        ]);
                    }
                }
                _ => {}
            }
        }
        if let Some(reason) = skip {
            println!("skip scene {name}: {reason}");
            continue;
        }
        if let Some(directory) = &args.vm_trace_dir {
            fs::create_dir_all(directory)
                .with_context(|| format!("cannot create {}", directory.display()))?;
            arguments.extend([
                "--vm-trace".to_string(),
                directory
                    .join(format!("{name}.trace"))
                    .display()
                    .to_string(),
            ]);
        }
        if uses_inspector {
            arguments.extend(["--tick".to_string(), ticks.to_string()]);
        } else {
            arguments.extend([
                "--input-script".to_string(),
                script.display().to_string(),
                "--exit-after".to_string(),
                ticks.to_string(),
            ]);
            // Scenes read and write the repository saves, never the saves in the user data directory.
            if !arguments.iter().any(|argument| argument == "--save-dir") {
                arguments.extend(["--save-dir".to_string(), "saves".to_string()]);
            }
        }
        let mut command = Command::new(if uses_inspector { inspector } else { game });
        command.args(&arguments);
        if args.language.is_some() {
            command.env("XDG_CONFIG_HOME", &config);
        }
        check_command(failures, &format!("scene {name}"), &mut command, &expect)?;
    }
    Ok(())
}

/// Runs a program with [`check_command`].
fn check(
    failures: &mut Vec<(String, Vec<String>)>,
    name: &str,
    program: &Path,
    arguments: &[String],
    expect: &[String],
) -> Result<()> {
    check_command(
        failures,
        name,
        Command::new(program).args(arguments),
        expect,
    )
}

/// Runs a command and records a failure with its relevant output lines.
///
/// Every `expect` text must appear in the output; a missing text is a failure.
/// Returns an error only when the program cannot start.
fn check_command(
    failures: &mut Vec<(String, Vec<String>)>,
    name: &str,
    command: &mut Command,
    expect: &[String],
) -> Result<()> {
    let output = command
        .output()
        .with_context(|| format!("cannot start {}", command.get_program().to_string_lossy()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| {
            line.contains("panicked")
                || line.contains("ERROR")
                || line.contains("Error:")
                || line.contains(" fault")
        })
        .map(str::to_string)
        .collect();
    if !output.status.success() {
        lines.push(format!("exit status {}", output.status));
    }
    for expected in expect
        .iter()
        .filter(|expected| !text.contains(expected.as_str()))
    {
        lines.push(format!("missing log line: {expected}"));
    }
    if lines.is_empty() {
        println!("ok {name}");
    } else {
        println!("FAILED {name}");
        failures.push((name.to_string(), lines));
    }
    Ok(())
}
