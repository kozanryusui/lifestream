//! Decompiles and compiles the `tutorial 1` language.
//!
//! A tutorial resource (`field/<name>.tut`) holds up to nine entries. The
//! decompiler writes `tutorials/<name>.tasm` and the captions of all
//! tutorials to `tutorials/en.fftext`; caption `N` of tutorial `name` is the
//! text `name_N`. The compiler reads both back and builds the resource with
//! [`TUT::to_bytes`].

use crate::diagnostic::{Code, Diagnostic};
use crate::lang::text::{decode_tutorial, encode_tutorial};
use crate::output::Output;
use crate::print::{call, Writer};
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::registry::{bind, Bound, Kind, Parameter, Signature};
use crate::source::SourceFile;
use crate::syntax::statement::{parse_statement, Statement};
use crate::syntax::text::TextFile;
use crate::syntax::{self, Node, SyntaxFile};

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::{Parsable, TutorialButton, TutorialInstruction, TUT};
use lifestream_vfs::VFS;
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Lists the stock tutorial resources by name.
pub const RESOURCES: [&str; 3] = ["mds7_w", "mds7pb", "junpb"];

/// Lists the button names by native value 2 to 13.
const BUTTONS: [&str; 12] = [
    "up",
    "down",
    "left",
    "right",
    "menu",
    "cancel",
    "switch",
    "confirm",
    "page_next",
    "target",
    "page_previous",
    "camera",
];

/// Lists the tutorial commands.
const COMMANDS: [Signature; 4] = [
    Signature {
        name: "wait",
        parameters: &[Parameter {
            name: "updates",
            kind: Kind::Integer { min: 0, max: 65535 },
        }],
    },
    Signature {
        name: "button",
        parameters: &[Parameter {
            name: "value",
            kind: Kind::Choice(&BUTTONS),
        }],
    },
    Signature {
        name: "caption",
        parameters: &[Parameter {
            name: "text",
            kind: Kind::Text,
        }],
    },
    Signature {
        name: "position",
        parameters: &[
            Parameter {
                name: "x",
                kind: Kind::Integer { min: 0, max: 65535 },
            },
            Parameter {
                name: "y",
                kind: Kind::Integer { min: 0, max: 65535 },
            },
        ],
    },
];

/// Holds the source of a decompiled tutorial resource.
pub struct Decompiled {
    /// Text of `<name>.tasm`.
    pub script: String,
    /// Caption texts as name and body, in caption order.
    pub texts: Vec<(String, String)>,
}

/// Decompiles a tutorial resource named `name`.
pub fn raise(name: &str, tut: &TUT) -> Result<Decompiled> {
    let mut writer = Writer::default();
    writer.line(".language tutorial 1");
    let mut texts = Vec::new();
    for (slot, entry) in tut.tutorials.iter().enumerate() {
        let Some(instructions) = entry else {
            continue;
        };
        writer.blank();
        // `tutorial.start` numbers the entries from 1.
        writer.open(&format!("entry tutorial{}", slot + 1));
        for instruction in instructions {
            let statement = match instruction {
                TutorialInstruction::Wait(updates) => {
                    call("wait", &[("updates", updates.to_string())])
                }
                TutorialInstruction::Button(button) => {
                    let index = usize::from(*button as u8).saturating_sub(2);
                    let Some(value) = BUTTONS.get(index) else {
                        bail!("tutorial button {index} has no name");
                    };
                    call("button", &[("value", value.to_string())])
                }
                TutorialInstruction::Caption(bytes) => {
                    let Some(body) = decode_tutorial(bytes) else {
                        bail!(
                            "caption {} of `{name}` contains a control byte",
                            texts.len()
                        );
                    };
                    let text = format!("{name}_{}", texts.len());
                    texts.push((text.clone(), body));
                    call("caption", &[("text", text)])
                }
                TutorialInstruction::End => "end".to_string(),
                TutorialInstruction::Position { x, y } => {
                    call("position", &[("x", x.to_string()), ("y", y.to_string())])
                }
                TutorialInstruction::Noop => "nop".to_string(),
            };
            writer.line(&statement);
        }
        writer.close();
    }
    Ok(Decompiled {
        script: writer.finish(),
        texts,
    })
}

