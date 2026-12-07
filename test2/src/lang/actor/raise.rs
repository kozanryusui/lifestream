//! Decompiles the streams of an actor member into `actor 1` source.
//!
//! Each distinct stream start becomes an `entry` or `render` block that
//! lists every stream starting there, in byte order. A block ends where the
//! next block starts. Stream bytes before the first block, which no stream
//! reaches, become `.bytes` declarations. Streams that point into
//! the run of zero bytes at the end of the member are filler streams: they
//! get no block, and `.zero` declarations keep their positions in the run,
//! because the game reads past a stream into the bytes after it.
//!
//! The decoder writes the statements of a block in a flat list first, with
//! the loop marker bytes as placeholders; [`loops`] then pairs the markers
//! into `loop { }` and `while effect.loading { }` blocks.

use super::commands::{clip, Command, Operand, COMMANDS};
use super::KEYWORDS;
use crate::asset::names::sound_file;
use crate::print::Writer;

use anyhow::{bail, Context, Result};
use lifestream_formats::battle::{ActorScriptMetadata, ActorScripts, StreamSlot};
use std::collections::BTreeMap;

/// Marks the loop start byte `0xC9` in the flat statement list.
const MARK: &str = "mark";
/// Marks the loop end byte `0xC1` in the flat statement list.
const REPEAT: &str = "repeat";
/// Marks the `while effect.loading` end byte `0xCA` in the flat statement list.
const RETRY: &str = "retry";

/// Describes a block start of a member.
#[derive(Default)]
struct Block {
    /// Names of the streams that start here.
    names: Vec<String>,
    /// Whether the block is a render stream.
    render: bool,
    /// Whether an action stream starts here.
    action: bool,
}

/// Returns the source of the streams of a member whose stream bytes start at `payload_start`.
pub fn raise(scripts: &ActorScripts, payload_start: usize) -> Result<String> {
    let mut blocks: BTreeMap<usize, Block> = BTreeMap::new();
    let mut null = Vec::new();
    let mut empty = Vec::new();
    let mut slots: Vec<(String, bool, &StreamSlot)> = scripts
        .streams
        .iter()
        .enumerate()
        .map(|(index, slot)| (stream_name(index), false, slot))
        .collect();
    if let ActorScriptMetadata::Actor { render_streams, .. } = &scripts.metadata {
        for (index, slot) in render_streams.iter().enumerate() {
            slots.push((format!("render{index}"), true, slot));
        }
    }
    for (name, render, slot) in slots {
        match slot {
            StreamSlot::Entry { offset } => {
                let block = blocks.entry(*offset).or_default();
                block.render |= render;
                block.action |= !render;
                block.names.push(name);
            }
            StreamSlot::Empty => empty.push(name),
            StreamSlot::Absent => null.push(name),
        }
    }

    let bytes = &scripts.bytes;
    // Filler streams point into the run of zero bytes at the end of the
    // member; `filler` is the start of that run.
    let mut filler = bytes.len();
    for start in blocks.keys().rev() {
        let zero = bytes
            .get(*start..filler)
            .is_some_and(|tail| tail.iter().all(|byte| *byte == 0));
        if !zero {
            break;
        }
        filler = *start;
    }

    // Filler streams by position in the zero run, in byte order.
    let mut zeros: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (start, block) in blocks.range(filler..) {
        zeros
            .entry(start - filler)
            .or_default()
            .extend(block.names.iter().cloned());
    }
    // Stream bytes before the first block that no stream reaches.
    let first = blocks.keys().next().copied().unwrap_or(filler).min(filler);
    let unreached = bytes
        .get(payload_start..first)
        .is_some_and(|region| region.iter().any(|byte| *byte != 0));

    let mut writer = Writer::default();
    writer.line(".language actor 1");
    if !null.is_empty() {
        writer.blank();
        writer.line(&format!(".null {}", null.join(", ")));
    }
    if !empty.is_empty() {
        writer.blank();
        writer.line(&format!(".empty {}", empty.join(", ")));
    }
    if !zeros.is_empty() {
        writer.blank();
        for (position, names) in &zeros {
            writer.line(&format!(".zero {position} {}", names.join(", ")));
        }
        // The run is longer than its last filler stream needs.
        let length = bytes.len() - filler;
        if zeros
            .keys()
            .next_back()
            .is_some_and(|last| last + 4 != length)
        {
            writer.line(&format!(".zeros {length}"));
        }
    }
    if let Some(region) = bytes.get(payload_start..first).filter(|_| unreached) {
        writer.blank();
        for chunk in region.chunks(16) {
            let values: Vec<String> = chunk.iter().map(|byte| format!("0x{byte:02X}")).collect();
            writer.line(&format!(".bytes {}", values.join(" ")));
        }
    }
    let starts: Vec<usize> = blocks.keys().copied().collect();
    for (position, (start, block)) in blocks.iter().enumerate() {
        if *start >= filler {
            break;
        }
        let end = starts.get(position + 1).copied().unwrap_or(filler);
        if block.render && block.action {
            bail!("the block at {start:#x} is an action and a render stream");
        }
        writer.blank();
        let names = block.names.join(", ");
        let (head, lines) = match block.render {
            true => (
                format!("render {names}"),
                render_stream(bytes, *start, end)?,
            ),
            false => (format!("entry {names}"), action_stream(bytes, *start, end)?),
        };
        writer.open(&head);
        for line in lines {
            if line == "}" {
                writer.close();
            } else if let Some(head) = line.strip_suffix(" {") {
                writer.open(head);
            } else {
                writer.line(&line);
            }
        }
        writer.close();
    }
    Ok(writer.finish())
}

