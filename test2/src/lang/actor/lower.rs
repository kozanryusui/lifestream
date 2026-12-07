//! Compiles `actor 1` source into the stream bytes and slot tables of a member.
//!
//! The compiler writes the `.bytes` first and then the blocks in file order, each at a multiple of four
//! bytes with zero bytes in between. The zero run of the `.zero` streams
//! follows, with each stream at its declared position, and then 4 zero
//! bytes for each stream that the file does not name. The positions matter:
//! the game reads past the end of a stream into the bytes after it. After the layout it checks what the game finds when it
//! scans the stream bytes:
//!
//! - `loop` and `while effect.loading` jump back after the first byte
//!   `0xC9` from the start of the stream (`L014`).
//! - `unless small` and `party_only` skip to the first closing byte after
//!   their start (`L014`).
//! - A stream reads at most 256 bytes, a render stream at most 128 (`L010`).

use super::commands::{Command, Operand, COMMANDS};
use super::KEYWORDS;
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::statement::{parse_statement, Argument, Statement, Value};
use crate::syntax::{Node, SyntaxFile};

use lifestream_formats::battle::{ActorScriptLayout, StreamSlot};
use std::collections::HashMap;
use std::ops::Range;

/// Holds the compiled streams of a member.
pub struct Compiled {
    /// Main stream slots, with member-relative entry offsets.
    pub streams: Vec<StreamSlot>,
    /// Render stream slots, with member-relative entry offsets.
    pub render_streams: Vec<StreamSlot>,
    /// Stream bytes that follow the pointer tables.
    pub payload: Vec<u8>,
}

/// Describes a scan that the game runs over the stream bytes.
struct Scan {
    /// Block-relative offset where the scan starts; `None` scans from the stream start.
    from: Option<usize>,
    /// Block-relative offset of the byte that the scan must find.
    target: usize,
    /// Byte that the scan searches.
    marker: u8,
    /// Byte range of the block head that owns the scan.
    span: Span,
    /// Source construct that the scan belongs to, for messages.
    construct: &'static str,
}

/// Holds a compiled block before layout.
#[derive(Default)]
struct Block {
    /// Byte range of the block head.
    span: Span,
    /// Whether the block is a render stream.
    render: bool,
    /// Encoded statements.
    bytes: Vec<u8>,
    /// Block-relative byte ranges of the statements, with their source ranges.
    statements: Vec<(Range<usize>, Span)>,
    /// Scans that the block needs.
    scans: Vec<Scan>,
    /// Whether the last statement ends the stream.
    ended: bool,
    /// Whether the block ends with `fallthrough`.
    fallthrough: bool,
}

/// Holds the state of the statement compiler for a block.
struct Context<'a> {
    /// Parsed file.
    file: &'a SyntaxFile,
    /// Source text.
    source: &'a str,
    /// Render stream numbers by block name.
    renders: &'a HashMap<String, usize>,
    /// Problems found so far.
    diagnostics: Vec<Diagnostic>,
    /// Warnings found so far.
    warnings: Vec<Diagnostic>,
}

