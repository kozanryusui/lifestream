//! Converts the model visual commands (`KAWAI`) to statements and back.
//!
//! A `KAWAI` instruction holds a sub-operation and a payload of bytes. The
//! construction of each payload follows `doc/languages/LOWERING.md` (model
//! visuals):
//!
//! | Statement | Sub-operation | Payload |
//! | --- | --- | --- |
//! | `eyes.set`, `eyes.reset`, `eyes.manual` | `00` | Left and right selector (1 open, 2 closed, 0 manual), a third byte, 0 |
//! | `model.translucent` | `01` | The value |
//! | `lighting.ambient` | `02` | Three `i16` offsets, 1 |
//! | `model.visuals.stop` | `04` | 0 |
//! | `lighting.tween`, `lighting.step` | `06` | 0, 0, nine `i16` values, 1; or 1 |
//! | `lighting.matrix.store`, `lighting.matrix.step` | `07` | 0, 0, `0x40` three times, the matrix; or 1 |
//! | `water.splash`, `water.splash.step` | `09` | 0, 0, threshold, tint, control; or 1 |
//! | `model.objects` | `0A` | Count, then object and visibility pairs |
//! | `shine.initialize`, `shine.step`, `shine.reset` | `0D` | 0, 0; 1; 2, 0 |
//! | `model.visuals.reset` | `FF` | None |
//!
//! The decompiler accepts the stock variants of `doc/languages/LOWERING.md`
//! whose differences the game does not read, and records a note for each.

use super::memory::Usage;
use super::opcodes::Instruction;
use super::statement::Statement;
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::statement::{Argument, Value};
use lifestream_vm_field::opcode_table::kawai::{
    AMBNT, EYETX, LIGHT, LTMATP, NOOP04, NOOP0B, NOOP0C, RESET, SBOBJ, SHINE, TRNSP, WSPLSA, WSPLSB,
};

use anyhow::{bail, Result};
use std::collections::HashMap;
use std::ops::Range;

/// Opcode of `KAWAI`.
const KAWAI: u8 = 0x28;

/// Lists the names of the model visual commands.
pub const NAMES: [&str; 17] = [
    "eyes.set",
    "eyes.reset",
    "eyes.manual",
    "model.translucent",
    "lighting.ambient",
    "model.visuals.stop",
    "lighting.tween",
    "lighting.step",
    "lighting.matrix.store",
    "lighting.matrix.step",
    "water.splash",
    "water.splash.step",
    "model.objects",
    "shine.initialize",
    "shine.step",
    "shine.reset",
    "model.visuals.reset",
];

/// Lists the eye selector names by native selector.
const EYES: [(&str, u8); 2] = [("open", 1), ("closed", 2)];

/// Returns the `i16` values of a payload slice, two bytes each.
fn words(bytes: &[u8]) -> Vec<i64> {
    bytes
        .chunks_exact(2)
        .map(|pair| match pair {
            [low, high] => i64::from(i16::from_le_bytes([*low, *high])),
            _ => 0,
        })
        .collect()
}

/// Returns a tuple of integers.
fn tuple(values: impl IntoIterator<Item = i64>) -> Value {
    Value::Tuple(values.into_iter().map(Value::Integer).collect())
}

/// Returns a named argument.
fn argument(name: &str, value: Value) -> Argument {
    Argument {
        name: Some(name.to_string()),
        value,
        span: 0..0,
    }
}

/// Returns a command statement.
fn command(name: &str, arguments: Vec<Argument>) -> Statement {
    Statement::Command {
        name: name.to_string(),
        arguments,
        span: 0..0,
    }
}

