//! Parses field patches and applies them to the script section of a field.
//!
//! A patch changes the code of named entities of one field. It names
//! instructions through anchors and adds new code in the statement syntax of
//! the `field 1` language. Everything it does not name runs from the
//! player's own data. Example:
//!
//! ```text
//! .language field_patch 1
//! .field psdun_3
//! .accept trBox 9c8e1f0a2b3c4d5e
//! .var temp_6: u8 at temp[6]
//!
//! entity trBox {
//!     entry talk {
//!         replace inventory.add(item=70) {
//!             host.signal(id=1)
//!         }
//!         reward dialog.show()
//!     }
//! }
//! ```
//!
//! | Line | Meaning |
//! | --- | --- |
//! | `.field NAME` | Field that the patch changes |
//! | `.accept ENTITY FINGERPRINT` | Accepted version of an entity's code; [`fingerprint`] computes it |
//! | `.var`, `.flag`, `.const` | Memory names for the new code, as in `definitions.fasm` |
//! | `.model NAME from FIELD N` | Appends a copy of model `N` from `FIELD` for use as `model=NAME`. Optional `scale=S` sets its raw scale. Optional `lighting=M` copies the ambient color and three lights from original model `M` of the destination field. |
//! | `.song NAME N` | An entry of song `N`, 0 to 254, appended to the songs of the field; the new code selects it as `track=NAME` |
//! | `.exit N field=F x=X y=Y triangle=T facing=D` | Sends exit `N` of the field (the order of `field debug --info`) to field id `F` at `X`, `Y` on walkmesh triangle `T`, facing raw direction `D` of 256 |
//! | `.dialog NAME "TEXT"` | A new dialog with the text, appended to the dialogs of the field; the new code shows it as `text=NAME`; `\n` breaks the line, `\t` indents a choice row, `{Character_N}` shows the name of character `N` and `{PartyCharacter_N}` the name of the character in party slot `N` (0 is the leader) |
//! | `entity NAME { ... }` | Changes of the entity with that name; `entityN`, with its index `N`, names an entity without a name or one of several entities with the same name |
//! | `entity NAME new { ... }` | Appends an entity with `start` blocks and optional `reward` markers. Its `init` runs at field start before an empty main. |
//! | `entry NAME { ... }` | Operations inside the code of an entry slot: `init` or `main` (slot 0), `talk`, `contact`, `cross`, `near`, `enter`, `leave`, `slotN`; `init` and `main` share their anchors, and `start` inserts at the start of the init code or after the first return of slot 0, where the main code starts |
//! | `entry NAME own { ... }` | As `entry`, but the code of its `start` blocks runs only for this slot: other slots that share the slot's code, such as a contact that shares the talk code, start after the new code |
//! | `replace ANCHOR { ... }` | Replaces the anchored instruction with the new code; an empty block removes it |
//! | `before ANCHOR { ... }`, `after ANCHOR { ... }` | Inserts the new code before or after the anchored instruction |
//! | `start { ... }` | Inserts the new code at the start of the entry; for entries without a command to anchor |
//! | `reward ANCHOR` | Reports the dialog of the anchored message as a reward text |
//! | `reward ANCHOR "TEXT"` | Reports the dialog of the anchored message as a text about the reward; `{item}` in the text names the item, `\n` and `\t` work as in `.dialog` |
//! | `hint ANCHOR` | Reports the dialog of the anchored message as a hint text |
//! | `menu ANCHOR "TEXT"` | Reports the dialog of the anchored message or choice as a menu text; `{check:ID}` names the item of location `ID`, `\n` and `\t` work as in `.dialog` |
//!
//! An anchor is a command with literal arguments, such as
//! `inventory.add(item=70)`. It matches the instructions of that command
//! whose named arguments have these values; other arguments, such as window
//! sizes, are not compared. An anchor must match exactly one instruction of
//! the entry, from the entry start to the next slot start of the entity. The
//! argument `nth=N` instead selects the Nth match in code order, for messages
//! that differ only in their dialog id, which differs between languages.
//! `opcode.MNEMONIC(FIELD=VALUE, ...)` names an instruction without a
//! command, such as a test or an assignment, through its native mnemonic and
//! the raw operand fields of the opcode table: `opcode.IFUBL(left=123,
//! right=0)`. Replacing a test with an empty block removes it, so the code
//! after it always runs.
//!
//! The edits (`replace`, `before`, `after`, `start`) apply in file order,
//! and each anchor counts the code after the earlier edits. The reports
//! (`reward`, `hint`, `menu`) find their anchors in the code after all edits
//! of the entity, so their place in the file does not change the instruction
//! they name. Two reports of an entity must not name the same dialog, because
//! each report writes its own text into it.
//!
//! A `request` of another entity's slot is lost while that entity runs a
//! slot of the same priority. Use `call` when the slot must run.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`code`] | Entity code as operations with labels |
//! | [`apply`] | Anchors, fingerprints and patch application |