/// Returns the generated name of main stream `index`.
pub fn stream_name(index: usize) -> String {
    match index {
        0 => "idle".to_string(),
        _ => format!("stream{index}"),
    }
}

/// Returns the lines of an action block from byte `start` up to the next block at `end`.
///
/// Lines that open a block end with ` {`; `}` closes it.
fn action_stream(bytes: &[u8], start: usize, end: usize) -> Result<Vec<String>> {
    let byte = |position: usize| bytes.get(position).copied().filter(|_| position < end);
    let mut lines = Vec::new();
    // Open blocks by closing byte.
    let mut open: Vec<u8> = Vec::new();
    let mut position = start;
    let mut ended = false;
    let mut unreachable = false;
    while position < end {
        // Padding after the end of the stream is shorter than 4 bytes.
        if ended && end - position < 4 {
            break;
        }
        if ended && !unreachable {
            lines.push("# unreachable".to_string());
            unreachable = true;
        }
        // The stream counter has 8 bits, so a stream reads at most 256 bytes.
        if position - start >= 256 {
            bail!("the block at {start:#x} is longer than 256 bytes");
        }
        let opcode = byte(position).context("actor stream ends early")?;
        let (line, length) = match opcode {
            0x00..=0x8d => (format!("motion(clip={})", clip(opcode)), 1),
            0xb3 => {
                open.push(0xb2);
                ("unless small {".to_string(), 1)
            }
            0xce => {
                open.push(0xcd);
                ("party_only {".to_string(), 1)
            }
            0xb2 | 0xcd => {
                if open.pop() != Some(opcode) {
                    bail!("byte {opcode:#04x} at {position:#x} closes no block");
                }
                ("}".to_string(), 1)
            }
            0xc9 => (MARK.to_string(), 1),
            0xc1 => (REPEAT.to_string(), 1),
            0xca => (RETRY.to_string(), 1),
            // `0xA9 0xC9 clip 0xC1`: the loop marker is the first operand.
            0xa9 => match (byte(position + 1), byte(position + 2), byte(position + 3)) {
                (Some(0xc9), Some(motion), Some(0xc1)) => {
                    (format!("motion.loop_staggered(clip={})", clip(motion)), 4)
                }
                _ => bail!("`0xa9` at {position:#x} is not followed by a loop marker and `0xc1`"),
            },
            // `wait.set` followed by `wait()` is a single wait.
            0xf4 => {
                let frames = byte(position + 1).context("actor wait.set ends early")?;
                match byte(position + 2) {
                    Some(0xf3) => (format!("wait(frames={frames})"), 3),
                    _ => (format!("wait.set(frames={frames})"), 2),
                }
            }
            0xc5 => match byte(position + 1) {
                Some(0xf3) => ("wait(frames=stored)".to_string(), 2),
                _ => ("wait.set(frames=stored)".to_string(), 1),
            },
            0xf3 => ("wait()".to_string(), 1),
            // `0xFF` acts as `finish`; `end` keeps the byte.
            0xff => ("end".to_string(), 1),
            0xfe => match byte(position + 1) {
                Some(0xc0) => ("restart".to_string(), 2),
                _ => bail!("`0xfe` at {position:#x} is not followed by `0xc0`"),
            },
            _ => {
                let command = COMMANDS
                    .iter()
                    .find(|command| command.opcode == opcode)
                    .with_context(|| {
                        format!("byte {opcode:#04x} at {position:#x} has no operation")
                    })?;
                let line = statement(command, bytes.get(position + 1..end).unwrap_or(&[]))
                    .with_context(|| {
                        format!(
                            "the operands of `{}` at {position:#x} have no source form",
                            command.name
                        )
                    })?;
                let length = 1 + command
                    .operands
                    .iter()
                    .map(|(_, operand)| operand.width())
                    .sum::<usize>();
                (line, length)
            }
        };
        if position + length > end {
            bail!("the instruction at {position:#x} runs into the next block");
        }
        // Inside `unless small` and `party_only`, the skipped path continues after the block.
        ended = open.is_empty()
            && (matches!(opcode, 0xee | 0xff | 0xf1 | 0xc1 | 0xa9) || line == "restart");
        lines.push(line);
        position += length;
    }
    if !open.is_empty() {
        bail!("the block at {start:#x} ends inside `unless small` or `party_only`");
    }
    loops(&mut lines)?;
    if !ended {
        lines.push("fallthrough".to_string());
    }
    Ok(lines)
}