/// Compiles a tutorial file.
///
/// `texts` maps the caption names of the text file to their native bytes.
pub fn lower(
    file: &SyntaxFile,
    source: &str,
    texts: &HashMap<String, Vec<u8>>,
) -> Result<TUT, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut tutorials: [Option<Vec<TutorialInstruction>>; 9] = std::array::from_fn(|_| None);
    if let Some(header) = &file.header {
        if header.language != "tutorial" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "a `.tasm` file must be `.language tutorial 1`",
            ));
        }
    }
    for node in &file.nodes {
        let Node::Block { head, body, .. } = node else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "a tutorial file contains only entry blocks",
            ));
            continue;
        };
        let words: Vec<&str> = head
            .tokens
            .iter()
            .map(|index| file.token_text(source, *index))
            .collect();
        let slot = match words.as_slice() {
            ["entry", name, "{"] => name
                .strip_prefix("tutorial")
                .and_then(|number| number.parse::<usize>().ok()),
            ["entry", _, "[", number, "]", "{"] => number.parse::<usize>().ok(),
            _ => None,
        };
        let Some(slot) = slot.filter(|slot| (1..=9).contains(slot)) else {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                "expected `entry tutorialN {` or `entry name[N] {` with N from 1 to 9",
            ));
            continue;
        };
        let Some(target) = tutorials.get_mut(slot - 1) else {
            continue;
        };
        if target.is_some() {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                format!("entry {slot} is defined twice"),
            ));
            continue;
        }
        let mut instructions = Vec::new();
        for node in body {
            let Node::Statement(line) = node else {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "a tutorial entry contains only instructions",
                ));
                continue;
            };
            match parse_statement(file, source, line) {
                Ok(statement) => match instruction(&statement, texts) {
                    Ok(instruction) => instructions.push(instruction),
                    Err(mut found) => diagnostics.append(&mut found),
                },
                Err(diagnostic) => diagnostics.push(diagnostic),
            }
        }
        if !matches!(instructions.last(), Some(TutorialInstruction::End)) {
            diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                "a tutorial entry must end with `end`",
            ));
        }
        *target = Some(instructions);
    }
    match diagnostics.is_empty() {
        true => Ok(TUT { tutorials }),
        false => Err(diagnostics),
    }
}

/// Returns the instruction of a statement.
fn instruction(
    statement: &Statement,
    texts: &HashMap<String, Vec<u8>>,
) -> Result<TutorialInstruction, Vec<Diagnostic>> {
    let (name, arguments, span, name_span) = match statement {
        Statement::Keyword { name, span } => match name.as_str() {
            "end" => return Ok(TutorialInstruction::End),
            "nop" => return Ok(TutorialInstruction::Noop),
            _ => (name, &[][..], span, span),
        },
        Statement::Call {
            name,
            arguments,
            span,
            name_span,
        } => (name, arguments.as_slice(), span, name_span),
    };
    let Some(signature) = COMMANDS.iter().find(|signature| signature.name == name) else {
        return Err(vec![Diagnostic::error(
            Code::Kind,
            name_span.clone(),
            format!("`{name}` is not a tutorial instruction"),
        )]);
    };
    let values = bind(signature, arguments, span)?;
    let integer = |index: usize| match values.get(index) {
        Some(Bound::Integer(value)) => u16::try_from(*value).unwrap_or(0),
        _ => 0,
    };
    Ok(match (signature.name, values.first()) {
        ("wait", _) => TutorialInstruction::Wait(integer(0)),
        ("button", Some(Bound::Choice(index))) => {
            let button = match index {
                0 => TutorialButton::Up,
                1 => TutorialButton::Down,
                2 => TutorialButton::Left,
                3 => TutorialButton::Right,
                4 => TutorialButton::Menu,
                5 => TutorialButton::Cancel,
                6 => TutorialButton::Switch,
                7 => TutorialButton::Confirm,
                8 => TutorialButton::PageNext,
                9 => TutorialButton::Target,
                10 => TutorialButton::PagePrevious,
                _ => TutorialButton::Camera,
            };
            TutorialInstruction::Button(button)
        }
        ("caption", Some(Bound::Text(text))) => match texts.get(text) {
            Some(bytes) => TutorialInstruction::Caption(bytes.clone()),
            None => {
                return Err(vec![Diagnostic::error(
                    Code::Name,
                    span.clone(),
                    format!("no text `{text}` in the tutorial text file"),
                )])
            }
        },
        _ => TutorialInstruction::Position {
            x: integer(0),
            y: integer(1),
        },
    })
}

/// Returns the native bytes of every text block of a tutorial text file, and the diagnostics.
///
/// A text that does not encode is kept with empty bytes, so that scripts
/// that show it report no second error.
pub fn texts(file: &TextFile, source: &str) -> (HashMap<String, Vec<u8>>, Vec<Diagnostic>) {
    let mut texts = HashMap::new();
    let mut diagnostics = Vec::new();
    if file.domain.as_deref() != Some("tutorial") {
        diagnostics.push(Diagnostic::error(
            Code::Header,
            0..0,
            "tutorial captions need `.language text tutorial 1`",
        ));
    }
    for block in &file.blocks {
        let bytes = encode_tutorial(source, &block.body).unwrap_or_else(|mut found| {
            diagnostics.append(&mut found);
            Vec::new()
        });
        if texts.insert(block.name.clone(), bytes).is_some() {
            diagnostics.push(Diagnostic::error(
                Code::Name,
                block.name_span.clone(),
                format!("text `{}` is defined twice", block.name),
            ));
        }
    }
    (texts, diagnostics)
}