pub mod apply;
pub mod code;

use crate::diagnostic::{Code, Diagnostic};
use crate::field::memory::Names as MemoryNames;
use crate::field::raise::DIALECT;
use crate::field::statement::{self, Condition, Statement};
use crate::memory::SavedNames;
use crate::source::{SourceFile, Span};
use crate::structure::{self, Node};
use crate::syntax::declaration;
use crate::syntax::statement::{parse_words, unquote, Argument, Statement as Call, Value};
use crate::syntax::{self, SyntaxFile};

use anyhow::{bail, Result};
use std::path::PathBuf;

pub use apply::{
    apply, decode_entity, dialog_text, entity_index, fingerprint, Applied, MenuSite, RewardSite,
};

/// Holds a parsed field patch.
pub struct Patch {
    /// Source file, for diagnostics of the new code.
    pub source: SourceFile,
    /// Field name from `.field`.
    pub field: String,
    /// Accepted fingerprints by entity name, from `.accept`.
    pub accept: Vec<(String, u64)>,
    /// Memory names that the new code uses.
    pub memory: MemoryNames,
    /// New dialogs as name and text, from `.dialog`, in file order.
    pub dialogs: Vec<(String, String)>,
    /// Models to copy from other fields, from `.model`, in file order.
    pub models: Vec<ModelImport>,
    /// New songs as name and song id, from `.song`, in file order; the id
    /// is 0 to 254.
    pub songs: Vec<(String, u8)>,
    /// New targets of field exits, from `.exit`, in file order.
    pub exits: Vec<ExitTarget>,
    /// Changes per entity, in file order.
    pub entities: Vec<EntityPatch>,
}

/// Names a model of another field that a patch copies into its field.
pub struct ModelImport {
    /// Name that the new code binds the model with.
    pub name: String,
    /// Field that holds the model.
    pub field: String,
    /// Index of the model in the models of that field.
    pub model: usize,
    /// Raw model scale of the copy, 0 to 9999; `None` keeps the scale of
    /// the source.
    pub scale: Option<u32>,
    /// Index of the original destination model that supplies the ambient color and lights.
    /// An absent index keeps the source lighting.
    pub lighting: Option<usize>,
}

/// Names the new target of a field exit.
#[derive(Clone, Copy, Debug)]
pub struct ExitTarget {
    /// Index of the exit in the exits of the field.
    pub exit: usize,
    /// Field id of the target.
    pub field: u16,
    /// Arrival X position in field world units.
    pub x: i16,
    /// Arrival Y position in field world units.
    pub y: i16,
    /// Arrival walkmesh triangle.
    pub triangle: u16,
    /// Arrival facing in raw steps of 256.
    pub facing: u8,
}