/// Compiles an actor file for a member with `layout`.
///
/// Returns the streams and the warnings, or every problem found.
pub fn lower(
    file: &SyntaxFile,
    source: &str,
    layout: &ActorScriptLayout,
) -> Result<(Compiled, Vec<Diagnostic>), Vec<Diagnostic>> {
    let (count, payload_start) = layout.sizes();
    let render_count = match layout {
        ActorScriptLayout::Auxiliary => 0,
        _ => 8,
    };
    let mut diagnostics = Vec::new();
    if let Some(header) = &file.header {
        if header.language != "actor" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "a `.basm` file must be `.language actor 1`",
            ));
        }
    }

    // Slot assignments: block index, or a `.null` or `.empty` declaration.
    let mut main: Vec<Option<Assignment>> = (0..count).map(|_| None).collect();
    let mut render: Vec<Option<Assignment>> = (0..render_count).map(|_| None).collect();
    let mut renders: HashMap<String, usize> = HashMap::new();
    let mut heads = Vec::new();
    // Byte length of the zero run from `.zeros`.
    let mut zeros_length = None;
    // Stream bytes that no stream reaches, from `.bytes`; they precede the blocks.
    let mut unreached = Vec::new();
    for node in &file.nodes {
        let (line, kind) = match node {
            Node::Declaration(line) => (line, None),
            Node::Block { head, .. } => (head, Some(heads.len())),
            other => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    other.span(),
                    "an actor file contains only `.null`, `.empty`, `.zero`, `.zeros`, `.bytes`, and stream blocks",
                ));
                continue;
            }
        };
        let words: Vec<&str> = line
            .tokens
            .iter()
            .map(|index| file.token_text(source, *index))
            .collect();
        let (keyword, position, names) = match (kind, words.as_slice()) {
            (None, [".", "zeros", length]) => {
                match length.parse::<usize>() {
                    Ok(length) => zeros_length = Some(length),
                    Err(_) => diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        line.span.clone(),
                        "`.zeros` needs the byte length of the zero run",
                    )),
                }
                continue;
            }
            (None, [".", "bytes", values @ ..]) => {
                for value in values {
                    match value
                        .strip_prefix("0x")
                        .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                    {
                        Some(byte) => unreached.push(byte),
                        None => diagnostics.push(Diagnostic::error(
                            Code::Syntax,
                            line.span.clone(),
                            format!("`{value}` is not a byte such as `0x0A`"),
                        )),
                    }
                }
                continue;
            }
            (None, [".", "zero", position, names @ ..]) => match position.parse::<usize>() {
                Ok(position) if position % 4 == 0 => ("zero", position, names),
                _ => {
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        line.span.clone(),
                        "`.zero` needs a byte position in the zero run that is a multiple of 4",
                    ));
                    continue;
                }
            },
            (None, [".", keyword @ ("null" | "empty"), names @ ..]) => (*keyword, 0, names),
            (Some(_), [keyword @ ("entry" | "render"), names @ .., "{"]) => (*keyword, 0, names),
            _ => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    line.span.clone(),
                    "expected `.null`, `.empty`, `.zero`, `.zeros`, `.bytes`, `entry names {`, or `render names {`",
                ));
                continue;
            }
        };
        if kind.is_some() {
            heads.push(keyword == "render");
        }
        for group in names.split(|word| *word == ",") {
            let assignment = match kind {
                Some(block) => Assignment::Block(block),
                None if keyword == "null" => Assignment::Null,
                None if keyword == "zero" => Assignment::Zero(position),
                None => Assignment::Empty,
            };
            let (slot, is_render) = match resolve(group, keyword == "render") {
                Some(found) => found,
                None => {
                    diagnostics.push(Diagnostic::error(
                        Code::Entry,
                        line.span.clone(),
                        format!(
                            "`{}` is no stream name; use `idle`, `streamN`, `renderN`, or `name[N]`",
                            group.concat()
                        ),
                    ));
                    continue;
                }
            };
            if kind.is_some() && is_render != (keyword == "render") {
                diagnostics.push(Diagnostic::error(
                    Code::Entry,
                    line.span.clone(),
                    format!(
                        "`{}` is a render stream name in an `entry` block",
                        group.concat()
                    ),
                ));
                continue;
            }
            let slots = match is_render {
                true => &mut render,
                false => &mut main,
            };
            match slots.get_mut(slot) {
                Some(target @ None) => *target = Some(assignment),
                Some(Some(_)) => diagnostics.push(Diagnostic::error(
                    Code::Name,
                    line.span.clone(),
                    format!("stream `{}` is assigned twice", group.concat()),
                )),
                None => diagnostics.push(Diagnostic::error(
                    Code::Entry,
                    line.span.clone(),
                    format!("this model has no stream `{}`", group.concat()),
                )),
            }
            if is_render {
                if let Some(name) = group.first() {
                    renders.insert(name.to_string(), slot);
                }
            }
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let mut context = Context {
        file,
        source,
        renders: &renders,
        diagnostics: Vec::new(),
        warnings: Vec::new(),
    };
    let mut blocks = Vec::new();
    for (node, render) in file
        .nodes
        .iter()
        .filter(|node| matches!(node, Node::Block { .. }))
        .zip(heads)
    {
        let Node::Block { head, body, .. } = node else {
            continue;
        };
        let mut block = Block {
            span: head.span.clone(),
            render,
            ..Block::default()
        };
        match render {
            true => context.render_body(body, &mut block),
            false => context.action_body(body, 0, &mut block),
        }
        if !block.ended && !block.fallthrough {
            context.diagnostics.push(Diagnostic::error(
                Code::Entry,
                head.span.clone(),
                "the block does not end the stream; end it with `fallthrough`",
            ));
        }
        blocks.push(block);
    }

    // Lays out the blocks; fallthroughs run through the zero bytes in between.
    let mut payload = unreached;
    let mut offsets = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let padding = payload.len().next_multiple_of(4) - payload.len();
        if let Some(previous) = index.checked_sub(1).and_then(|index| blocks.get(index)) {
            if previous.fallthrough && padding > 0 {
                let statement = match previous.render {
                    true => "tick",
                    false => "motion(clip=anim_0)",
                };
                context.warnings.push(Diagnostic::warning(
                    Code::Behavior,
                    previous.span.clone(),
                    format!("the block falls through {padding} filler bytes, which run as `{statement}`"),
                ));
            }
            if previous.fallthrough && previous.render != block.render {
                context.diagnostics.push(Diagnostic::error(
                    Code::Entry,
                    previous.span.clone(),
                    "a block cannot fall through into a block of the other kind",
                ));
            }
        }
        payload.resize(payload.len() + padding, 0);
        offsets.push(payload.len());
        payload.extend_from_slice(&block.bytes);
    }
    // The zero bytes of the streams without a block follow the last block.
    let fillers = main
        .iter()
        .chain(&render)
        .any(|slot| matches!(slot, None | Some(Assignment::Zero(_))));
    if let Some(last) = blocks.last().filter(|block| block.fallthrough) {
        match fillers && !last.render {
            true => context.warnings.push(Diagnostic::warning(
                Code::Behavior,
                last.span.clone(),
                "the last block falls through into the zero bytes of the streams without a block, which run as `motion(clip=anim_0)`",
            )),
            false => context.diagnostics.push(Diagnostic::error(
                Code::Entry,
                last.span.clone(),
                "the last block falls through, but no block follows it",
            )),
        }
    }
    check_scans(&blocks, &offsets, &payload, &mut context.diagnostics);
    payload.resize(payload.len().next_multiple_of(4), 0);
    // The zero run holds the `.zero` streams at their positions; it is at
    // least 4 bytes longer than the last position.
    let zero_start = payload.len();
    let zero_end = main
        .iter()
        .chain(&render)
        .filter_map(|slot| match slot {
            Some(Assignment::Zero(position)) => Some(position + 4),
            _ => None,
        })
        .max();
    if let Some(end) = zero_end {
        match zeros_length {
            Some(length) if length < end => context.diagnostics.push(Diagnostic::error(
                Code::Range,
                0..0,
                format!("`.zeros {length}` is shorter than the {end} bytes that the `.zero` streams need"),
            )),
            _ => payload.resize(zero_start + zeros_length.unwrap_or(end).max(end), 0),
        }
    }

    // Streams without a block point to 4 zero bytes each at the end.
    let mut slots = |assignments: &[Option<Assignment>]| -> Vec<StreamSlot> {
        assignments
            .iter()
            .map(|assignment| match assignment {
                Some(Assignment::Block(block)) => StreamSlot::Entry {
                    offset: payload_start + offsets.get(*block).copied().unwrap_or(0),
                },
                Some(Assignment::Null) => StreamSlot::Absent,
                Some(Assignment::Empty) => StreamSlot::Empty,
                Some(Assignment::Zero(position)) => StreamSlot::Entry {
                    offset: payload_start + zero_start + position,
                },
                None => {
                    let offset = payload_start + payload.len();
                    payload.extend_from_slice(&[0; 4]);
                    StreamSlot::Entry { offset }
                }
            })
            .collect()
    };
    let streams = slots(&main);
    let render_streams = slots(&render);
    if !context.diagnostics.is_empty() {
        return Err(context.diagnostics);
    }
    Ok((
        Compiled {
            streams,
            render_streams,
            payload,
        },
        context.warnings,
    ))
}

