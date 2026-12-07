//! Converts single field instructions to source lines and back.
//!
//! Each instruction is one line: a statement, a conditional jump, a forward
//! or backward jump, or `return`. The decompiler nests the jumps into blocks
//! (see [`super::raise`]); the compiler assembles them (see
//! [`super::lower`]). An instruction or operand value without a source form
//! fails with `L016`.

use super::commands::{self, Arg, Kind, Nibble, Spec};
use super::kawai;
use super::memory::{Names as MemoryNames, Symbol, Usage, Variable, WidePart};
use super::opcodes::Instruction;
use super::statement::{
    AssignOp, BitRef, CompareOp, Condition, KeyMode, Operand, Overflow, RequestKind, Statement,
    COMPARE_OPS,
};
use crate::diagnostic::{Code, Diagnostic};
use crate::memory::SavedNames;
use crate::source::Span;
use crate::syntax::statement::{Argument, Value};
use lifestream_vm_field::opcode_table::{OPCODES, SPECIALS};

use anyhow::{anyhow, bail, Result};
use std::cmp::Reverse;
use std::collections::HashMap;

/// Lists the button names of `IFKEY` by mask bit.
pub const BUTTONS: [(&str, u16); 15] = [
    ("camera", 0x0001),
    ("target", 0x0002),
    ("page_previous", 0x0004),
    ("page_next", 0x0008),
    ("menu", 0x0010),
    ("confirm", 0x0020),
    ("cancel", 0x0040),
    ("switch", 0x0080),
    ("assist", 0x0100),
    ("alternate", 0x0200),
    ("start", 0x0800),
    ("up", 0x1000),
    ("right", 0x2000),
    ("down", 0x4000),
    ("left", 0x8000),
];

/// Names the button test that matches every button: mask `0xffff`.
const ANY_BUTTON: &str = "any";

/// Lists the character names by character number; `0xff` is `empty`.
pub const CHARACTERS: [&str; 11] = [
    "Cloud",
    "Barret",
    "Tifa",
    "Aerith",
    "RedXIII",
    "Yuffie",
    "CaitSith",
    "Vincent",
    "Cid",
    "YoungCloud",
    "Sephiroth",
];

/// Describes a line of an entity's code.
#[derive(Clone, Debug)]
pub enum Line {
    /// Statement that is not control flow.
    Statement(Statement),
    /// A conditional jump to a code offset when the condition is false.
    Branch {
        condition: Condition,
        /// Target, relative to the start of the code.
        target: usize,
    },
    /// A forward jump.
    Jump(usize),
    /// A backward jump.
    Back(usize),
    /// `return`, raised from the native `RET` instruction.
    Return,
}

/// Holds the field names that the decompiler writes.
pub struct RaiseNames<'a> {
    /// Entity names by entity number.
    pub entities: &'a [String],
    /// Model names by model number.
    pub models: &'a [String],
    /// Text names by text number.
    pub texts: &'a [String],
    /// Music slot names by slot number.
    pub music: &'a [String],
    /// Entry name of each slot of each entity.
    pub entries: &'a [Vec<String>],
    /// Number of the entity whose code is raised.
    pub entity: usize,
    /// Model of the entity, for clip names.
    pub model: Option<usize>,
}

/// Returns the name of a character number, or `None` without one.
fn character_name(value: u16) -> Option<&'static str> {
    match value {
        0xff => Some("empty"),
        value => CHARACTERS.get(usize::from(value)).copied(),
    }
}

/// Returns the nibble of a selector field value.
fn nibble(value: u16, nibble: Nibble) -> u8 {
    match nibble {
        Nibble::High => ((value >> 4) & 0xf) as u8,
        Nibble::Low => (value & 0xf) as u8,
    }
}