/// Parses the text of an `.exit` line, such as
/// `.exit 0 field=687 x=115 y=-151 triangle=1 facing=128`.
fn exit_target(line: &str) -> Option<ExitTarget> {
    let mut words = line.split_whitespace();
    if words.next()? != ".exit" {
        return None;
    }
    let exit = words.next()?.parse().ok()?;
    let (mut field, mut x, mut y, mut triangle, mut facing) = (None, None, None, None, None);
    for word in words {
        let (name, value) = word.split_once('=')?;
        match name {
            "field" => field = Some(value.parse().ok()?),
            "x" => x = Some(value.parse().ok()?),
            "y" => y = Some(value.parse().ok()?),
            "triangle" => triangle = Some(value.parse().ok()?),
            "facing" => facing = Some(value.parse().ok()?),
            _ => return None,
        }
    }
    Some(ExitTarget {
        exit,
        field: field?,
        x: x?,
        y: y?,
        triangle: triangle?,
        facing: facing?,
    })
}

/// Holds the changes of an entity.
pub struct EntityPatch {
    /// Entity name in the field, or `entityN` for the entity with index `N`,
    /// which also selects an entity whose name other entities share. For a
    /// new entity, the name that it gets.
    pub name: String,
    /// Whether the patch appends the entity instead of changing an entity
    /// of the field.
    pub new: bool,
    /// Operations per entry, in file order.
    pub entries: Vec<EntryPatch>,
    /// Byte range of the `entity` line.
    pub span: Span,
}

/// Holds the operations inside the code of an entry slot.
pub struct EntryPatch {
    /// Entry slot, 0 to 31.
    pub slot: usize,
    /// Whether the entry names the main code of slot 0; its `start` code
    /// goes after the first return of the slot, which ends the init code.
    pub main: bool,
    /// Whether the `start` code runs only for this slot, from `entry NAME
    /// own`; other slots that share the slot's code start after it.
    pub own: bool,
    /// Operations in file order; each edit applies to the code after the
    /// previous edits, and the reports apply to the code after all edits of
    /// the entity.
    pub operations: Vec<Operation>,
}

/// Lists the patch operations.
pub enum Operation {
    /// Replaces the anchored instruction with the new code.
    Replace {
        /// Instruction to replace.
        anchor: Anchor,
        /// New code.
        body: Vec<Node<Statement, Condition>>,
    },
    /// Inserts new code before the anchored instruction.
    Before {
        /// Instruction after the new code.
        anchor: Anchor,
        /// New code.
        body: Vec<Node<Statement, Condition>>,
    },
    /// Inserts new code after the anchored instruction.
    After {
        /// Instruction before the new code.
        anchor: Anchor,
        /// New code.
        body: Vec<Node<Statement, Condition>>,
    },
    /// Inserts new code at the start of the entry, also of an entry that
    /// has no command to anchor.
    Start {
        /// New code.
        body: Vec<Node<Statement, Condition>>,
    },
    /// Reports the dialog of the anchored message instruction as a reward text.
    Reward {
        /// Message instruction.
        anchor: Anchor,
        /// Text with `{item}` for the placed item; `None` for the received
        /// text of the host.
        template: Option<String>,
    },
    /// Reports the dialog of the anchored message instruction as a hint text.
    Hint {
        /// Message instruction.
        anchor: Anchor,
    },
    /// Reports the dialog of the anchored message or choice instruction as a
    /// menu text that names the items of several locations.
    Menu {
        /// Message or choice instruction.
        anchor: Anchor,
        /// Text with `{check:ID}` for the item of location `ID`.
        template: String,
    },
}

/// Names an instruction through its command and literal arguments.
#[derive(Clone, Debug)]
pub struct Anchor {
    /// Dotted command name.
    pub command: String,
    /// Argument names and the native values they must have.
    pub arguments: Vec<(String, u16)>,
    /// Selects the Nth match in code order, counted from 1; `None` requires
    /// exactly one match.
    pub nth: Option<u16>,
    /// Byte range of the anchor.
    pub span: Span,
}

