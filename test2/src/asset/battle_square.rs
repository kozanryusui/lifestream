//! Decompiles and compiles the Battle Square handicap table of `co.bin`.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `battle/battle_square.txt` | Member 0 of `lang-en/battle/co.bin` |
//!
//! ```text
//! battle_square 1
//! 0 0 4:poison 18:accessory 37:summon_materia 99:independent_materia 355:item_seal 1602:weapon 9425:magic_materia
//! ```
//!
//! A line holds a set (0 to 127), a candidate column (0 to 2), and the seven
//! rounds as `<points>:<icon>`. Points are added to the Battle Square score
//! (0 to `0xffffff`); the icon selects the handicap: a name of [`ICONS`] for
//! icons 0 to 23, which have a handicap, a label, and colors (`no_handicap`
//! is 22), or the icon number for other icons. The file has a line per set and candidate in order: the
//! play-time clock selects any of the 128 sets, so duplicate sets stay.
//!
//! The PC game does not use the TIM member of `co.bin`, so the catalog does
//! not hold it and the compiler writes it empty.

use crate::asset::reader::{load, parse_number, records};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{Outcome, Report};
use crate::source::SourceFile;

use anyhow::{Context, Result};
use lifestream_formats::{
    HandicapChoice, Parsable, CO, HANDICAP_CANDIDATES, HANDICAP_ROUNDS, HANDICAP_SETS,
};
use lifestream_vfs::{VFSPath, VFS};
use std::fmt::Write;
use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::{env, process};

/// Native path of `co.bin`.
const CO_BIN: &str = "lang-en/battle/co.bin";

/// Catalog folder of the source.
const FOLDER: &str = "battle";

/// Catalog file of the handicap table.
const SOURCE: &str = "battle_square.txt";

/// Header line of the handicap table.
const HEADER: &str = "battle_square 1";

/// Largest point value: the low 24 bits of a choice word.
const MAX_POINTS: u32 = 0x00ff_ffff;

/// Names of the handicap icons for source comments, by icon id.
const ICONS: [&str; 24] = [
    "magic_materia",
    "summon_materia",
    "support_materia",
    "independent_materia",
    "command_materia",
    "all_materia",
    "accessory",
    "item_seal",
    "armor",
    "weapon",
    "half_speed",
    "half_accuracy",
    "mini",
    "poison",
    "toad",
    "time_x30_damage",
    "down_5_levels",
    "down_10_levels",
    "half_hp",
    "half_mp",
    "half_hp_mp",
    "zero_mp",
    "no_handicap",
    "hp_restored",
];

/// First icon id that the game reads as a negative index.
const SIGNED_ICON: u8 = 0x80;

/// Returns the text of the handicap table.
fn render(file: &CO) -> String {
    let mut out = format!("{HEADER}\n");
    for (set, candidates) in file.handicaps.iter().enumerate() {
        for (candidate, rounds) in candidates.iter().enumerate() {
            let choices: Vec<String> = rounds
                .iter()
                .map(|choice| {
                    let icon = ICONS
                        .get(usize::from(choice.icon))
                        .map_or_else(|| choice.icon.to_string(), |name| name.to_string());
                    format!("{}:{icon}", choice.points)
                })
                .collect();
            let _ = writeln!(out, "{set} {candidate} {}", choices.join(" "));
        }
    }
    out
}