/// Returns the statement of a command with its operand bytes.
fn statement(command: &Command, bytes: &[u8]) -> Option<String> {
    let mut arguments = Vec::new();
    let mut unused = Vec::new();
    let mut color = None;
    let mut sound = None;
    let mut offset = 0;
    for (name, operand) in command.operands {
        let operand_bytes = bytes.get(offset..)?;
        let value = operand.raise(operand_bytes)?;
        offset += operand.width();
        match operand {
            // `unused` follows the other arguments and is left out when 0.
            Operand::Unused if value != "0" => unused.push(format!("{name}={value}")),
            Operand::Unused => {}
            Operand::RgbPacked => {
                if let [a, b, c, ..] = operand_bytes {
                    color = Some([*a, *b, *c]);
                }
                arguments.push(format!("{name}={value}"));
            }
            _ => {
                if *name == "sound" {
                    sound = value.parse::<u32>().ok().and_then(sound_file);
                }
                arguments.push(format!("{name}={value}"));
            }
        }
    }
    arguments.extend(unused);
    if arguments.is_empty() && KEYWORDS.contains(&command.name) {
        return Some(command.name.to_string());
    }
    let mut line = format!("{}({})", command.name, arguments.join(", "));
    if let Some([a, b, c]) = color {
        // The game uses `(a << 10) | (b << 5) | c` as a 24-bit color, red in the low byte.
        let packed = (u32::from(a) << 10) | (u32::from(b) << 5) | u32::from(c);
        line.push_str(&format!(
            "  # rgb8(0x{:02X}, 0x{:02X}, 0x{:02X})",
            packed & 0xff,
            (packed >> 8) & 0xff,
            (packed >> 16) & 0xff
        ));
    }
    if let Some(file) = sound {
        line.push_str(&format!(" # {file}"));
    }
    Some(line)
}

/// Turns the loop marker placeholders of a block into loop blocks.
///
/// The first `0xC9` and the next `0xC1` or `0xCA` at the same nesting depth
/// become `loop { }` or `while effect.loading { }`. Fails on markers without
/// a partner.
fn loops(lines: &mut [String]) -> Result<()> {
    if let Some(mark) = lines.iter().position(|line| line == MARK) {
        let mut depth = 0isize;
        let mut close = None;
        for (offset, line) in lines.iter().enumerate().skip(mark + 1) {
            if line.ends_with(" {") {
                depth += 1;
            } else if line == "}" {
                depth -= 1;
                if depth < 0 {
                    break;
                }
            } else if depth == 0 && (line == REPEAT || line == RETRY) {
                close = Some(offset);
                break;
            }
        }
        if let Some(close) = close {
            let opening = match lines.get(close).map(String::as_str) {
                Some(REPEAT) => "loop {",
                _ => "while effect.loading {",
            };
            if let Some(line) = lines.get_mut(mark) {
                *line = opening.to_string();
            }
            if let Some(line) = lines.get_mut(close) {
                *line = "}".to_string();
            }
        }
    }
    if let Some(line) = lines
        .iter()
        .find(|line| matches!(line.as_str(), MARK | REPEAT | RETRY))
    {
        bail!("loop marker `{line}` has no partner in its block");
    }
    Ok(())
}

/// Returns the lines of a render block from byte `start` up to the next block at `end`.
fn render_stream(bytes: &[u8], start: usize, end: usize) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let mut position = start;
    let mut ended = false;
    let mut unreachable = false;
    while position < end {
        if ended && end - position < 4 {
            break;
        }
        if ended && !unreachable {
            lines.push("# unreachable".to_string());
            unreachable = true;
        }
        let opcode = bytes
            .get(position)
            .copied()
            .context("render stream ends early")?;
        let (line, length) = match opcode {
            0xfd => match bytes.get(position + 1..position + 4) {
                Some([u, v, frames]) if position + 4 <= end => (
                    format!("texture.offset(u=0x{u:02X}, v={v}, frames={frames})"),
                    4,
                ),
                _ => bail!("`texture.offset` at {position:#x} runs into the next block"),
            },
            0xfe => ("restart".to_string(), 1),
            0xff => ("end".to_string(), 1),
            // Every other byte waits one frame; the compiler writes 0.
            0x00 => ("tick".to_string(), 1),
            other => bail!("render byte {other:#04x} at {position:#x} has no source form"),
        };
        ended = opcode >= 0xfe;
        lines.push(line);
        position += length;
    }
    if !ended {
        lines.push("fallthrough".to_string());
    }
    Ok(lines)
}