/// Returns the source value of an argument of an instruction, or `None` when it is left out.
fn raise_arg(
    arg: &Arg,
    instruction: &Instruction,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<Option<(String, Value)>> {
    if !arg.parts.is_empty() {
        return raise_group(arg, instruction, names, usage).map(Some);
    }
    let value = instruction
        .value(arg.field)
        .ok_or_else(|| anyhow!("{} has no field `{}`", instruction.mnemonic, arg.field))?;
    if let Kind::Bit(mask) | Kind::NotBit(mask) = arg.kind {
        let truth = (value & mask != 0) != matches!(arg.kind, Kind::NotBit(_));
        if arg.default == Some(u16::from(truth)) {
            return Ok(None);
        }
        return Ok(Some((arg.name.to_string(), Value::Name(truth.to_string()))));
    }
    if let Some((field, part)) = arg.bank {
        let selector = nibble(instruction.value(field).unwrap_or(0), part);
        if selector != 0 {
            let address = u8::try_from(value).map_err(|_| {
                anyhow!(
                    "L012: {} reads memory at offset {value}",
                    instruction.mnemonic
                )
            })?;
            let variable = Variable { selector, address };
            // A byte field reads a byte through either selector width. A
            // destination field holds the address; the command decides the width.
            let name = match (field_width(instruction, arg.field), arg.kind) {
                (1, kind) if kind != Kind::Destination => usage.byte(&variable),
                _ => usage.variable(&variable, arg.kind == Kind::Signed),
            }
            .ok_or_else(|| {
                anyhow!(
                    "L012: {} uses bank selector {selector}",
                    instruction.mnemonic
                )
            })?;
            return Ok(Some((arg.name.to_string(), Value::Name(name))));
        }
    }
    if arg.default == Some(value) {
        return Ok(None);
    }
    let name = |text: &str| Value::Name(text.to_string());
    let source = match arg.kind {
        Kind::Unsigned | Kind::Destination => Value::Integer(i64::from(value)),
        Kind::Signed => Value::Integer(i64::from(value as i16)),
        Kind::Bool => match value {
            0 => name("false"),
            1 => name("true"),
            other => Value::Integer(i64::from(other)),
        },
        Kind::Inverted => match value {
            0 => name("true"),
            1 => name("false"),
            other => Value::Integer(i64::from(other)),
        },
        Kind::Choice(choices) => match choices.iter().find(|(_, raw)| *raw == value) {
            Some((choice, _)) => name(choice),
            None => Value::Integer(i64::from(value)),
        },
        Kind::Entity => match names.entities.get(usize::from(value)) {
            Some(entity) => name(entity),
            None => Value::Integer(i64::from(value)),
        },
        Kind::Text => match names.texts.get(usize::from(value)) {
            Some(text) => name(text),
            None => bail!(
                "L016: {} shows text {value}, which does not exist",
                instruction.mnemonic
            ),
        },
        Kind::Model => match names.models.get(usize::from(value)) {
            Some(model) => name(model),
            None => Value::Integer(i64::from(value)),
        },
        Kind::Clip => match names.model.and_then(|model| names.models.get(model)) {
            Some(model) => name(&format!("{model}.anim_{value}")),
            None => name(&format!("anim_{value}")),
        },
        Kind::Track => match names.music.get(usize::from(value)) {
            Some(track) => name(track),
            None => Value::Integer(i64::from(value)),
        },
        Kind::Character => match character_name(value) {
            Some(character) => name(character),
            None => Value::Integer(i64::from(value)),
        },
        Kind::Asset(_) => Value::Integer(i64::from(value)),
        Kind::Angle(twin) => {
            if (u32::from(value) * 360) % 256 == 0 {
                Value::Integer(i64::from(u32::from(value) * 360 / 256))
            } else {
                return Ok(Some((twin.to_string(), Value::Integer(i64::from(value)))));
            }
        }
        Kind::Generated(prefix) => name(&format!("{prefix}{value}")),
        Kind::Tuple | Kind::Record | Kind::Rgb8 | Kind::Wide => {
            bail!("argument `{}` has no parts", arg.name)
        }
        Kind::Bit(_) | Kind::NotBit(_) => bail!("bit argument `{}` in a part", arg.name),
    };
    Ok(Some((arg.name.to_string(), source)))
}

/// Returns the source value of a composite argument.
fn raise_group(
    arg: &Arg,
    instruction: &Instruction,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<(String, Value)> {
    if arg.kind == Kind::Wide {
        let mut parts = Vec::with_capacity(arg.parts.len());
        for part in arg.parts {
            let value = instruction
                .value(part.field)
                .ok_or_else(|| anyhow!("{} has no field `{}`", instruction.mnemonic, part.field))?;
            let selector = part.bank.map_or(0, |(field, side)| {
                nibble(instruction.value(field).unwrap_or(0), side)
            });
            parts.push(match selector {
                0 => WidePart::Constant(value),
                selector => {
                    let address = u8::try_from(value).map_err(|_| {
                        anyhow!(
                            "L012: {} reads memory at offset {value}",
                            instruction.mnemonic
                        )
                    })?;
                    // A `u32` reads words and a `u24` reads bytes.
                    let word = arg.parts.len() == 2;
                    if Variable::bank(selector).is_none_or(|(_, wide)| wide != word) {
                        bail!(
                            "L016: {} reads a part with selector {selector}",
                            instruction.mnemonic
                        );
                    }
                    WidePart::Memory(Variable { selector, address })
                }
            });
        }
        let shift = match arg.parts.len() {
            2 => 16,
            _ => 8,
        };
        let mut total: i64 = 0;
        let mut literal = true;
        for (index, part) in parts.iter().enumerate() {
            match part {
                WidePart::Constant(value) => total |= i64::from(*value) << (shift * index),
                WidePart::Memory(_) => literal = false,
            }
        }
        let value = match literal {
            true => Value::Integer(total),
            false => Value::Name(usage.wide(&parts).ok_or_else(|| {
                anyhow!(
                    "L012: {} uses a selector without a bank",
                    instruction.mnemonic
                )
            })?),
        };
        return Ok((arg.name.to_string(), value));
    }
    let mut values = Vec::with_capacity(arg.parts.len());
    for part in arg.parts {
        let (name, value) = raise_arg(part, instruction, names, usage)?
            .ok_or_else(|| anyhow!("part `{}` of `{}` has no value", part.name, arg.name))?;
        values.push(match arg.kind {
            Kind::Record => argument(&name, value),
            _ => Argument {
                name: None,
                value,
                span: 0..0,
            },
        });
    }
    let value = match arg.kind {
        Kind::Record => Value::Record(values),
        Kind::Rgb8 => Value::Call {
            name: "rgb8".to_string(),
            arguments: values,
        },
        _ => Value::Tuple(values.into_iter().map(|argument| argument.value).collect()),
    };
    Ok((arg.name.to_string(), value))
}

/// Returns the width of a native field in bytes; 0 for an unknown field.
fn field_width(instruction: &Instruction, field: &str) -> u8 {
    instruction
        .fields()
        .iter()
        .find(|(name, _)| *name == field)
        .map_or(0, |(_, width)| *width)
}

/// Checks that a raw value and a selector fit a native field.
///
/// A byte field holds 0 to 255. A byte field that an argument reads takes
/// no 16-bit variable, because the game reads it as a byte; a destination
/// field holds an address.
fn check_fit(
    instruction: &Instruction,
    arg: &Arg,
    raw: u16,
    selector: u8,
    span: &Span,
) -> Result<(), Diagnostic> {
    if field_width(instruction, arg.field) != 1 {
        return Ok(());
    }
    if selector != 0
        && arg.kind != Kind::Destination
        && Variable::bank(selector).is_some_and(|(_, wide)| wide)
    {
        return Err(Diagnostic::error(
            Code::Kind,
            span.clone(),
            "this argument reads a byte; use a `u8` variable",
        ));
    }
    if raw > 0xff {
        return Err(Diagnostic::error(
            Code::Range,
            span.clone(),
            format!("{raw} does not fit a byte"),
        ));
    }
    Ok(())
}

/// Returns a command statement of a spec form.
fn raise_spec(
    spec: &Spec,
    instruction: &Instruction,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<Statement> {
    // A field that no argument reads must be 0, which the compiler writes.
    for ((field, _), value) in instruction.fields().iter().zip(&instruction.values) {
        let reads =
            |arg: &Arg| arg.field == *field || arg.bank.is_some_and(|(bank, _)| bank == *field);
        let covered = spec
            .args
            .iter()
            .any(|arg| reads(arg) || arg.parts.iter().any(reads))
            || spec.select.iter().any(|(selected, _)| selected == field);
        if spec.unread.contains(field) {
            if *value != 0 {
                usage.notes.insert(format!(
                    "`{}` bytes that the game does not read are written as 0",
                    spec.name
                ));
            }
            continue;
        }
        // Bit arguments read only their bits; the other bits must be 0.
        let bits = spec
            .args
            .iter()
            .filter(|arg| arg.field == *field)
            .map(|arg| match arg.kind {
                Kind::Bit(mask) | Kind::NotBit(mask) => mask,
                _ => 0xffff,
            })
            .fold(0, |all, mask| all | mask);
        // A field that only holds selectors must be 0 outside the nibbles that arguments read.
        let reads_value = spec
            .args
            .iter()
            .chain(spec.args.iter().flat_map(|arg| arg.parts.iter()))
            .any(|arg| arg.field == *field);
        let nibbles = spec
            .args
            .iter()
            .chain(spec.args.iter().flat_map(|arg| arg.parts.iter()))
            .filter_map(|arg| arg.bank)
            .filter(|(bank, _)| bank == field)
            .fold(0u16, |all, (_, side)| {
                all | match side {
                    Nibble::High => 0xf0,
                    Nibble::Low => 0x0f,
                }
            });
        if !reads_value && nibbles != 0 && *value & !nibbles != 0 && !spec.unread.contains(field) {
            bail!(
                "L016: {} with {field}={value:#x} has no source form",
                instruction.mnemonic
            );
        }
        if bits != 0 && *value & !bits != 0 {
            bail!(
                "L016: {} with {field}={value:#x} has no source form",
                instruction.mnemonic
            );
        }
        if !covered && *value != 0 {
            bail!(
                "L016: {} with {field}={value} has no source form",
                instruction.mnemonic
            );
        }
    }
    let mut arguments = Vec::new();
    for arg in spec.args {
        if let Some((name, value)) = raise_arg(arg, instruction, names, usage)? {
            arguments.push(argument(&name, value));
        }
    }
    for (name, value) in spec.fixed {
        let value = match value.parse::<i64>() {
            Ok(number) => Value::Integer(number),
            Err(_) => Value::Name(value.to_string()),
        };
        arguments.push(argument(name, value));
    }
    Ok(Statement::Command {
        name: spec.name.to_string(),
        arguments,
        span: 0..0,
    })
}

/// Returns a named argument.
fn argument(name: &str, value: Value) -> Argument {
    Argument {
        name: Some(name.to_string()),
        value,
        span: 0..0,
    }
}

/// Returns an operand of a variable-capable instruction field.
fn operand(
    instruction: &Instruction,
    field: &str,
    selector: u8,
    signed: bool,
    byte: bool,
    usage: &mut Usage,
) -> Result<Operand> {
    let value = instruction.value(field).unwrap_or(0);
    if selector == 0 {
        let wide = instruction
            .fields()
            .iter()
            .any(|(name, width)| *name == field && *width == 2);
        return Ok(Operand::Integer(match (wide, signed) {
            (true, true) => i64::from(value as i16),
            _ => i64::from(value),
        }));
    }
    let address = u8::try_from(value).map_err(|_| {
        anyhow!(
            "L012: {} reads memory at offset {value}",
            instruction.mnemonic
        )
    })?;
    let variable = Variable { selector, address };
    match byte {
        true => usage.byte(&variable),
        false => usage.variable(&variable, signed),
    }
    .map(Operand::Name)
    .ok_or_else(|| {
        anyhow!(
            "L012: {} uses bank selector {selector}",
            instruction.mnemonic
        )
    })
}

/// Returns the line of an instruction at code offset `pc`.
pub fn raise(
    pc: usize,
    instruction: &Instruction,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<Line> {
    let mnemonic = instruction.mnemonic;
    let value = |field: &str| instruction.value(field).unwrap_or(0);
    // A forward jump counts from its jump field; a backward jump from its opcode.
    let forward = |field: &str| -> usize {
        let width = instruction
            .fields()
            .iter()
            .find(|(name, _)| *name == field)
            .map_or(1, |(_, width)| usize::from(*width));
        pc + instruction.length - width + usize::from(value(field))
    };
    match mnemonic {
        "RET" => return Ok(Line::Return),
        "JMPF" | "JMPFL" => return Ok(Line::Jump(forward("distance"))),
        "JMPB" | "JMPBL" => {
            let target = pc
                .checked_sub(usize::from(value("distance")))
                .ok_or_else(|| anyhow!("L009: backward jump before the code at {pc:#x}"))?;
            return Ok(Line::Back(target));
        }
        "IFUB" | "IFUBL" | "IFSW" | "IFSWL" | "IFUW" | "IFUWL" => {
            let banks = value("banks");
            let signed = mnemonic.starts_with("IFSW");
            let byte = mnemonic.starts_with("IFUB");
            let comparison = value("comparison");
            let left = operand(
                instruction,
                "left",
                nibble(banks, Nibble::High),
                signed,
                byte,
                usage,
            )?;
            let condition = match comparison {
                0..=8 => Condition::Compare {
                    left,
                    op: COMPARE_OPS
                        .get(usize::from(comparison))
                        .map_or(CompareOp::Equal, |(op, _)| *op),
                    right: operand(
                        instruction,
                        "right",
                        nibble(banks, Nibble::Low),
                        signed,
                        byte,
                        usage,
                    )?,
                },
                9 | 10 => {
                    let bit = value("right");
                    let target = match (
                        nibble(banks, Nibble::High),
                        nibble(banks, Nibble::Low),
                        u8::try_from(bit),
                    ) {
                        (selector, 0, Ok(bit))
                            if selector != 0
                                && bit < 8
                                && !mnemonic.starts_with("IFS")
                                && !mnemonic.starts_with("IFUW") =>
                        {
                            let address = u8::try_from(value("left"))
                                .map_err(|_| anyhow!("L012: bit test address"))?;
                            let flag = usage
                                .flag(&Variable { selector, address }, bit)
                                .ok_or_else(|| anyhow!("L012: bit test of a 16-bit variable"))?;
                            BitRef::Flag(flag)
                        }
                        (selector, low, _) if selector != 0 && low != 0 && byte => {
                            // The bit number comes from a variable: `name[variable]`.
                            let Operand::Name(name) = left else {
                                bail!("L016: bit test at {pc:#x} has no source form");
                            };
                            BitRef::Index {
                                name,
                                bit: operand(instruction, "right", low, false, true, usage)?,
                            }
                        }
                        _ => bail!("L016: bit test at {pc:#x} has no source form"),
                    };
                    Condition::Bit {
                        negated: comparison == 10,
                        target,
                    }
                }
                other => bail!("L016: comparison {other} at {pc:#x} has no source form"),
            };
            return Ok(Line::Branch {
                condition,
                target: forward("jump"),
            });
        }
        "IFKEY" | "IFKEYON" | "IFKEYOFF" => {
            let mask = value("keys");
            let mut buttons = Vec::new();
            let mut covered = 0u16;
            if mask == 0xffff {
                buttons.push(ANY_BUTTON.to_string());
                covered = mask;
            }
            for (name, bit) in BUTTONS {
                if mask != 0xffff && mask & bit != 0 {
                    buttons.push(name.to_string());
                    covered |= bit;
                }
            }
            if covered != mask || buttons.is_empty() {
                bail!("L016: button mask {mask:#06x} at {pc:#x} has no source form");
            }
            let mode = match mnemonic {
                "IFKEY" => KeyMode::Held,
                "IFKEYON" => KeyMode::Pressed,
                _ => KeyMode::Released,
            };
            return Ok(Line::Branch {
                condition: Condition::Key { buttons, mode },
                target: forward("jump"),
            });
        }
        "IFPRTYQ" | "IFMEMBQ" => {
            let character = character_name(value("character"))
                .ok_or_else(|| anyhow!("L016: character {} at {pc:#x}", value("character")))?
                .to_string();
            let condition = match mnemonic {
                "IFPRTYQ" => Condition::Party(character),
                _ => Condition::Roster(character),
            };
            return Ok(Line::Branch {
                condition,
                target: forward("jump"),
            });
        }
        _ => {}
    }
    Ok(Line::Statement(raise_statement(instruction, names, usage)?))
}

/// Returns the statement of an instruction that is not a jump.
fn raise_statement(
    instruction: &Instruction,
    names: &RaiseNames,
    usage: &mut Usage,
) -> Result<Statement> {
    let mnemonic = instruction.mnemonic;
    let value = |field: &str| instruction.value(field).unwrap_or(0);
    let entry_name = |entity: usize, slot: usize| {
        names
            .entries
            .get(entity)
            .and_then(|entries| entries.get(slot))
            .cloned()
            .unwrap_or_else(|| format!("slot{slot}"))
    };
    match mnemonic {
        "REQ" | "REQSW" | "REQEW" | "PREQ" | "PRQSW" | "PRQEW" => {
            let priority = value("priority");
            let slot = usize::from(priority & 0x1f);
            let kind = match mnemonic {
                "REQ" | "PREQ" => RequestKind::Request,
                "REQSW" | "PRQSW" => RequestKind::Start,
                _ => RequestKind::Call,
            };
            let (target, entry) = match mnemonic.starts_with('P') {
                true => (format!("party[{}]", value("party")), format!("slot{slot}")),
                false => {
                    let entity = usize::from(value("entity"));
                    let name = names.entities.get(entity).cloned().ok_or_else(|| {
                        anyhow!("L006: request to entity {entity}, which the field does not have")
                    })?;
                    (name, entry_name(entity, slot))
                }
            };
            return Ok(Statement::Request {
                kind,
                target,
                entry,
                priority: i64::from(priority >> 5),
                span: 0..0,
            });
        }
        "RETTO" => {
            let priority = value("priority");
            let entry = entry_name(names.entity, usize::from(priority & 0x1f));
            return Ok(Statement::Command {
                name: "script.replace".to_string(),
                arguments: vec![
                    argument("entry", Value::Name(entry)),
                    argument("priority", Value::Integer(i64::from(priority >> 5))),
                ],
                span: 0..0,
            });
        }
        "BITON" | "BITOFF" => {
            let banks = value("banks");
            let (selector, bit) = (nibble(banks, Nibble::High), value("bit"));
            if selector == 0 {
                bail!("L016: {mnemonic} on a literal has no source form");
            }
            let address =
                u8::try_from(value("address")).map_err(|_| anyhow!("L012: bit address"))?;
            let low = nibble(banks, Nibble::Low);
            if low != 0 {
                // The bit number comes from a variable: `name[variable]`.
                let name = usage
                    .byte(&Variable { selector, address })
                    .ok_or_else(|| anyhow!("L012: {mnemonic} uses bank selector {selector}"))?;
                return Ok(Statement::Bit {
                    set: mnemonic == "BITON",
                    target: BitRef::Index {
                        name,
                        bit: operand(instruction, "bit", low, false, true, usage)?,
                    },
                    span: 0..0,
                });
            }
            if bit > 7 {
                bail!("L016: {mnemonic} with bit {bit} has no source form");
            }
            let flag = usage
                .flag(&Variable { selector, address }, bit as u8)
                .ok_or_else(|| {
                    anyhow!("L016: {mnemonic} on a 16-bit variable has no source form")
                })?;
            return Ok(Statement::Bit {
                set: mnemonic == "BITON",
                target: BitRef::Flag(flag),
                span: 0..0,
            });
        }
        _ => {}
    }
    if let Some((op, overflow, signed)) = assignment(mnemonic) {
        let banks = value("banks");
        let target = match operand(
            instruction,
            "address",
            nibble(banks, Nibble::High),
            signed,
            !signed,
            usage,
        )? {
            Operand::Name(name) => name,
            Operand::Integer(_) => {
                bail!("L016: {mnemonic} with a literal destination has no source form")
            }
        };
        let value = operand(
            instruction,
            "value",
            nibble(banks, Nibble::Low),
            signed,
            !signed,
            usage,
        )?;
        return Ok(Statement::Assign {
            target,
            op,
            value,
            overflow,
            span: 0..0,
        });
    }
    if let Some((increment, overflow, signed)) = step(mnemonic) {
        let target = match operand(
            instruction,
            "address",
            (value("bank") & 0xf) as u8,
            signed,
            !signed,
            usage,
        )? {
            Operand::Name(name) => name,
            Operand::Integer(_) => {
                bail!("L016: {mnemonic} with a literal destination has no source form")
            }
        };
        return Ok(Statement::Step {
            target,
            increment,
            overflow,
            span: 0..0,
        });
    }
    if mnemonic == "KAWAI" {
        return kawai::raise(instruction, usage);
    }
    let selected = commands::by_mnemonic(mnemonic).find(|spec| {
        spec.select
            .iter()
            .all(|(field, value)| instruction.value(field) == Some(*value))
            && spec.within.iter().all(|(field, low, high)| {
                instruction
                    .value(field)
                    .is_some_and(|value| (*low..=*high).contains(&value))
            })
    });
    if let Some(spec) = selected {
        if spec.name == "nop" {
            return Ok(Statement::Nop);
        }
        return raise_spec(spec, instruction, names, usage);
    }
    bail!("L016: {mnemonic} with these operands has no source form")
}

/// Lists the assignment mnemonics: operator, overflow mode, and whether the target is a signed word.
const ASSIGNMENTS: [(&str, AssignOp, Option<Overflow>, bool); 19] = [
    ("SETBYTE", AssignOp::Set, None, false),
    ("SETWORD", AssignOp::Set, None, true),
    ("PLUS", AssignOp::Add, Some(Overflow::Wrap), false),
    ("PLUS2", AssignOp::Add, Some(Overflow::Wrap), true),
    ("PLUS!", AssignOp::Add, Some(Overflow::Clamp), false),
    ("PLUS2!", AssignOp::Add, Some(Overflow::ClampHigh), true),
    ("MINUS", AssignOp::Subtract, Some(Overflow::Wrap), false),
    ("MINUS2", AssignOp::Subtract, Some(Overflow::Wrap), true),
    ("MINUS!", AssignOp::Subtract, Some(Overflow::Clamp), false),
    ("MUL", AssignOp::Multiply, None, false),
    ("MUL2", AssignOp::Multiply, None, true),
    ("DIV", AssignOp::Divide, None, false),
    ("DIV2", AssignOp::Divide, None, true),
    ("MOD", AssignOp::Modulo, None, false),
    ("MOD2", AssignOp::Modulo, None, true),
    ("AND", AssignOp::And, None, false),
    ("AND2", AssignOp::And, None, true),
    ("OR", AssignOp::Or, None, false),
    ("OR2", AssignOp::Or, None, true),
];

/// Returns the operator, overflow mode, and word flag of an assignment mnemonic.
fn assignment(mnemonic: &str) -> Option<(AssignOp, Option<Overflow>, bool)> {
    if mnemonic == "XOR" {
        return Some((AssignOp::Xor, None, false));
    }
    ASSIGNMENTS
        .iter()
        .find(|(known, _, _, _)| *known == mnemonic)
        .map(|(_, op, overflow, wide)| (*op, *overflow, *wide))
}

/// Lists the step mnemonics: increment, overflow mode, and whether the target is a signed word.
const STEPS: [(&str, bool, Overflow, bool); 7] = [
    ("INC", true, Overflow::Wrap, false),
    ("INC2", true, Overflow::Wrap, true),
    ("INC!", true, Overflow::Clamp, false),
    ("INC2!", true, Overflow::ClampHigh, true),
    ("DEC", false, Overflow::Wrap, false),
    ("DEC2", false, Overflow::Wrap, true),
    ("DEC!", false, Overflow::Clamp, false),
];

/// Returns the increment flag, overflow mode, and word flag of a step mnemonic.
fn step(mnemonic: &str) -> Option<(bool, Overflow, bool)> {
    STEPS
        .iter()
        .find(|(known, _, _, _)| *known == mnemonic)
        .map(|(_, increment, overflow, wide)| (*increment, *overflow, *wide))
}

/// Holds the names that the compiler resolves.
pub struct LowerNames<'a> {
    /// Entity numbers by name.
    pub entities: &'a HashMap<String, usize>,
    /// Model numbers by name.
    pub models: &'a HashMap<String, usize>,
    /// Text numbers by name.
    pub texts: &'a HashMap<String, usize>,
    /// Music slot numbers by name.
    pub music: &'a HashMap<String, usize>,
    /// Entry slots by entry name, for each entity.
    pub entries: &'a [HashMap<String, usize>],
    /// Memory names of the field.
    pub memory: &'a MemoryNames,
    /// Saved memory names of the catalog.
    pub catalog: &'a SavedNames,
    /// Number of the entity whose code is lowered.
    pub entity: usize,
}

/// Returns an `L006` diagnostic.
fn unknown(span: &Span, what: &str, name: &str) -> Diagnostic {
    Diagnostic::error(Code::Name, span.clone(), format!("unknown {what} `{name}`"))
}

/// Returns the slot of an entry name: a trigger name, `slotN`, or a name of the entity.
fn slot_of(entries: Option<&HashMap<String, usize>>, entry: &str) -> Option<usize> {
    if let Some(slot) = entries.and_then(|entries| entries.get(entry)) {
        return Some(*slot);
    }
    let trigger = ["main", "talk", "contact", "cross", "near", "enter", "leave"];
    if let Some(slot) = trigger.iter().position(|name| *name == entry) {
        return Some(slot);
    }
    entry
        .strip_prefix("slot")
        .and_then(|digits| digits.parse::<usize>().ok())
        .filter(|slot| (1..32).contains(slot))
}

/// Returns the variable of an operand name, with its width.
fn variable_of(names: &LowerNames, name: &str) -> Option<(Variable, bool)> {
    match names.memory.resolve(name, names.catalog)? {
        Symbol::Variable { variable, signed } => Some((variable, signed)),
        _ => None,
    }
}

/// Returns the variable of a bit, and the raw value and selector of its bit number.
fn bit_target(
    names: &LowerNames,
    target: &BitRef,
    span: &Span,
) -> Result<(Variable, u16, u8), Diagnostic> {
    match target {
        BitRef::Flag(name) => match names.memory.resolve(name, names.catalog) {
            Some(Symbol::Flag { variable, bit }) => Ok((variable, u16::from(bit), 0)),
            _ => Err(unknown(span, "flag", name)),
        },
        BitRef::Index { name, bit } => {
            let (variable, _) =
                variable_of(names, name).ok_or_else(|| unknown(span, "variable", name))?;
            let (bit, selector) = operand_value(names, bit, span)?;
            if selector == 0 && bit > 7 {
                return Err(Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    "a bit is 0 to 7",
                ));
            }
            Ok((variable, bit, selector))
        }
    }
}

/// Returns the raw value and selector of an operand.
fn operand_value(
    names: &LowerNames,
    operand: &Operand,
    span: &Span,
) -> Result<(u16, u8), Diagnostic> {
    match operand {
        Operand::Integer(value) => match u16::try_from(*value)
            .ok()
            .or_else(|| i16::try_from(*value).ok().map(|value| value as u16))
        {
            Some(raw) => Ok((raw, 0)),
            None => Err(Diagnostic::error(
                Code::Range,
                span.clone(),
                format!("{value} does not fit 16 bits"),
            )),
        },
        Operand::Name(name) => match names.memory.resolve(name, names.catalog) {
            Some(Symbol::Variable { variable, .. }) => {
                Ok((u16::from(variable.address), variable.selector))
            }
            Some(Symbol::Constant(value)) => operand_value(names, &Operand::Integer(value), span),
            Some(_) => Err(Diagnostic::error(
                Code::Kind,
                span.clone(),
                format!("`{name}` is not a value"),
            )),
            None => Err(unknown(span, "name", name)),
        },
    }
}

/// Returns an instruction with zero operands for a mnemonic.
fn blank(mnemonic: &str) -> Option<Instruction> {
    let (opcode, sub, row) = match OPCODES.iter().find(|row| row.mnemonic == mnemonic) {
        Some(row) => (row.byte, None, row),
        None => {
            let row = SPECIALS.iter().find(|row| row.mnemonic == mnemonic)?;
            (0x0F, Some(row.byte), row)
        }
    };
    Some(Instruction {
        opcode,
        sub,
        mnemonic: row.mnemonic,
        values: vec![0; row.fields.len()],
        payload: Vec::new(),
        length: 0,
    })
}

/// Sets a field of an instruction.
fn set(instruction: &mut Instruction, field: &str, value: u16) {
    if let Some(index) = instruction
        .fields()
        .iter()
        .position(|(name, _)| *name == field)
    {
        if let Some(slot) = instruction.values.get_mut(index) {
            *slot = value;
        }
    }
}

/// Sets a nibble of a selector field.
fn set_nibble(instruction: &mut Instruction, field: &str, part: Nibble, selector: u8) {
    let current = instruction.value(field).unwrap_or(0);
    let value = match part {
        Nibble::High => (current & 0x0f) | (u16::from(selector) << 4),
        Nibble::Low => (current & 0xf0) | u16::from(selector),
    };
    set(instruction, field, value);
}

/// Returns the instruction of a statement that is not a jump.
pub fn lower(statement: &Statement, names: &LowerNames) -> Result<Instruction, Vec<Diagnostic>> {
    let single = |diagnostic: Diagnostic| vec![diagnostic];
    match statement {
        Statement::Nop => blank("NOP").ok_or_else(Vec::new),
        Statement::Request {
            kind,
            target,
            entry,
            priority,
            span,
        } => {
            let party = target
                .strip_prefix("party[")
                .and_then(|rest| rest.strip_suffix(']'));
            let mnemonic = match (kind, party.is_some()) {
                (RequestKind::Request, false) => "REQ",
                (RequestKind::Start, false) => "REQSW",
                (RequestKind::Call, false) => "REQEW",
                (RequestKind::Request, true) => "PREQ",
                (RequestKind::Start, true) => "PRQSW",
                (RequestKind::Call, true) => "PRQEW",
            };
            let mut instruction = blank(mnemonic).ok_or_else(Vec::new)?;
            let slot = match party {
                Some(slot) => {
                    let slot = slot
                        .parse::<u16>()
                        .ok()
                        .filter(|slot| *slot < 3)
                        .ok_or_else(|| {
                            single(Diagnostic::error(
                                Code::Range,
                                span.clone(),
                                "a party slot is 0 to 2",
                            ))
                        })?;
                    set(&mut instruction, "party", slot);
                    slot_of(None, entry)
                }
                None => {
                    // `entityN` names the entity with index N, also one
                    // whose name is not an identifier.
                    let entity = names
                        .entities
                        .get(target)
                        .copied()
                        .or_else(|| {
                            target
                                .strip_prefix("entity")
                                .and_then(|digits| digits.parse::<usize>().ok())
                                .filter(|index| names.entities.values().any(|known| known == index))
                        })
                        .ok_or_else(|| single(unknown(span, "entity", target)))?;
                    set(&mut instruction, "entity", entity as u16);
                    slot_of(names.entries.get(entity), entry)
                }
            }
            .ok_or_else(|| single(unknown(span, "entry", entry)))?;
            if !(0..8).contains(priority) {
                return Err(single(Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    "a priority is 0 to 7",
                )));
            }
            set(
                &mut instruction,
                "priority",
                ((*priority as u16) << 5) | slot as u16,
            );
            Ok(instruction)
        }
        Statement::Bit {
            set: on,
            target,
            span,
        } => {
            let mut instruction =
                blank(if *on { "BITON" } else { "BITOFF" }).ok_or_else(Vec::new)?;
            let (variable, bit, selector) = bit_target(names, target, span).map_err(single)?;
            set(
                &mut instruction,
                "banks",
                (u16::from(variable.selector) << 4) | u16::from(selector),
            );
            set(&mut instruction, "address", u16::from(variable.address));
            set(&mut instruction, "bit", bit);
            Ok(instruction)
        }
        Statement::Assign {
            target,
            op,
            value,
            overflow,
            span,
        } => {
            let (variable, _) = variable_of(names, target)
                .ok_or_else(|| single(unknown(span, "variable", target)))?;
            let wide = Variable::bank(variable.selector).is_some_and(|(_, wide)| wide);
            let mnemonic = if *op == AssignOp::Xor && !wide {
                Some("XOR")
            } else {
                ASSIGNMENTS
                    .iter()
                    .find(|(_, known, mode, word)| known == op && mode == overflow && *word == wide)
                    .map(|(mnemonic, _, _, _)| *mnemonic)
            }
            .ok_or_else(|| {
                single(Diagnostic::error(
                    Code::Represent,
                    span.clone(),
                    "this operator and overflow mode do not exist for this variable width",
                ))
            })?;
            let mut instruction = blank(mnemonic).ok_or_else(Vec::new)?;
            let (raw, selector) = operand_value(names, value, span).map_err(single)?;
            set(
                &mut instruction,
                "banks",
                (u16::from(variable.selector) << 4) | u16::from(selector),
            );
            set(&mut instruction, "address", u16::from(variable.address));
            set(&mut instruction, "value", raw);
            Ok(instruction)
        }
        Statement::Step {
            target,
            increment,
            overflow,
            span,
        } => {
            let (variable, _) = variable_of(names, target)
                .ok_or_else(|| single(unknown(span, "variable", target)))?;
            let wide = Variable::bank(variable.selector).is_some_and(|(_, wide)| wide);
            let mnemonic = STEPS
                .iter()
                .find(|(_, inc, mode, word)| inc == increment && mode == overflow && *word == wide)
                .map(|(mnemonic, _, _, _)| *mnemonic)
                .ok_or_else(|| {
                    single(Diagnostic::error(
                        Code::Represent,
                        span.clone(),
                        "this step and overflow mode do not exist for this variable width",
                    ))
                })?;
            let mut instruction = blank(mnemonic).ok_or_else(Vec::new)?;
            set(&mut instruction, "bank", u16::from(variable.selector));
            set(&mut instruction, "address", u16::from(variable.address));
            Ok(instruction)
        }
        Statement::LoopTo { span, .. } => Err(single(Diagnostic::error(
            Code::Branch,
            span.clone(),
            "`loop @L` is a jump; the entity assembler places it",
        ))),
        Statement::Command {
            name,
            arguments,
            span,
        } => lower_command(name, arguments, span, names),
    }
}

/// Returns the instruction of a command.
fn lower_command(
    name: &str,
    arguments: &[Argument],
    span: &Span,
    names: &LowerNames,
) -> Result<Instruction, Vec<Diagnostic>> {
    let single = |diagnostic: Diagnostic| vec![diagnostic];
    let mut given: HashMap<&str, &Argument> = HashMap::new();
    for argument in arguments {
        let Some(argument_name) = &argument.name else {
            return Err(single(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("arguments of `{name}` must be named"),
            )));
        };
        if given.insert(argument_name.as_str(), argument).is_some() {
            return Err(single(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("argument `{argument_name}` is given twice"),
            )));
        }
    }
    if let Some(result) = kawai::lower(name, &given, span) {
        return result;
    }
    if name == "script.replace" {
        let entry = match given.get("entry").map(|argument| &argument.value) {
            Some(Value::Name(entry)) => entry.clone(),
            _ => {
                return Err(single(Diagnostic::error(
                    Code::Argument,
                    span.clone(),
                    "`script.replace` needs `entry`",
                )))
            }
        };
        let priority = match given.get("priority").map(|argument| &argument.value) {
            Some(Value::Integer(priority)) if (0..8).contains(priority) => *priority as u16,
            _ => {
                return Err(single(Diagnostic::error(
                    Code::Argument,
                    span.clone(),
                    "`script.replace` needs `priority` 0 to 7",
                )))
            }
        };
        let slot = slot_of(names.entries.get(names.entity), &entry)
            .ok_or_else(|| single(unknown(span, "entry", &entry)))?;
        let mut instruction = blank("RETTO").ok_or_else(Vec::new)?;
        set(&mut instruction, "priority", (priority << 5) | slot as u16);
        return Ok(instruction);
    }
    // The form whose fixed arguments all match and whose arguments cover the rest.
    let spec = commands::by_name(name)
        .filter(|spec| {
            spec.fixed.iter().all(|(fixed, value)| {
                given
                    .get(fixed)
                    .is_some_and(|argument| value_matches(&argument.value, value))
            }) && spec.args.iter().all(|arg| {
                arg.default.is_some()
                    || given.contains_key(arg.name)
                    || matches!(arg.kind, Kind::Angle(twin) if given.contains_key(twin))
            }) && given.keys().all(|given_name| {
                spec.fixed.iter().any(|(fixed, _)| fixed == given_name)
                    || spec.args.iter().any(|arg| {
                        arg.name == *given_name
                            || matches!(arg.kind, Kind::Angle(twin) if twin == *given_name)
                    })
            })
        })
        .collect::<Vec<_>>();
    // Forms with more fixed arguments first; then the first form, in table
    // order, that takes the values, such as a literal form before its
    // variable form.
    let mut candidates = spec;
    candidates.sort_by_key(|spec| Reverse(spec.fixed.len()));
    let mut first_error = None;
    for spec in candidates {
        match lower_spec(spec, name, &given, span, names) {
            Ok(instruction) => return Ok(instruction),
            Err(diagnostics) => {
                first_error.get_or_insert(diagnostics);
            }
        }
    }
    if let Some(found) = first_error {
        return Err(found);
    }
    // A fixed argument with a value that no form takes names the accepted values.
    for (key, argument) in &given {
        let mut accepted: Vec<&str> = commands::by_name(name)
            .flat_map(|spec| spec.fixed.iter())
            .filter(|(fixed, _)| fixed == key)
            .map(|(_, value)| *value)
            .collect();
        accepted.dedup();
        if !accepted.is_empty()
            && !accepted
                .iter()
                .any(|value| value_matches(&argument.value, value))
        {
            return Err(single(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("`{key}` of `{name}` is {}", accepted.join(", ")),
            )));
        }
    }
    Err(single(Diagnostic::error(
        Code::Argument,
        span.clone(),
        match commands::by_name(name).next() {
            Some(_) => format!("`{name}` has no form with these arguments"),
            None => format!("unknown command `{name}`"),
        },
    )))
}