/// Returns the statement of a `KAWAI` instruction.
///
/// Records a note in `usage` for each stock variant that differs from the
/// compiler's payload only in bytes that the game does not read.
pub fn raise(instruction: &Instruction, usage: &mut Usage) -> Result<Statement> {
    let payload = instruction.payload.as_slice();
    let sub = instruction.sub.unwrap_or(0);
    let mut note = |text: &str| {
        usage.notes.insert(text.to_string());
    };
    let unsupported = || -> Result<Statement> {
        bail!("L016: model visual {sub:#04x} with payload {payload:?} has no source form")
    };
    Ok(match (sub, payload) {
        (EYETX, [1, 1, 0, 0]) => command("eyes.reset", Vec::new()),
        (EYETX, [0, 0, 0, 0]) => command("eyes.manual", Vec::new()),
        (EYETX, [3, 3, 0, 0] | [4, 4, 0, 0]) => {
            note("eye selectors 3 and 4 are written as `eyes.manual`");
            command("eyes.manual", Vec::new())
        }
        (EYETX, [left, right, third, 0]) => {
            let name = |selector: u8| EYES.iter().find(|(_, raw)| *raw == selector);
            let (Some((left, left_raw)), Some((right, right_raw))) = (name(*left), name(*right))
            else {
                return unsupported();
            };
            // Both eyes open write the third byte as 1; it tells the form from `eyes.reset`.
            let expected = u8::from(*left_raw == 1 && *right_raw == 1);
            if *third != expected {
                if expected == 1 {
                    return unsupported();
                }
                note("the third byte of `eyes.set` with a closed eye is written as 0");
            }
            command(
                "eyes.set",
                vec![
                    argument("left", Value::Name(left.to_string())),
                    argument("right", Value::Name(right.to_string())),
                ],
            )
        }
        (TRNSP, [value @ (0 | 1)]) => command(
            "model.translucent",
            vec![argument("value", Value::Name((*value == 1).to_string()))],
        ),
        (AMBNT, [rest @ .., last]) if rest.len() == 6 => {
            if *last != 1 {
                note("the unread byte of `lighting.ambient` is written as 1");
            }
            command(
                "lighting.ambient",
                vec![argument("offset", tuple(words(rest)))],
            )
        }
        (NOOP04 | NOOP0B | NOOP0C, _) => {
            if sub != NOOP04 || payload != [0] {
                note("model visual sub-operations `04`, `0B`, and `0C` are written as `model.visuals.stop`");
            }
            command("model.visuals.stop", Vec::new())
        }
        (LIGHT, [1]) => command("lighting.step", Vec::new()),
        (LIGHT, [1, ..]) if payload.len() == 21 => {
            note("`lighting.step` is written with a payload of one byte");
            command("lighting.step", Vec::new())
        }
        (LIGHT, [0, slot, rest @ .., last]) if rest.len() == 18 => {
            if *slot != 0 || *last != 1 {
                note("the slot and unread bytes of `lighting.tween` are written as 0 and 1");
            }
            let values = words(rest);
            let part = |range: Range<usize>| tuple(values.get(range).unwrap_or(&[]).to_vec());
            command(
                "lighting.tween",
                vec![
                    argument("start", part(0..3)),
                    argument("target", part(3..6)),
                    argument("step", part(6..9)),
                ],
            )
        }
        (LTMATP, [1]) => command("lighting.matrix.step", Vec::new()),
        (LTMATP, [0, slot, 0x40, 0x40, 0x40, rest @ ..]) if rest.len() == 27 => {
            if *slot != 0 {
                note("the slot byte of `lighting.matrix.store` is written as 0");
            }
            let (direction, color) = rest.split_at(9);
            command(
                "lighting.matrix.store",
                vec![argument(
                    "matrix",
                    Value::Record(vec![
                        argument(
                            "direction",
                            tuple(direction.iter().map(|byte| i64::from(*byte))),
                        ),
                        argument("color", tuple(words(color))),
                    ]),
                )],
            )
        }
        (WSPLSA | WSPLSB, [1]) => {
            if sub == WSPLSA {
                note("water sub-operation `08` is written as `09`");
            }
            command("water.splash.step", Vec::new())
        }
        (WSPLSA | WSPLSB, [0, slot, ..])
            if payload.len() == if sub == WSPLSA { 27 } else { 11 } =>
        {
            if sub == WSPLSA {
                note("water sub-operation `08` is written as `09`");
            }
            if *slot != 0 {
                note("the slot byte of `water.splash` is written as 0");
            }
            let values = words(payload.get(2..10).unwrap_or(&[]));
            let control = payload.get(10).copied().unwrap_or(0);
            command(
                "water.splash",
                vec![
                    argument(
                        "threshold",
                        Value::Integer(values.first().copied().unwrap_or(0)),
                    ),
                    argument("tint", tuple(values.get(1..4).unwrap_or(&[]).to_vec())),
                    argument("control", Value::Integer(i64::from(control))),
                ],
            )
        }
        (SBOBJ, [count, pairs @ ..]) if pairs.len() == usize::from(*count) * 2 => {
            let mut items = Vec::new();
            for pair in pairs.chunks_exact(2) {
                let [object, visible @ (0 | 1)] = pair else {
                    return unsupported();
                };
                items.push(Value::Tuple(vec![
                    Value::Integer(i64::from(*object)),
                    Value::Name((*visible == 1).to_string()),
                ]));
            }
            let visibility = match items.len() {
                1 => items.into_iter().next().unwrap_or(Value::Tuple(Vec::new())),
                _ => Value::Tuple(items),
            };
            command("model.objects", vec![argument("visibility", visibility)])
        }
        (SHINE, [0, 0]) => command("shine.initialize", Vec::new()),
        (SHINE, [1]) => command("shine.step", Vec::new()),
        (SHINE, [2, 0]) => command("shine.reset", Vec::new()),
        (RESET, []) => command("model.visuals.reset", Vec::new()),
        _ => return unsupported(),
    })
}