/// Lists the trigger entry names by slot.
const TRIGGER_NAMES: [&str; 7] = ["main", "talk", "contact", "cross", "near", "enter", "leave"];

/// Returns the slot of an entry name.
fn entry_slot(name: &str) -> Option<usize> {
    if name == "init" {
        return Some(0);
    }
    if let Some(slot) = TRIGGER_NAMES.iter().position(|trigger| *trigger == name) {
        return Some(slot);
    }
    name.strip_prefix("slot")
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|slot| *slot < 32)
}

/// Parses an anchor from the tokens of a command call.
fn anchor(tokens: &[(&str, Span)], span: &Span) -> Result<Anchor, Diagnostic> {
    let Call::Call {
        name, arguments, ..
    } = parse_words(tokens, span)?
    else {
        return Err(Diagnostic::error(
            Code::Syntax,
            span.clone(),
            "an anchor is a command call such as `inventory.add(item=70)`",
        ));
    };
    let mut values = Vec::new();
    for Argument {
        name: argument,
        value,
        span,
    } in arguments
    {
        let (Some(argument), Value::Integer(value)) = (argument, value) else {
            return Err(Diagnostic::error(
                Code::Syntax,
                span,
                "anchor arguments are `name=integer`",
            ));
        };
        let Ok(value) = u16::try_from(value) else {
            return Err(Diagnostic::error(
                Code::Range,
                span,
                "an anchor value is 0 to 65535",
            ));
        };
        values.push((argument, value));
    }
    let nth = values
        .iter()
        .position(|(argument, _)| argument == "nth")
        .map(|position| values.remove(position).1);
    Ok(Anchor {
        command: name,
        arguments: values,
        nth,
        span: span.clone(),
    })
}

/// Parses the operations of an entry block.
fn operations(
    file: &SyntaxFile,
    text: &str,
    nodes: &[syntax::Node],
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Operation> {
    let mut operations = Vec::new();
    for node in nodes {
        let (line, body) = match node {
            syntax::Node::Statement(line) => (line, None),
            syntax::Node::Block { head, body, .. } => (head, Some(body)),
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "expected `replace`, `before`, `after`, `start`, `reward`, `hint` or `menu`",
                ));
                continue;
            }
        };
        let tokens = structure::tokens(file, text, line);
        let Some(((keyword, _), rest)) = tokens.split_first() else {
            continue;
        };
        let call = match (body.is_some(), rest.split_last()) {
            (true, Some(((open, _), call))) if *open == "{" => call,
            (false, _) => rest,
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    line.span.clone(),
                    "a block operation ends with `{`",
                ));
                continue;
            }
        };
        let parse = |body: &[syntax::Node], diagnostics: &mut Vec<Diagnostic>| {
            structure::parse_body(
                file,
                text,
                &DIALECT,
                body,
                &mut |words, span| statement::parse(words, span),
                &statement::parse_condition,
                diagnostics,
            )
        };
        if *keyword == "start" && call.is_empty() {
            if let Some(body) = body {
                operations.push(Operation::Start {
                    body: parse(body, diagnostics),
                });
                continue;
            }
        }
        // A reward can end with a quoted text about the reward.
        let (call, template) = match call.split_last() {
            Some(((last, _), head))
                if (*keyword == "reward" || *keyword == "menu") && last.starts_with('"') =>
            {
                let value = last.replace("\\n", "\n").replace("\\t", "\t");
                (head, Some(unquote(&value)))
            }
            _ => (call, None),
        };
        let anchor = match anchor(call, &line.span) {
            Ok(anchor) => anchor,
            Err(diagnostic) => {
                diagnostics.push(diagnostic);
                continue;
            }
        };
        let code = body.map(|body| parse(body, diagnostics));
        let operation = match (*keyword, code) {
            ("replace", Some(body)) => Operation::Replace { anchor, body },
            ("before", Some(body)) => Operation::Before { anchor, body },
            ("after", Some(body)) => Operation::After { anchor, body },
            ("reward", None) => Operation::Reward { anchor, template },
            ("hint", None) => Operation::Hint { anchor },
            ("menu", None) => match template {
                Some(template) => Operation::Menu { anchor, template },
                None => {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        line.span.clone(),
                        "a menu operation ends with its quoted text",
                    ));
                    continue;
                }
            },
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    line.span.clone(),
                    "expected `replace ANCHOR {`, `before ANCHOR {`, `after ANCHOR {`, `start {`, `reward ANCHOR`, `hint ANCHOR` or `menu ANCHOR \"TEXT\"`",
                ));
                continue;
            }
        };
        operations.push(operation);
    }
    operations
}