/// Selects what a stream slot points to.
enum Assignment {
    /// The start of the block with this index.
    Block(usize),
    /// A null pointer (`.null`).
    Null,
    /// A pointer at the end of the member (`.empty`).
    Empty,
    /// A pointer to this byte position in the zero run after the blocks (`.zero`).
    Zero(usize),
}

/// Returns the slot of a stream name and whether it is a render stream.
///
/// `group` is the tokens of `name` or `name[N]`; names in a `render` block
/// are render streams.
fn resolve(group: &[&str], render: bool) -> Option<(usize, bool)> {
    match group {
        [name, "[", number, "]"] if super::is_name(name) => Some((number.parse().ok()?, render)),
        ["idle"] if !render => Some((0, false)),
        [name] => {
            if let Some(number) = name.strip_prefix("render") {
                return Some((number.parse().ok()?, true));
            }
            let number: usize = name.strip_prefix("stream")?.parse().ok()?;
            (number > 0 && !render).then_some((number, false))
        }
        _ => None,
    }
}

impl Context<'_> {
    /// Compiles the statements of an action block at nesting `depth`.
    fn action_body(&mut self, body: &[Node], depth: usize, block: &mut Block) {
        let mut ended_reported = false;
        for node in body {
            if block.fallthrough {
                self.diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "`fallthrough` must be the last statement of a block",
                ));
            }
            if block.ended && depth == 0 && !ended_reported {
                self.warnings.push(Diagnostic::warning(
                    Code::Behavior,
                    node.span(),
                    "statement after the end of the stream; it never runs",
                ));
                ended_reported = true;
            }
            let start = block.bytes.len();
            match node {
                Node::Statement(line) => match parse_statement(self.file, self.source, line) {
                    Ok(statement) => {
                        if matches!(&statement, Statement::Keyword { name, .. } if name == "fallthrough")
                        {
                            if depth > 0 {
                                self.diagnostics.push(Diagnostic::error(
                                    Code::Syntax,
                                    line.span.clone(),
                                    "`fallthrough` must be the last statement of a block",
                                ));
                            }
                            block.fallthrough = true;
                            continue;
                        }
                        match action(&statement, self.renders, &mut block.bytes) {
                            Ok(ends) => {
                                if ends && depth == 0 {
                                    block.ended = true;
                                }
                                // `motion.loop_staggered` holds the loop marker and its end.
                                if ends && block.bytes.get(start) == Some(&0xa9) {
                                    block.scans.push(Scan {
                                        from: None,
                                        target: start + 1,
                                        marker: 0xc9,
                                        span: line.span.clone(),
                                        construct: "`motion.loop_staggered`",
                                    });
                                }
                            }
                            Err(mut found) => self.diagnostics.append(&mut found),
                        }
                    }
                    Err(diagnostic) => self.diagnostics.push(diagnostic),
                },
                Node::Block { head, body, .. } => {
                    let words: Vec<&str> = head
                        .tokens
                        .iter()
                        .map(|index| self.file.token_text(self.source, *index))
                        .collect();
                    let (open, close, construct) = match words.as_slice() {
                        ["unless", "small", "{"] => (0xb3, 0xb2, "`unless small`"),
                        ["party_only", "{"] => (0xce, 0xcd, "`party_only`"),
                        ["loop", "{"] => (0xc9, 0xc1, "the loop"),
                        ["while", "effect", ".", "loading", "{"] => {
                            (0xc9, 0xca, "`while effect.loading`")
                        }
                        _ => {
                            self.diagnostics.push(Diagnostic::error(
                                Code::Syntax,
                                head.span.clone(),
                                "expected `unless small {`, `party_only {`, `loop {`, or `while effect.loading {`",
                            ));
                            continue;
                        }
                    };
                    block.bytes.push(open);
                    self.action_body(body, depth + 1, block);
                    let target = block.bytes.len();
                    block.bytes.push(close);
                    // Loops search the marker from the stream start; skips search the closing byte.
                    block.scans.push(match open {
                        0xc9 => Scan {
                            from: None,
                            target: start,
                            marker: 0xc9,
                            span: head.span.clone(),
                            construct,
                        },
                        _ => Scan {
                            from: Some(start + 1),
                            target,
                            marker: close,
                            span: head.span.clone(),
                            construct,
                        },
                    });
                    // A `loop` ends the stream; `while` continues after it.
                    if close == 0xc1 && depth == 0 {
                        block.ended = true;
                    }
                }
                other => self.diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    other.span(),
                    "expected a statement",
                )),
            }
            block
                .statements
                .push((start..block.bytes.len(), node.span()));
        }
    }

    /// Compiles the statements of a render block.
    fn render_body(&mut self, body: &[Node], block: &mut Block) {
        for node in body {
            if block.fallthrough {
                self.diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "`fallthrough` must be the last statement of a block",
                ));
            }
            let Node::Statement(line) = node else {
                self.diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "render blocks contain only statements",
                ));
                continue;
            };
            let start = block.bytes.len();
            match parse_statement(self.file, self.source, line) {
                Ok(Statement::Keyword { name, span }) => match name.as_str() {
                    "fallthrough" => block.fallthrough = true,
                    "restart" => block.bytes.push(0xfe),
                    "end" => block.bytes.push(0xff),
                    "tick" => block.bytes.push(0x00),
                    _ => self.diagnostics.push(Diagnostic::error(
                        Code::Kind,
                        span,
                        format!("`{name}` is not a render statement"),
                    )),
                },
                Ok(Statement::Call {
                    name,
                    arguments,
                    span,
                    ..
                }) if name == "texture.offset" => {
                    const OFFSET: Command = Command {
                        name: "texture.offset",
                        opcode: 0xfd,
                        operands: &[
                            ("u", Operand::Byte(255)),
                            ("v", Operand::Byte(255)),
                            ("frames", Operand::Byte(255)),
                        ],
                    };
                    let none = |_: &str| None;
                    if let Err(mut found) =
                        encode(&OFFSET, &arguments, &span, &none, &mut block.bytes)
                    {
                        self.diagnostics.append(&mut found);
                    }
                }
                Ok(Statement::Call {
                    name, name_span, ..
                }) => self.diagnostics.push(Diagnostic::error(
                    Code::Kind,
                    name_span,
                    format!("`{name}` is not a render statement"),
                )),
                Err(diagnostic) => self.diagnostics.push(diagnostic),
            }
            block.ended = matches!(block.bytes.last(), Some(0xfe | 0xff)) && !block.fallthrough;
            block
                .statements
                .push((start..block.bytes.len(), node.span()));
        }
    }
}