/// Returns the text file of the captions of all tutorials.
pub fn render_texts(texts: &[(String, String)]) -> String {
    let mut out = String::from(".language text tutorial 1\n");
    for (name, body) in texts {
        out.push_str(&format!("\ntext {name} {{\n{body}\n}}\n"));
    }
    out
}

/// Decompiles the stock tutorials into `catalog/tutorials/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let folder = catalog.join("tutorials");
    fs::create_dir_all(&folder)?;
    let mut texts = Vec::new();
    for name in RESOURCES {
        let tut: TUT = vfs.get_parsed(resource_path(name))?;
        let decompiled = raise(name, &tut)?;
        fs::write(folder.join(format!("{name}.tasm")), decompiled.script)?;
        texts.extend(decompiled.texts);
    }
    fs::write(folder.join("en.fftext"), render_texts(&texts))?;
    Ok(())
}

/// Compiles `catalog/tutorials/` into the members `<name>.tut` of `field/flevel.lgp`.
///
/// Returns the diagnostics of every file, with the file's path and contents.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("tutorials");
    let text_path = folder.join("en.fftext");
    let text_source = fs::read_to_string(&text_path)
        .with_context(|| format!("reading {}", text_path.display()))?;
    let (text_file, mut text_diagnostics) = syntax::text::parse(&text_source);
    let (captions, mut found) = texts(&text_file, &text_source);
    text_diagnostics.append(&mut found);
    let text_failed = !text_diagnostics.is_empty();
    let mut failed = Vec::new();
    if text_failed {
        failed.push(CheckedFile {
            source: SourceFile::new(text_path, text_source),
            diagnostics: text_diagnostics,
        });
    }
    let target = Path::new("field/flevel.lgp");
    let mut paths: Vec<_> = fs::read_dir(&folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "tasm")
        })
        .collect();
    paths.sort();
    for path in paths {
        let source = fs::read_to_string(&path)?;
        let (file, mut diagnostics) = syntax::parse(&source);
        if diagnostics.is_empty() {
            match lower(&file, &source, &captions) {
                Ok(tut) => {
                    let name = path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .unwrap_or("");
                    output.write(target.join(format!("{name}.tut")), tut.to_bytes()?)?;
                }
                Err(mut found) => diagnostics.append(&mut found),
            }
        }
        if !diagnostics.is_empty() {
            failed.push(CheckedFile {
                source: SourceFile::new(path, source),
                diagnostics,
            });
        }
    }
    Ok(failed)
}

/// Returns the names of the tutorial instructions, for the reference check.
pub fn command_names() -> Vec<&'static str> {
    COMMANDS
        .iter()
        .map(|signature| signature.name)
        .chain(["end", "nop"])
        .collect()
}

/// Rebuilds the stock tutorials and compares them with the stock resources.
///
/// `mds7pb.tut` starts entry 1 inside its offset table; its rebuilt bytes
/// differ, and the comparison falls back to the decoded instructions.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    for name in RESOURCES {
        let stock = vfs.get(resource_path(name))?;
        let outcome = match rebuild(name, &stock) {
            Ok(outcome) => outcome,
            Err(error) => Outcome::Failed(format!("{error:#}")),
        };
        report.units.push((name.to_string(), outcome));
    }
    Ok(report)
}

/// Rebuilds one tutorial resource from its stock bytes.
fn rebuild(name: &str, stock: &[u8]) -> Result<Outcome> {
    let tut = TUT::from_reader(&mut Cursor::new(stock))?;
    let decompiled = raise(name, &tut)?;
    let text_source = render_texts(&decompiled.texts);
    let (text_file, text_diagnostics) = syntax::text::parse(&text_source);
    let (file, script_diagnostics) = syntax::parse(&decompiled.script);
    if let Some(diagnostic) = text_diagnostics.first().or(script_diagnostics.first()) {
        bail!(
            "the decompiled source does not parse: {}",
            diagnostic.message
        );
    }
    let (captions, found) = texts(&text_file, &text_source);
    if let Some(diagnostic) = found.first() {
        bail!(
            "the decompiled captions do not compile: {}",
            diagnostic.message
        );
    }
    let rebuilt = lower(&file, &decompiled.script, &captions)
        .map_err(|found| {
            anyhow!(
                "the decompiled script does not compile: {}",
                found
                    .first()
                    .map_or("", |diagnostic| diagnostic.message.as_str())
            )
        })?
        .to_bytes()?;
    let Some(offset) = first_difference(stock, &rebuilt) else {
        return Ok(Outcome::Identical);
    };
    let reparsed = TUT::from_reader(&mut Cursor::new(&rebuilt))?;
    Ok(match reparsed.tutorials == tut.tutorials {
        true => Outcome::Normalized(format!(
            "layout: the entries start at other offsets (first difference at byte {offset}); the instructions are equal"
        )),
        false => Outcome::Failed(format!("the bytes differ from byte {offset}")),
    })
}

/// Returns the VFS path of a tutorial resource.
fn resource_path(name: &str) -> String {
    format!("ff7/data/field/{name}.tut")
}