/// Returns the handicap table of a `battle_square.txt` file, or `None` when it has errors, and its diagnostics.
fn read(source: &SourceFile) -> (Option<CO>, Vec<Diagnostic>) {
    let (lines, mut diagnostics) = records(source, HEADER);
    let mut choices: Vec<[HandicapChoice; HANDICAP_ROUNDS]> = Vec::new();
    let mut last_span = 0..0;
    // Holds the set and candidate that the next line needs. An out-of-order
    // line resets it, so a misplaced line reports once.
    let mut expected = (0, 0);
    for (span, tokens) in lines {
        last_span = span.clone();
        let parsed = match tokens.as_slice() {
            [set, candidate, rest @ ..] if rest.len() == HANDICAP_ROUNDS => {
                parse_number::<usize>(set)
                    .zip(parse_number::<usize>(candidate))
                    .zip(
                        rest.iter()
                            .map(|choice| {
                                let (points, icon) = choice.split_once(':')?;
                                let icon = match ICONS.iter().position(|name| *name == icon) {
                                    Some(index) => u8::try_from(index).ok()?,
                                    None => parse_number::<u8>(icon)?,
                                };
                                Some((parse_number::<u32>(points)?, icon))
                            })
                            .collect::<Option<Vec<_>>>(),
                    )
            }
            _ => None,
        };
        let Some(((set, candidate), rounds)) = parsed else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                span,
                format!(
                    "a line needs a set, a candidate, and {HANDICAP_ROUNDS} `<points>:<icon>` choices with a handicap name or an icon from 0 to 255"
                ),
            ));
            continue;
        };
        if (set, candidate) != expected {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                span.clone(),
                format!(
                    "set {set} candidate {candidate} is out of order; the next line is set {} candidate {}",
                    expected.0, expected.1
                ),
            ));
        }
        expected = match candidate + 1 {
            next if next < HANDICAP_CANDIDATES => (set, next),
            _ => (set + 1, 0),
        };
        let mut row = Vec::with_capacity(HANDICAP_ROUNDS);
        for (round, (points, icon)) in rounds.into_iter().enumerate() {
            if points > MAX_POINTS {
                diagnostics.push(Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    format!("round {round} has {points} points; the limit is {MAX_POINTS}"),
                ));
            }
            if icon >= SIGNED_ICON {
                diagnostics.push(Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    format!(
                        "round {round} uses icon {icon}; the game reads icons from 128 as negative indexes before its tables"
                    ),
                ));
            } else if usize::from(icon) >= ICONS.len() {
                diagnostics.push(Diagnostic::warning(
                    Code::Behavior,
                    span.clone(),
                    format!(
                        "round {round} uses icon {icon}, which applies no handicap and shows the label and colors after the defined icons"
                    ),
                ));
            }
            row.push(HandicapChoice { points, icon });
        }
        if let Ok(row) = <[HandicapChoice; HANDICAP_ROUNDS]>::try_from(row) {
            choices.push(row);
        }
    }
    let expected = HANDICAP_SETS * HANDICAP_CANDIDATES;
    if choices.len() != expected {
        diagnostics.push(Diagnostic::error(
            Code::Length,
            last_span,
            format!(
                "the table has {} lines instead of {expected}: {HANDICAP_SETS} sets of {HANDICAP_CANDIDATES} candidates",
                choices.len()
            ),
        ));
    }
    let failed = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error);
    let mut handicaps = Vec::with_capacity(HANDICAP_SETS);
    let mut rows = choices.into_iter();
    while let (Some(a), Some(b), Some(c)) = (rows.next(), rows.next(), rows.next()) {
        handicaps.push([a, b, c]);
    }
    ((!failed).then_some(CO { handicaps }), diagnostics)
}

/// Returns the stock `co.bin`.
fn stock(vfs: &VFS) -> Result<CO> {
    vfs.get_parsed(VFSPath::from(format!("ff7/data/{CO_BIN}").as_str()))
}

/// Decompiles the handicap table into `catalog/battle/battle_square.txt`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let folder = catalog.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let target = folder.join(SOURCE);
    fs::write(&target, render(&stock(vfs)?))
        .with_context(|| format!("writing {}", target.display()))
}

/// Compiles `catalog/battle/battle_square.txt` into `lang-en/battle/co.bin`.
///
/// Returns the diagnostics of the source when it has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join(FOLDER);
    if !folder.join(SOURCE).is_file() {
        return Ok(Vec::new());
    }
    let source = match load(&folder, SOURCE) {
        Ok(source) => source,
        Err(file) => return Ok(vec![file]),
    };
    let (file, diagnostics) = read(&source);
    if let Some(file) = file {
        output.write(CO_BIN, file.to_bytes()?)?;
    }
    Ok(match diagnostics.is_empty() {
        true => Vec::new(),
        false => vec![CheckedFile {
            source,
            diagnostics,
        }],
    })
}

/// Decompiles the handicap table into a scratch catalog, compiles it, and compares the table with the stock file.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-battle-square-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let built = scratch.join("output");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(Some(&built));
    let checked_files = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    for file in &checked_files {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source has diagnostics: {message}")),
        ));
    }
    let stock = stock(vfs)?;
    let outcome = match fs::read(built.join(CO_BIN)) {
        Ok(rebuilt) => match CO::from_reader(&mut Cursor::new(rebuilt)) {
            Ok(rebuilt) if rebuilt.handicaps == stock.handicaps => Outcome::Normalized(
                "the TIM member that the game does not use is empty".to_string(),
            ),
            Ok(_) => Outcome::Failed("the handicap table differs".to_string()),
            Err(error) => Outcome::Failed(format!("the rebuilt file does not read: {error}")),
        },
        Err(_) => Outcome::Failed("the compiler wrote no file".to_string()),
    };
    report.units.push((CO_BIN.to_string(), outcome));
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