/// Appends the bytes of an action statement and returns whether it ends the stream.
fn action(
    statement: &Statement,
    renders: &HashMap<String, usize>,
    out: &mut Vec<u8>,
) -> Result<bool, Vec<Diagnostic>> {
    let (name, arguments, span, name_span) = match statement {
        Statement::Keyword { name, span } => (name, &[][..], span, span),
        Statement::Call {
            name,
            arguments,
            span,
            name_span,
        } => (name, arguments.as_slice(), span, name_span),
    };
    let render = |name: &str| -> Option<u8> {
        let stream = renders
            .get(name)
            .copied()
            .or_else(|| name.strip_prefix("render")?.parse().ok())?;
        u8::try_from(stream).ok().filter(|stream| *stream < 8)
    };
    let argument = |wanted: &str| {
        arguments
            .iter()
            .find(|argument| argument.name.as_deref() == Some(wanted))
    };
    match name.as_str() {
        "restart" => {
            out.extend_from_slice(&[0xfe, 0xc0]);
            return Ok(true);
        }
        // `0xFF` acts as `finish` in an action stream.
        "end" if arguments.is_empty() => {
            out.push(0xff);
            return Ok(true);
        }
        "motion" => {
            const MOTION: Command = Command {
                name: "motion",
                opcode: 0,
                operands: &[("clip", Operand::Clip)],
            };
            let mut bytes = Vec::new();
            encode(&MOTION, arguments, span, &render, &mut bytes)?;
            // Bytes 0x8E and up are operations, so only slots 0 to 141 play from a byte.
            match bytes.get(1) {
                Some(clip @ 0..=0x8d) => out.push(*clip),
                _ => {
                    return Err(vec![Diagnostic::error(
                        Code::Range,
                        span.clone(),
                        "`motion` plays clips `anim_0` to `anim_141`",
                    )])
                }
            }
            return Ok(false);
        }
        "motion.loop_staggered" => {
            const STAGGERED: Command = Command {
                name: "motion.loop_staggered",
                opcode: 0xa9,
                operands: &[("clip", Operand::Clip)],
            };
            let mut bytes = Vec::new();
            encode(&STAGGERED, arguments, span, &render, &mut bytes)?;
            if let Some(clip) = bytes.get(1) {
                out.extend_from_slice(&[0xa9, 0xc9, *clip, 0xc1]);
            }
            return Ok(true);
        }
        "wait" | "wait.set" => {
            let wait = name == "wait";
            match (
                arguments,
                argument("frames").map(|argument| &argument.value),
            ) {
                ([], _) if wait => out.push(0xf3),
                ([_], Some(Value::Name(stored))) if stored == "stored" => {
                    out.push(0xc5);
                    if wait {
                        out.push(0xf3);
                    }
                }
                ([_], Some(Value::Integer(frames))) => match u8::try_from(*frames) {
                    Ok(frames) => {
                        out.extend_from_slice(&[0xf4, frames]);
                        if wait {
                            out.push(0xf3);
                        }
                    }
                    Err(_) => {
                        return Err(vec![Diagnostic::error(
                            Code::Range,
                            span.clone(),
                            format!("{frames} is outside 0 to 255"),
                        )])
                    }
                },
                _ => {
                    return Err(vec![Diagnostic::error(
                        Code::Argument,
                        span.clone(),
                        format!("`{name}` takes `frames=N` or `frames=stored`"),
                    )])
                }
            }
            return Ok(false);
        }
        _ => {}
    }
    // `numbers=false` is the default of `target.hurt`.
    let arguments: Vec<Argument> = arguments
        .iter()
        .filter(|argument| {
            !(name == "target.hurt"
                && argument.name.as_deref() == Some("numbers")
                && matches!(&argument.value, Value::Name(value) if value == "false"))
        })
        .cloned()
        .collect();
    let rows: Vec<&Command> = COMMANDS
        .iter()
        .filter(|command| command.name == name)
        .collect();
    if rows.is_empty()
        || (matches!(statement, Statement::Keyword { .. }) && !KEYWORDS.contains(&name.as_str()))
    {
        return Err(vec![Diagnostic::error(
            Code::Kind,
            name_span.clone(),
            format!("`{name}` is not an actor operation"),
        )]);
    }
    let mut first_error = None;
    for command in rows {
        let mut bytes = Vec::new();
        match encode(command, &arguments, span, &render, &mut bytes) {
            Ok(()) => {
                out.extend_from_slice(&bytes);
                return Ok(matches!(command.opcode, 0xee | 0xf1));
            }
            Err(found) => {
                first_error.get_or_insert(found);
            }
        }
    }
    Err(first_error.unwrap_or_default())
}