/// Parses a patch file.
///
/// Fails with the rendered diagnostics when the file has errors.
pub fn parse(path: PathBuf, text: String) -> Result<Patch> {
    let source = SourceFile::new(path, text);
    let text = source.text.as_str();
    let (file, mut diagnostics) = syntax::parse(text);
    match &file.header {
        Some(header) if header.language == "field_patch" => {}
        Some(header) => diagnostics.push(Diagnostic::error(
            Code::Header,
            header.span.clone(),
            "patch files use the `field_patch` language",
        )),
        None => diagnostics.push(Diagnostic::error(
            Code::Header,
            0..0,
            "a patch file starts with `.language field_patch 1`",
        )),
    }
    let catalog = SavedNames::default();
    let mut field = None;
    let mut accept = Vec::new();
    let mut dialogs = Vec::new();
    let mut models = Vec::new();
    let mut songs = Vec::new();
    let mut exits = Vec::new();
    let mut memory = MemoryNames::default();
    let mut entities = Vec::new();
    for node in &file.nodes {
        match node {
            syntax::Node::Declaration(line) => {
                let tokens = structure::tokens(&file, text, line);
                let texts: Vec<&str> = tokens.iter().map(|(word, _)| *word).collect();
                match texts.as_slice() {
                    [".", "field", name] => field = Some(name.to_string()),
                    [".", "dialog", name, value] if value.starts_with('"') => {
                        // `\n` breaks the line and `\t` indents a choice row; other
                        // escapes keep their character.
                        let value = value.replace("\\n", "\n").replace("\\t", "\t");
                        dialogs.push((name.to_string(), unquote(&value)));
                    }
                    [".", "model", name, "from", source, index, rest @ ..] => {
                        let mut scale = None;
                        let mut lighting = None;
                        let valid = rest.chunks(3).all(|option| match option {
                            ["scale", "=", value] if scale.is_none() => {
                                scale = value.parse::<u32>().ok().filter(|s| *s <= 9999);
                                scale.is_some()
                            }
                            ["lighting", "=", value] if lighting.is_none() => {
                                lighting = value.parse().ok();
                                lighting.is_some()
                            }
                            _ => false,
                        });
                        match index.parse() {
                            Ok(model) if valid => models.push(ModelImport {
                                name: name.to_string(),
                                field: source.to_string(),
                                model,
                                scale,
                                lighting,
                            }),
                            _ => diagnostics.push(Diagnostic::error(
                                Code::Syntax,
                                line.span.clone(),
                                "expected `.model NAME from FIELD N` with optional `scale=S` (0 to 9999) and `lighting=M` (destination model index)",
                            )),
                        }
                    }
                    [".", "exit", ..] => match text.get(line.span.clone()).and_then(exit_target) {
                        Some(target) => exits.push(target),
                        None => diagnostics.push(Diagnostic::error(
                            Code::Syntax,
                            line.span.clone(),
                            "expected `.exit N field=F x=X y=Y triangle=T facing=D`",
                        )),
                    },
                    [".", "song", name, id] => match id.parse::<u8>() {
                        Ok(id) if id < u8::MAX => songs.push((name.to_string(), id)),
                        _ => diagnostics.push(Diagnostic::error(
                            Code::Syntax,
                            line.span.clone(),
                            "a song id is a decimal number from 0 to 254",
                        )),
                    },
                    [".", "accept", entity, value] => match u64::from_str_radix(value, 16) {
                        Ok(value) => accept.push((entity.to_string(), value)),
                        Err(_) => diagnostics.push(Diagnostic::error(
                            Code::Syntax,
                            line.span.clone(),
                            "a fingerprint is 16 hexadecimal digits",
                        )),
                    },
                    _ => {
                        if let Err(diagnostic) =
                            declaration::parse(&file, text, line).and_then(|declaration| {
                                memory.declare(&declaration, &source.path, &catalog)
                            })
                        {
                            diagnostics.push(diagnostic);
                        }
                    }
                }
            }
            syntax::Node::Block { head, body, .. } => {
                let tokens = structure::tokens(&file, text, head);
                let texts: Vec<&str> = tokens.iter().map(|(word, _)| *word).collect();
                let (name, new) = match texts.as_slice() {
                    ["entity", name, "{"] => (*name, false),
                    ["entity", name, "new", "{"] => (*name, true),
                    _ => {
                        diagnostics.push(Diagnostic::error(
                            Code::Entry,
                            head.span.clone(),
                            "expected `entity NAME {` or `entity NAME new {`",
                        ));
                        continue;
                    }
                };
                let mut entries = Vec::new();
                for entry in body {
                    let syntax::Node::Block {
                        head: entry_head,
                        body: entry_body,
                        ..
                    } = entry
                    else {
                        diagnostics.push(Diagnostic::error(
                            Code::Entry,
                            entry.span(),
                            "expected `entry NAME {`",
                        ));
                        continue;
                    };
                    let tokens = structure::tokens(&file, text, entry_head);
                    let texts: Vec<&str> = tokens.iter().map(|(word, _)| *word).collect();
                    let (slot, own) = match texts.as_slice() {
                        ["entry", entry_name, "{"] => (entry_slot(entry_name), false),
                        ["entry", entry_name, "own", "{"] => (entry_slot(entry_name), true),
                        _ => (None, false),
                    };
                    let Some(slot) = slot else {
                        diagnostics.push(Diagnostic::error(
                            Code::Entry,
                            entry_head.span.clone(),
                            "expected `entry NAME {` or `entry NAME own {` with a trigger name, `init` or `slotN`",
                        ));
                        continue;
                    };
                    let operations = operations(&file, text, entry_body, &mut diagnostics);
                    // Reward anchors resolve after the start blocks are in place.
                    if new
                        && operations.iter().any(|operation| {
                            !matches!(
                                operation,
                                Operation::Start { .. } | Operation::Reward { .. }
                            )
                        })
                    {
                        diagnostics.push(Diagnostic::error(
                            Code::Entry,
                            entry_head.span.clone(),
                            "entries of a new entity accept only `start` blocks and `reward` markers",
                        ));
                    }
                    entries.push(EntryPatch {
                        slot,
                        main: texts.get(1) == Some(&"main"),
                        own,
                        operations,
                    });
                }
                entities.push(EntityPatch {
                    name: name.to_string(),
                    new,
                    entries,
                    span: head.span.clone(),
                });
            }
            _ => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "expected a declaration or an `entity` block",
            )),
        }
    }
    let field = match field {
        Some(field) => field,
        None => {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                0..0,
                "a patch names its field with `.field NAME`",
            ));
            String::new()
        }
    };
    if !diagnostics.is_empty() {
        let rendered: Vec<String> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&source))
            .collect();
        bail!("{}", rendered.join("\n"));
    }
    Ok(Patch {
        source,
        field,
        accept,
        memory,
        dialogs,
        models,
        songs,
        exits,
        entities,
    })
}