/// Returns the instruction of a command form.
fn lower_spec(
    spec: &Spec,
    name: &str,
    given: &HashMap<&str, &Argument>,
    span: &Span,
    names: &LowerNames,
) -> Result<Instruction, Vec<Diagnostic>> {
    let mut instruction = blank(spec.mnemonic).ok_or_else(Vec::new)?;
    for (field, value) in spec.select {
        set(&mut instruction, field, *value);
    }
    let mut diagnostics = Vec::new();
    for arg in spec.args {
        if !arg.parts.is_empty() {
            match given.get(arg.name) {
                Some(argument) => {
                    if let Err(mut found) =
                        lower_group(arg, &argument.value, names, span, &mut instruction)
                    {
                        diagnostics.append(&mut found);
                    }
                }
                None => diagnostics.push(Diagnostic::error(
                    Code::Argument,
                    span.clone(),
                    format!("`{name}` needs the argument `{}`", arg.name),
                )),
            }
            continue;
        }
        if let Kind::Bit(mask) | Kind::NotBit(mask) = arg.kind {
            let truth = match (
                given.get(arg.name).map(|argument| &argument.value),
                arg.default,
            ) {
                (Some(Value::Name(word)), _) if word == "true" => true,
                (Some(Value::Name(word)), _) if word == "false" => false,
                (None, Some(default)) => default == 1,
                (None, None) => {
                    diagnostics.push(Diagnostic::error(
                        Code::Argument,
                        span.clone(),
                        format!("`{name}` needs the argument `{}`", arg.name),
                    ));
                    continue;
                }
                (Some(_), _) => {
                    diagnostics.push(Diagnostic::error(
                        Code::Kind,
                        span.clone(),
                        format!("`{}` is `true` or `false`", arg.name),
                    ));
                    continue;
                }
            };
            if truth != matches!(arg.kind, Kind::NotBit(_)) {
                let current = instruction.value(arg.field).unwrap_or(0);
                set(&mut instruction, arg.field, current | mask);
            }
            continue;
        }
        let twin = match arg.kind {
            Kind::Angle(twin) => given.get(twin).copied(),
            _ => None,
        };
        let (value, from_twin) = match (given.get(arg.name), twin) {
            (Some(argument), _) => (Some(&argument.value), false),
            (None, Some(argument)) => (Some(&argument.value), true),
            (None, None) => (None, false),
        };
        let Some(value) = value else {
            match arg.default {
                Some(default) => set(&mut instruction, arg.field, default),
                None => diagnostics.push(Diagnostic::error(
                    Code::Argument,
                    span.clone(),
                    format!("`{name}` needs the argument `{}`", arg.name),
                )),
            }
            continue;
        };
        match lower_arg(arg, value, from_twin, names, span) {
            Ok((raw, selector)) => {
                if let Err(diagnostic) = check_fit(&instruction, arg, raw, selector, span) {
                    diagnostics.push(diagnostic);
                    continue;
                }
                set(&mut instruction, arg.field, raw);
                if selector != 0 {
                    match arg.bank {
                        Some((field, part)) => set_nibble(&mut instruction, field, part, selector),
                        None => diagnostics.push(Diagnostic::error(
                            Code::Kind,
                            span.clone(),
                            format!("argument `{}` of `{name}` takes no variable", arg.name),
                        )),
                    }
                }
            }
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    for (field, low, high) in spec.within {
        let value = instruction.value(field).unwrap_or(0);
        if !(*low..=*high).contains(&value) {
            diagnostics.push(Diagnostic::error(
                Code::Range,
                span.clone(),
                format!("`{name}` takes {low} to {high} here, not {value}"),
            ));
        }
    }
    match diagnostics.is_empty() {
        true => Ok(instruction),
        false => Err(diagnostics),
    }
}

/// Writes the native fields of a composite argument.
fn lower_group(
    arg: &Arg,
    value: &Value,
    names: &LowerNames,
    span: &Span,
    instruction: &mut Instruction,
) -> Result<(), Vec<Diagnostic>> {
    let error = |message: String| vec![Diagnostic::error(Code::Kind, span.clone(), message)];
    // Writes a part and the selector of its bank nibble.
    let mut write = |part: &Arg, raw: u16, selector: u8| -> Result<(), Vec<Diagnostic>> {
        check_fit(instruction, part, raw, selector, span).map_err(|found| vec![found])?;
        set(instruction, part.field, raw);
        match (selector, part.bank) {
            (0, _) => Ok(()),
            (selector, Some((field, side))) => {
                set_nibble(instruction, field, side, selector);
                Ok(())
            }
            (_, None) => Err(error(format!(
                "part `{}` of `{}` takes no variable",
                part.name, arg.name
            ))),
        }
    };
    if arg.kind == Kind::Wide {
        let (shift, mask, limit) = match arg.parts.len() {
            2 => (16, 0xffff, 0xffff_ffff),
            _ => (8, 0xff, 0x00ff_ffff),
        };
        let number = match value {
            Value::Integer(number) => Some(*number),
            Value::Name(name) => match names.memory.resolve(name, names.catalog) {
                Some(Symbol::Constant(constant)) => Some(constant),
                Some(Symbol::Wide(parts)) if parts.len() == arg.parts.len() => {
                    for (part, wide) in arg.parts.iter().zip(&parts) {
                        match wide {
                            WidePart::Memory(variable) => {
                                write(part, u16::from(variable.address), variable.selector)?
                            }
                            WidePart::Constant(value) => write(part, *value, 0)?,
                        }
                    }
                    return Ok(());
                }
                Some(Symbol::Wide(_)) => {
                    return Err(error(format!(
                        "`{name}` has another width than `{}`",
                        arg.name
                    )))
                }
                _ => return Err(vec![unknown(span, "wide variable", name)]),
            },
            _ => None,
        };
        let Some(number) = number.filter(|number| (0..=limit).contains(number)) else {
            return Err(vec![Diagnostic::error(
                Code::Range,
                span.clone(),
                format!("`{}` is 0 to {limit}", arg.name),
            )]);
        };
        for (index, part) in arg.parts.iter().enumerate() {
            write(part, ((number >> (shift * index)) & mask) as u16, 0)?;
        }
        return Ok(());
    }
    let items: Vec<(Option<&str>, &Value)> = match (arg.kind, value) {
        (Kind::Tuple, Value::Tuple(items)) => items.iter().map(|item| (None, item)).collect(),
        (Kind::Rgb8, Value::Call { name, arguments }) if name == "rgb8" => arguments
            .iter()
            .map(|argument| (argument.name.as_deref(), &argument.value))
            .collect(),
        (Kind::Record, Value::Record(arguments)) => arguments
            .iter()
            .map(|argument| (argument.name.as_deref(), &argument.value))
            .collect(),
        (Kind::Rgb8, _) => return Err(error(format!("`{}` is a color `rgb8(r, g, b)`", arg.name))),
        (Kind::Record, _) => {
            return Err(error(format!(
                "`{}` is a record `(name=value, ...)`",
                arg.name
            )))
        }
        _ => return Err(error(format!("`{}` is a tuple `(a, b, ...)`", arg.name))),
    };
    let mut diagnostics = Vec::new();
    if arg.kind == Kind::Record {
        for (key, _) in &items {
            let known = arg.parts.iter().any(|part| {
                Some(part.name) == *key
                    || matches!(part.kind, Kind::Angle(twin) if Some(twin) == *key)
            });
            if !known {
                diagnostics.push(Diagnostic::error(
                    Code::Argument,
                    span.clone(),
                    format!("`{}` has no part `{}`", arg.name, key.unwrap_or("")),
                ));
            }
        }
    } else if items.len() != arg.parts.len() || items.iter().any(|(key, _)| key.is_some()) {
        return Err(error(format!(
            "`{}` has {} positional parts",
            arg.name,
            arg.parts.len()
        )));
    }
    for (index, part) in arg.parts.iter().enumerate() {
        let (item, from_twin) = match arg.kind {
            Kind::Record => {
                let twin = match part.kind {
                    Kind::Angle(twin) => Some(twin),
                    _ => None,
                };
                match items.iter().find(|(key, _)| *key == Some(part.name)) {
                    Some((_, item)) => (Some(*item), false),
                    None => (
                        items
                            .iter()
                            .find(|(key, _)| twin.is_some() && *key == twin)
                            .map(|(_, item)| *item),
                        true,
                    ),
                }
            }
            _ => (items.get(index).map(|(_, item)| *item), false),
        };
        let Some(item) = item else {
            diagnostics.push(Diagnostic::error(
                Code::Argument,
                span.clone(),
                format!("`{}` needs the part `{}`", arg.name, part.name),
            ));
            continue;
        };
        match lower_arg(part, item, from_twin, names, span) {
            Ok((raw, selector)) => {
                if let Err(mut found) = write(part, raw, selector) {
                    diagnostics.append(&mut found);
                }
            }
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(()),
        false => Err(diagnostics),
    }
}

/// Returns whether a source value equals the text of a fixed argument.
fn value_matches(value: &Value, text: &str) -> bool {
    match value {
        Value::Name(name) => name == text,
        Value::Integer(number) => text.parse::<i64>() == Ok(*number),
        _ => false,
    }
}

/// Returns the raw value and selector of an argument value.
fn lower_arg(
    arg: &Arg,
    value: &Value,
    from_twin: bool,
    names: &LowerNames,
    span: &Span,
) -> Result<(u16, u8), Diagnostic> {
    let error = |message: String| Diagnostic::error(Code::Kind, span.clone(), message);
    let integer = |number: i64| -> Result<u16, Diagnostic> {
        u16::try_from(number)
            .ok()
            .or_else(|| i16::try_from(number).ok().map(|value| value as u16))
            .ok_or_else(|| {
                Diagnostic::error(
                    Code::Range,
                    span.clone(),
                    format!("{number} does not fit 16 bits"),
                )
            })
    };
    if let Value::Name(name) = value {
        if arg.bank.is_some() || arg.kind == Kind::Destination {
            if let Some((variable, _)) = variable_of(names, name) {
                return Ok((u16::from(variable.address), variable.selector));
            }
        }
        match names.memory.resolve(name, names.catalog) {
            Some(Symbol::Constant(constant)) => return Ok((integer(constant)?, 0)),
            Some(Symbol::Window(window)) => return Ok((u16::from(window), 0)),
            _ => {}
        }
    }
    if let Value::Integer(number) = value {
        return match (arg.kind, from_twin) {
            (Kind::Angle(_), false) => {
                let steps = number * 256;
                match steps % 360 == 0 && (0..256).contains(&(steps / 360)) {
                    true => Ok(((steps / 360) as u16, 0)),
                    false => Err(Diagnostic::error(
                        Code::Represent,
                        span.clone(),
                        format!("{number} degrees is not a multiple of 1.40625"),
                    )),
                }
            }
            _ => Ok((integer(*number)?, 0)),
        };
    }
    let raw = match (arg.kind, value) {
        (Kind::Bool, Value::Name(name)) if name == "true" => 1,
        (Kind::Bool, Value::Name(name)) if name == "false" => 0,
        (Kind::Inverted, Value::Name(name)) if name == "true" => 0,
        (Kind::Inverted, Value::Name(name)) if name == "false" => 1,
        (Kind::Choice(choices), Value::Name(name)) => choices
            .iter()
            .find(|(choice, _)| choice == name)
            .map(|(_, raw)| *raw)
            .ok_or_else(|| error(format!("`{name}` is not a choice of `{}`", arg.name)))?,
        (Kind::Entity, Value::Name(name)) => *names
            .entities
            .get(name)
            .ok_or_else(|| unknown(span, "entity", name))?
            as u16,
        (Kind::Text, Value::Name(name)) => *names
            .texts
            .get(name)
            .ok_or_else(|| unknown(span, "text", name))?
            as u16,
        (Kind::Model, Value::Name(name)) => *names
            .models
            .get(name)
            .ok_or_else(|| unknown(span, "model", name))?
            as u16,
        (Kind::Clip, Value::Name(name)) => name
            .rsplit(['.'])
            .next()
            .and_then(|clip| clip.strip_prefix("anim_"))
            .and_then(|digits| digits.parse::<u16>().ok())
            .ok_or_else(|| unknown(span, "clip", name))?,
        (Kind::Track, Value::Name(name)) => *names
            .music
            .get(name)
            .ok_or_else(|| unknown(span, "music slot", name))?
            as u16,
        (Kind::Character, Value::Name(name)) if name == "empty" => 0xff,
        (Kind::Character, Value::Name(name)) => CHARACTERS
            .iter()
            .position(|character| character == name)
            .ok_or_else(|| unknown(span, "character", name))?
            as u16,
        (Kind::Generated(prefix), Value::Name(name)) => name
            .strip_prefix(prefix)
            .and_then(|digits| digits.parse::<u16>().ok())
            .ok_or_else(|| unknown(span, prefix, name))?,
        (_, Value::Name(name)) => return Err(unknown(span, "name", name)),
        _ => {
            return Err(error(format!(
                "argument `{}` has a value of the wrong kind",
                arg.name
            )))
        }
    };
    Ok((raw, 0))
}

/// Returns the instruction of a condition with a jump distance of 0, and the jump field name.
pub fn lower_condition(
    condition: &Condition,
    names: &LowerNames,
    span: &Span,
    long: bool,
) -> Result<Instruction, Vec<Diagnostic>> {
    let single = |diagnostic: Diagnostic| vec![diagnostic];
    match condition {
        Condition::Key { buttons, mode } => {
            let mut mask = 0u16;
            for button in buttons {
                let bit = BUTTONS
                    .iter()
                    .find(|(name, _)| name == button)
                    .map(|(_, bit)| *bit)
                    .or_else(|| (button == ANY_BUTTON).then_some(0xffff))
                    .ok_or_else(|| single(unknown(span, "button", button)))?;
                mask |= bit;
            }
            let mut instruction = blank(match mode {
                KeyMode::Held => "IFKEY",
                KeyMode::Pressed => "IFKEYON",
                KeyMode::Released => "IFKEYOFF",
            })
            .ok_or_else(Vec::new)?;
            set(&mut instruction, "keys", mask);
            Ok(instruction)
        }
        Condition::Party(name) | Condition::Roster(name) => {
            let character = match name.as_str() {
                "empty" => 0xff,
                _ => CHARACTERS
                    .iter()
                    .position(|character| character == name)
                    .ok_or_else(|| single(unknown(span, "character", name)))?
                    as u16,
            };
            let mut instruction = blank(match condition {
                Condition::Party(_) => "IFPRTYQ",
                _ => "IFMEMBQ",
            })
            .ok_or_else(Vec::new)?;
            set(&mut instruction, "character", character);
            Ok(instruction)
        }
        Condition::Bit { negated, target } => {
            let (variable, bit, selector) = bit_target(names, target, span).map_err(single)?;
            let mut instruction =
                blank(if long { "IFUBL" } else { "IFUB" }).ok_or_else(Vec::new)?;
            set(
                &mut instruction,
                "banks",
                (u16::from(variable.selector) << 4) | u16::from(selector),
            );
            set(&mut instruction, "left", u16::from(variable.address));
            set(&mut instruction, "right", bit);
            set(
                &mut instruction,
                "comparison",
                if *negated { 10 } else { 9 },
            );
            Ok(instruction)
        }
        Condition::Compare { left, op, right } => {
            let width = |operand: &Operand| -> Option<(bool, bool)> {
                match operand {
                    Operand::Name(name) => variable_of(names, name).map(|(variable, signed)| {
                        (
                            Variable::bank(variable.selector).is_some_and(|(_, wide)| wide),
                            signed,
                        )
                    }),
                    Operand::Integer(_) => None,
                }
            };
            let (wide, signed) = match (width(left), width(right)) {
                (Some((true, signed)), _) | (_, Some((true, signed))) => (true, signed),
                (Some((false, _)), _) | (_, Some((false, _))) => (false, false),
                (None, None) => {
                    // Two literals compare as bytes when both fit, else as signed words.
                    let fits = |operand: &Operand| matches!(operand, Operand::Integer(value) if (0..256).contains(value));
                    match fits(left) && fits(right) {
                        true => (false, false),
                        false => (true, true),
                    }
                }
            };
            let mnemonic = match (wide, signed, long) {
                (false, _, false) => "IFUB",
                (false, _, true) => "IFUBL",
                (true, true, false) => "IFSW",
                (true, true, true) => "IFSWL",
                (true, false, false) => "IFUW",
                (true, false, true) => "IFUWL",
            };
            let mut instruction = blank(mnemonic).ok_or_else(Vec::new)?;
            let (left_raw, left_selector) = operand_value(names, left, span).map_err(single)?;
            let (right_raw, right_selector) = operand_value(names, right, span).map_err(single)?;
            set(
                &mut instruction,
                "banks",
                (u16::from(left_selector) << 4) | u16::from(right_selector),
            );
            set(&mut instruction, "left", left_raw);
            set(&mut instruction, "right", right_raw);
            let index = COMPARE_OPS
                .iter()
                .position(|(known, _)| known == op)
                .unwrap_or(0);
            set(&mut instruction, "comparison", index as u16);
            Ok(instruction)
        }
    }
}

/// Returns the instruction with its jump field set to a distance.
pub fn with_jump(mut instruction: Instruction, field: &str, distance: u16) -> Instruction {
    set(&mut instruction, field, distance);
    instruction
}

/// Returns the instruction of a jump mnemonic.
pub fn jump(mnemonic: &str) -> Option<Instruction> {
    blank(mnemonic)
}