/// Appends the opcode and operands of `command` for the arguments of a call.
fn encode(
    command: &Command,
    arguments: &[Argument],
    span: &Span,
    renders: &dyn Fn(&str) -> Option<u8>,
    out: &mut Vec<u8>,
) -> Result<(), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    for argument in arguments {
        let known = argument
            .name
            .as_ref()
            .is_some_and(|name| command.operands.iter().any(|(operand, _)| operand == name));
        if !known {
            let names: Vec<String> = command
                .operands
                .iter()
                .map(|(name, _)| format!("`{name}`"))
                .collect();
            diagnostics.push(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                match &argument.name {
                    Some(name) => format!(
                        "`{}` has no argument `{name}`; its arguments are {}",
                        command.name,
                        names.join(", ")
                    ),
                    None => format!("arguments of `{}` must be named", command.name),
                },
            ));
        }
    }
    out.push(command.opcode);
    for (name, operand) in command.operands {
        let mut given = arguments
            .iter()
            .filter(|argument| argument.name.as_deref() == Some(name));
        match (given.next(), given.next(), operand) {
            (Some(argument), None, _) => {
                if let Err(diagnostic) =
                    operand.lower(&argument.value, &argument.span, renders, out)
                {
                    diagnostics.push(diagnostic);
                }
            }
            (Some(_), Some(argument), _) => diagnostics.push(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("argument `{name}` is given twice"),
            )),
            (None, _, Operand::Unused) => out.extend_from_slice(&[0, 0]),
            (None, _, _) => diagnostics.push(Diagnostic::error(
                Code::Argument,
                span.clone(),
                format!("`{}` needs the argument `{name}`", command.name),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(()),
        false => Err(diagnostics),
    }
}

/// Checks the stream lengths and the byte scans of the laid-out blocks.
fn check_scans(
    blocks: &[Block],
    offsets: &[usize],
    payload: &[u8],
    diagnostics: &mut Vec<Diagnostic>,
) {
    for (index, block) in blocks.iter().enumerate() {
        let Some(start) = offsets.get(index).copied() else {
            continue;
        };
        // Blocks that a stream starting here runs through.
        let mut chain = index;
        while blocks.get(chain).is_some_and(|block| block.fallthrough) && chain + 1 < blocks.len() {
            chain += 1;
        }
        let end = offsets.get(chain).copied().unwrap_or(start)
            + blocks.get(chain).map_or(0, |block| block.bytes.len());
        let limit = match block.render {
            true => 128,
            false => 256,
        };
        if end - start > limit {
            diagnostics.push(Diagnostic::error(
                Code::Capacity,
                block.span.clone(),
                format!(
                    "the stream starting here is {} bytes long; at most {limit} bytes are read",
                    end - start
                ),
            ));
        }
        // Checks the scans of this block and of the blocks it falls into.
        for (scanned, scanned_block) in blocks.iter().enumerate().take(chain + 1).skip(index) {
            let base = offsets.get(scanned).copied().unwrap_or(0);
            for scan in &scanned_block.scans {
                // Scans from a later position are checked for their own block only.
                let from = match scan.from {
                    Some(from) if scanned == index => base + from,
                    Some(_) => continue,
                    None => start,
                };
                let target = base + scan.target;
                let found = payload
                    .get(from..)
                    .and_then(|bytes| bytes.iter().position(|byte| *byte == scan.marker))
                    .map(|position| from + position);
                if found == Some(target) {
                    continue;
                }
                let at = found.and_then(|found| {
                    let relative = found.checked_sub(base)?;
                    scanned_block
                        .statements
                        .iter()
                        .find(|(range, _)| range.contains(&relative))
                        .map(|(_, span)| span.clone())
                });
                diagnostics.push(Diagnostic::error(
                    Code::Scan,
                    at.unwrap_or(scan.span.clone()),
                    format!(
                        "{} searches byte {:#04x} ({}) and stops at this value first; change the value or move the statement",
                        scan.construct, scan.marker, scan.marker
                    ),
                ));
            }
        }
    }
}