/// Returns the instruction of a model visual command, or `None` for another command.
pub fn lower(
    name: &str,
    given: &HashMap<&str, &Argument>,
    span: &Span,
) -> Option<Result<Instruction, Vec<Diagnostic>>> {
    let error = |message: String| vec![Diagnostic::error(Code::Argument, span.clone(), message)];
    let value = |key: &str| given.get(key).map(|argument| &argument.value);
    // Returns integers of a tuple argument with `count` items in `low..=high`.
    let integers = |value: Option<&Value>, key: &str, count: usize, low: i64, high: i64| {
        let items: Option<Vec<i64>> = match value {
            Some(Value::Tuple(items)) if items.len() == count => items
                .iter()
                .map(|item| match item {
                    Value::Integer(number) if (low..=high).contains(number) => Some(*number),
                    _ => None,
                })
                .collect(),
            _ => None,
        };
        items.ok_or_else(|| error(format!("`{key}` is {count} integers from {low} to {high}")))
    };
    let push_words = |payload: &mut Vec<u8>, values: &[i64]| {
        for value in values {
            payload.extend_from_slice(&(*value as i16).to_le_bytes());
        }
    };
    let expect = |keys: &[&str]| -> Result<(), Vec<Diagnostic>> {
        match given.keys().find(|key| !keys.contains(key)) {
            Some(key) => Err(error(format!("`{name}` has no argument `{key}`"))),
            None => Ok(()),
        }
    };
    let build = |sub: u8, payload: Vec<u8>| Instruction {
        opcode: KAWAI,
        sub: Some(sub),
        mnemonic: "KAWAI",
        values: Vec::new(),
        payload,
        length: 0,
    };
    let fixed = |sub: u8, payload: &[u8]| -> Result<Instruction, Vec<Diagnostic>> {
        expect(&[])?;
        Ok(build(sub, payload.to_vec()))
    };
    let result = match name {
        "eyes.reset" => fixed(EYETX, &[1, 1, 0, 0]),
        "eyes.manual" => fixed(EYETX, &[0, 0, 0, 0]),
        "eyes.set" => (|| {
            expect(&["left", "right"])?;
            let selector = |key: &str| match value(key) {
                Some(Value::Name(word)) => EYES
                    .iter()
                    .find(|(eye, _)| eye == word)
                    .map(|(_, raw)| *raw)
                    .ok_or_else(|| error(format!("`{key}` is `open` or `closed`"))),
                _ => Err(error(format!(
                    "`eyes.set` needs `{key}`: `open` or `closed`"
                ))),
            };
            let (left, right) = (selector("left")?, selector("right")?);
            let third = u8::from(left == 1 && right == 1);
            Ok(build(EYETX, vec![left, right, third, 0]))
        })(),
        "model.translucent" => (|| {
            expect(&["value"])?;
            match value("value") {
                Some(Value::Name(word)) if word == "true" || word == "false" => {
                    Ok(build(TRNSP, vec![u8::from(word == "true")]))
                }
                _ => Err(error(
                    "`model.translucent` needs `value`: `true` or `false`".to_string(),
                )),
            }
        })(),
        "lighting.ambient" => (|| {
            expect(&["offset"])?;
            let offset = integers(value("offset"), "offset", 3, -255, 255)?;
            let mut payload = Vec::new();
            push_words(&mut payload, &offset);
            payload.push(1);
            Ok(build(AMBNT, payload))
        })(),
        "model.visuals.stop" => fixed(NOOP04, &[0]),
        "lighting.step" => fixed(LIGHT, &[1]),
        "lighting.tween" => (|| {
            expect(&["start", "target", "step"])?;
            let mut payload = vec![0, 0];
            for key in ["start", "target", "step"] {
                let values = integers(value(key), key, 3, -32768, 32767)?;
                push_words(&mut payload, &values);
            }
            payload.push(1);
            Ok(build(LIGHT, payload))
        })(),
        "lighting.matrix.step" => fixed(LTMATP, &[1]),
        "lighting.matrix.store" => (|| {
            expect(&["matrix"])?;
            let Some(Value::Record(parts)) = value("matrix") else {
                return Err(error(
                    "`matrix` is a record `(direction=(...), color=(...))`".to_string(),
                ));
            };
            let part = |key: &str| {
                parts
                    .iter()
                    .find(|part| part.name.as_deref() == Some(key))
                    .map(|part| &part.value)
            };
            if let Some(extra) = parts
                .iter()
                .find(|part| !matches!(part.name.as_deref(), Some("direction") | Some("color")))
            {
                return Err(error(format!(
                    "`matrix` has no part `{}`",
                    extra.name.as_deref().unwrap_or("")
                )));
            }
            let direction = integers(part("direction"), "direction", 9, 0, 255)?;
            let color = integers(part("color"), "color", 9, -32768, 32767)?;
            let mut payload = vec![0, 0, 0x40, 0x40, 0x40];
            payload.extend(direction.iter().map(|value| *value as u8));
            push_words(&mut payload, &color);
            Ok(build(LTMATP, payload))
        })(),
        "water.splash.step" => fixed(WSPLSB, &[1]),
        "water.splash" => (|| {
            expect(&["threshold", "tint", "control"])?;
            let threshold = match value("threshold") {
                Some(Value::Integer(number)) if (-32768..=32767).contains(number) => *number,
                _ => return Err(error("`threshold` is an `i16`".to_string())),
            };
            let tint = integers(value("tint"), "tint", 3, -32768, 32767)?;
            let control = match value("control") {
                Some(Value::Integer(number)) if (0..=255).contains(number) => *number as u8,
                _ => return Err(error("`control` is a `u8`".to_string())),
            };
            let mut payload = vec![0, 0];
            push_words(&mut payload, &[threshold]);
            push_words(&mut payload, &tint);
            payload.push(control);
            Ok(build(WSPLSB, payload))
        })(),
        "model.objects" => (|| {
            expect(&["visibility"])?;
            // One pair is `(object, visible)`; several pairs are a tuple of pairs.
            let pairs: Vec<&Value> = match value("visibility") {
                Some(Value::Tuple(items))
                    if items.iter().all(|item| matches!(item, Value::Tuple(_))) =>
                {
                    items.iter().collect()
                }
                Some(single @ Value::Tuple(_)) => vec![single],
                _ => {
                    return Err(error(
                        "`visibility` is `(object, bool)` or a tuple of them".to_string(),
                    ))
                }
            };
            let count = u8::try_from(pairs.len())
                .map_err(|_| error("`visibility` has at most 255 pairs".to_string()))?;
            let mut payload = vec![count];
            for pair in pairs {
                match pair {
                    Value::Tuple(items) => match items.as_slice() {
                        [Value::Integer(object), Value::Name(visible)]
                            if (0..=255).contains(object)
                                && (visible == "true" || visible == "false") =>
                        {
                            payload.push(*object as u8);
                            payload.push(u8::from(visible == "true"));
                        }
                        _ => {
                            return Err(error(
                                "a visibility pair is `(object, bool)` with an object 0 to 255"
                                    .to_string(),
                            ))
                        }
                    },
                    _ => return Err(error("a visibility pair is `(object, bool)`".to_string())),
                }
            }
            Ok(build(SBOBJ, payload))
        })(),
        "shine.initialize" => fixed(SHINE, &[0, 0]),
        "shine.step" => fixed(SHINE, &[1]),
        "shine.reset" => fixed(SHINE, &[2, 0]),
        "model.visuals.reset" => fixed(RESET, &[]),
        _ => return None,
    };
    Some(result)
}
