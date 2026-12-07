//! Lists the actor operations that are an opcode with fixed operands.
//!
//! Each [`Command`] row gives the source name, the opcode, and the operands
//! in byte order. The decompiler reads operands by the row; the compiler
//! writes them by the row. Several rows can share a name:
//!
//! | Name | Rows |
//! | --- | --- |
//! | `place.front` | `0xFB`, and the alias `0x9A` that the compiler does not write |
//! | `action_name.show` | `0x98` with `delay`, `0xEA` without |
//! | `target.hurt` | `0xBE`, and `0xF7` with `numbers=true` |
//!
//! The compiler takes the first row whose operands the call gives. Block
//! statements, motions, waits, `restart`, `end` (`0xFF`, which acts as
//! `finish`), and `motion.loop_staggered` are handled by the decompiler and
//! compiler themselves.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::statement::Value;

/// Lists the strikes of Tifa's Limits by visual mode of `limit.tifa_strike`.
const STRIKES: [&str; 7] = [
    "beat_rush",
    "somersault",
    "waterkick",
    "meteodrive",
    "dolphin_blow",
    "meteor_strike",
    "final_heaven",
];

/// Describes the encoding and the source form of an operand.
pub enum Operand {
    /// A byte from 0 to the given maximum.
    Byte(u8),
    /// A signed 16-bit value.
    Signed,
    /// An unsigned 16-bit value.
    Word,
    /// A motion slot byte, written `anim_N`.
    Clip,
    /// A byte written `true` or `false`; the compiler writes 1 for `true`.
    Flag,
    /// A byte written as a name with a number suffix, such as `preset_3`.
    Prefixed(&'static str),
    /// A render stream byte, written as the name of a render block.
    Render,
    /// A 16-bit palette word, written `rgb5(r, g, b)`.
    Rgb5,
    /// Three bytes, written `rgb_packed(a, b, c)`.
    RgbPacked,
    /// A byte written as the name of a strike of Tifa's Limits.
    Strike,
    /// A signed 16-bit value without effect; optional, default 0.
    Unused,
    /// No bytes; the argument must be `true`. It selects the row.
    True,
}

impl Operand {
    /// Returns the number of bytes of the operand.
    pub fn width(&self) -> usize {
        match self {
            Self::Byte(_)
            | Self::Clip
            | Self::Flag
            | Self::Prefixed(_)
            | Self::Render
            | Self::Strike => 1,
            Self::Signed | Self::Word | Self::Rgb5 | Self::Unused => 2,
            Self::RgbPacked => 3,
            Self::True => 0,
        }
    }

    /// Returns the source value of the operand bytes, or `None` when they have no source form.
    pub fn raise(&self, bytes: &[u8]) -> Option<String> {
        let byte = || bytes.first().copied();
        let word = || match bytes {
            [low, high, ..] => Some(u16::from_le_bytes([*low, *high])),
            _ => None,
        };
        Some(match self {
            Self::Byte(_) => byte()?.to_string(),
            Self::Signed | Self::Unused => (word()? as i16).to_string(),
            Self::Word => word()?.to_string(),
            Self::Clip => clip(byte()?),
            // The game only tests the byte for zero.
            Self::Flag => (byte()? != 0).to_string(),
            Self::Prefixed(prefix) => format!("{prefix}_{}", byte()?),
            Self::Render => format!("render{}", byte()?),
            Self::Rgb5 => {
                let color = word()?;
                // Bit 15 has no source form.
                if color & 0x8000 != 0 {
                    return None;
                }
                format!(
                    "rgb5({}, {}, {})",
                    color & 0x1f,
                    (color >> 5) & 0x1f,
                    (color >> 10) & 0x1f
                )
            }
            Self::RgbPacked => match bytes {
                [a, b, c, ..] => format!("rgb_packed({a}, {b}, {c})"),
                _ => return None,
            },
            Self::Strike => STRIKES.get(usize::from(byte()?))?.to_string(),
            Self::True => "true".to_string(),
        })
    }

    /// Appends the bytes of a source value, or returns why the value does not fit.
    ///
    /// `renders` maps render block names to their stream numbers.
    pub fn lower(
        &self,
        value: &Value,
        span: &Span,
        renders: &dyn Fn(&str) -> Option<u8>,
        out: &mut Vec<u8>,
    ) -> Result<(), Diagnostic> {
        let kind = |message: String| Diagnostic::error(Code::Kind, span.clone(), message);
        let integer = |min: i64, max: i64| match value {
            Value::Integer(number) if (min..=max).contains(number) => Ok(*number),
            Value::Integer(number) => Err(Diagnostic::error(
                Code::Range,
                span.clone(),
                format!("{number} is outside {min} to {max}"),
            )),
            _ => Err(kind(format!("expected a number from {min} to {max}"))),
        };
        let numbered = |prefix: &str| match value {
            Value::Name(name) => name
                .strip_prefix(prefix)
                .and_then(|number| number.parse::<u8>().ok()),
            _ => None,
        };
        match self {
            Self::Byte(max) => out.push(integer(0, i64::from(*max))? as u8),
            Self::Signed | Self::Unused => {
                out.extend_from_slice(&(integer(-32768, 32767)? as i16).to_le_bytes())
            }
            Self::Word => out.extend_from_slice(&(integer(0, 65535)? as u16).to_le_bytes()),
            Self::Clip => match numbered("anim_") {
                Some(slot) => out.push(slot),
                None => return Err(kind("expected a clip `anim_N`".to_string())),
            },
            Self::Flag => match value {
                Value::Name(name) if name == "true" => out.push(1),
                Value::Name(name) if name == "false" => out.push(0),
                _ => return Err(kind("expected `true` or `false`".to_string())),
            },
            Self::Prefixed(prefix) => match numbered(&format!("{prefix}_")) {
                Some(number) => out.push(number),
                None => return Err(kind(format!("expected `{prefix}_N`"))),
            },
            Self::Render => match value {
                Value::Name(name) => match renders(name) {
                    Some(stream) => out.push(stream),
                    None => {
                        return Err(Diagnostic::error(
                            Code::Name,
                            span.clone(),
                            format!("no render stream `{name}`"),
                        ))
                    }
                },
                _ => return Err(kind("expected a render stream name".to_string())),
            },
            Self::Rgb5 => {
                let [r, g, b] = components(value, "rgb5", 31, span)?;
                let color = u16::from(r) | (u16::from(g) << 5) | (u16::from(b) << 10);
                out.extend_from_slice(&color.to_le_bytes());
            }
            Self::RgbPacked => out.extend_from_slice(&components(value, "rgb_packed", 255, span)?),
            Self::Strike => match value {
                Value::Name(name) => match STRIKES.iter().position(|strike| strike == name) {
                    Some(index) => out.push(index as u8),
                    None => return Err(kind(format!("expected one of {}", STRIKES.join(", ")))),
                },
                _ => return Err(kind(format!("expected one of {}", STRIKES.join(", ")))),
            },
            Self::True => match value {
                Value::Name(name) if name == "true" => {}
                _ => return Err(kind("expected `true`".to_string())),
            },
        }
        Ok(())
    }
}

/// Returns the three components of a color call such as `rgb5(1, 2, 3)`.
fn components(value: &Value, name: &str, max: i64, span: &Span) -> Result<[u8; 3], Diagnostic> {
    let error = || {
        Diagnostic::error(
            Code::Kind,
            span.clone(),
            format!("expected `{name}(a, b, c)` with values from 0 to {max}"),
        )
    };
    let Value::Call {
        name: called,
        arguments,
    } = value
    else {
        return Err(error());
    };
    let mut out = [0; 3];
    if called != name || arguments.len() != 3 {
        return Err(error());
    }
    for (slot, argument) in out.iter_mut().zip(arguments) {
        match (&argument.name, &argument.value) {
            (None, Value::Integer(number)) if (0..=max).contains(number) => *slot = *number as u8,
            _ => return Err(error()),
        }
    }
    Ok(out)
}

/// Returns the clip name of a motion slot.
pub fn clip(motion: u8) -> String {
    format!("anim_{motion}")
}

/// Describes an operation with a fixed opcode and operands.
pub struct Command {
    /// Dotted source name.
    pub name: &'static str,
    /// Instruction byte.
    pub opcode: u8,
    /// Argument names and operands in byte order.
    pub operands: &'static [(&'static str, Operand)],
}

/// Returns a command row.
const fn row(
    name: &'static str,
    opcode: u8,
    operands: &'static [(&'static str, Operand)],
) -> Command {
    Command {
        name,
        opcode,
        operands,
    }
}

/// Accepts any byte.
const BYTE: Operand = Operand::Byte(255);

/// Lists the operations with a fixed opcode, in the order the compiler prefers rows.
pub const COMMANDS: &[Command] = &[
    // Motion and stream control.
    row("motion.preset", 0xa7, &[("clip", Operand::Clip)]),
    row("motion.pause_camera", 0xb6, &[("clip", Operand::Clip)]),
    row("finish", 0xee, &[]),
    row("hold", 0xf1, &[]),
    row("nop", 0xf2, &[]),
    row("wait.store", 0xc6, &[("frames", BYTE)]),
    row(
        "stream.start",
        0xc7,
        &[("actor_offset", Operand::Signed), ("stream", BYTE)],
    ),
    row(
        "model.replace",
        0xa2,
        &[("model", Operand::Prefixed("gall"))],
    ),
    // Effects, results, and messages.
    row("effect.load", 0xe8, &[]),
    row("effect.start", 0xec, &[]),
    row("effect.start_alternate", 0xeb, &[]),
    row("effect.start_after", 0xd6, &[("delay", BYTE)]),
    row("effect.wait", 0x9e, &[]),
    row("effect.replace", 0xda, &[("effect", BYTE)]),
    row("effect.lock", 0x92, &[]),
    row("results.show", 0xa1, &[("delay", BYTE), ("interval", BYTE)]),
    row("results.numbers", 0xc2, &[("delay", BYTE)]),
    row("target.hurt", 0xbe, &[("delay", BYTE)]),
    row(
        "target.hurt",
        0xf7,
        &[("delay", BYTE), ("numbers", Operand::True)],
    ),
    row("action_name.show", 0x98, &[("delay", BYTE)]),
    row("action_name.show", 0xea, &[]),
    // Position and movement.
    row(
        "place",
        0xfd,
        &[
            ("x", Operand::Signed),
            ("y", Operand::Signed),
            ("z", Operand::Signed),
        ],
    ),
    row(
        "place.front",
        0xfb,
        &[("distance", Operand::Signed), ("y", Operand::Signed)],
    ),
    row(
        "place.front",
        0x9a,
        &[("distance", Operand::Signed), ("y", Operand::Signed)],
    ),
    row(
        "place.facing",
        0xbd,
        &[("distance", Operand::Signed), ("y", Operand::Signed)],
    ),
    row("place.home", 0xfa, &[]),
    row("home.set", 0xe3, &[]),
    row(
        "target.place",
        0xab,
        &[("distance", Operand::Signed), ("y", Operand::Signed)],
    ),
    row("target.place_home", 0xa6, &[]),
    row("target.attach", 0xa0, &[("point", BYTE)]),
    row("target.attach_local", 0xaf, &[("point", BYTE)]),
    row("target.detach", 0xae, &[]),
    row("step.forward", 0xb1, &[]),
    row("step.back", 0xb0, &[]),
    row("step.forward_long", 0xed, &[]),
    row("step.back_long", 0xe4, &[]),
    row(
        "move.to_target",
        0xd1,
        &[
            ("distance", Operand::Signed),
            ("unused", Operand::Unused),
            ("frames", BYTE),
        ],
    ),
    row(
        "move.to_target_delayed",
        0x99,
        &[
            ("delay", BYTE),
            ("distance", Operand::Signed),
            ("unused", Operand::Unused),
            ("frames", BYTE),
        ],
    ),
    row(
        "move.to_target_sized",
        0xe9,
        &[("distance", Operand::Signed), ("frames", BYTE)],
    ),
    row("move.to_target_center", 0xcc, &[("frames", BYTE)]),
    row(
        "move.arc",
        0xcf,
        &[
            ("distance", Operand::Signed),
            ("peak", Operand::Signed),
            ("landing", Operand::Signed),
            ("descent_frames", BYTE),
            ("climb_frames", BYTE),
        ],
    ),
    row(
        "move.rise",
        0xd5,
        &[
            ("distance", Operand::Signed),
            ("rise_step", Operand::Signed),
            ("landing", Operand::Signed),
            ("rise_frames", BYTE),
            ("return_frames", BYTE),
        ],
    ),
    row(
        "move.hop",
        0xd0,
        &[("distance", Operand::Signed), ("mode", Operand::Byte(7))],
    ),
    row(
        "move.offset",
        0xc8,
        &[
            ("x", Operand::Signed),
            ("z", Operand::Signed),
            ("frames", BYTE),
        ],
    ),
    row(
        "move.escape",
        0xc4,
        &[("distance", Operand::Signed), ("frames", BYTE)],
    ),
    row(
        "move.vertical",
        0xd4,
        &[("distance", Operand::Signed), ("frames", BYTE)],
    ),
    row("move.home", 0xa8, &[("delay", BYTE), ("frames", BYTE)]),
    // Facing.
    row(
        "turn",
        0x94,
        &[
            ("from", Operand::Word),
            ("to", Operand::Word),
            ("frames", BYTE),
        ],
    ),
    row("face.target", 0xfc, &[]),
    row("face.target_center", 0xdf, &[]),
    row("face.arrangement", 0xe5, &[]),
    row("face.formation", 0xb4, &[]),
    row("face.offset", 0xba, &[("steps", Operand::Signed)]),
    row("face.home", 0xf9, &[]),
    row("face.home_party", 0x95, &[]),
    // Sound.
    row(
        "sound.play",
        0xd8,
        &[("delay", BYTE), ("sound", Operand::Word)],
    ),
    row("sound.volume", 0xa3, &[("value", Operand::Byte(127))]),
    row("sound.volume.restore", 0x9c, &[]),
    // Camera.
    row("camera.resume", 0xaa, &[]),
    row(
        "camera.preset",
        0xb9,
        &[("preset", Operand::Prefixed("preset"))],
    ),
    row("camera.anchor", 0xbc, &[("anchor", Operand::Byte(1))]),
    // Appearance and visuals.
    row("model.appear", 0xe1, &[]),
    row("model.disappear", 0xe2, &[]),
    row("model.mesh", 0xe7, &[("visible", Operand::Flag)]),
    row("model.hide", 0xb8, &[]),
    row("model.spin_out", 0xc3, &[]),
    row("model.select_form", 0xac, &[("form", Operand::Byte(10))]),
    row("appearance", 0x97, &[("mode", BYTE), ("cue", BYTE)]),
    row("death.fade", 0xf6, &[]),
    row("aura.expand", 0xe6, &[]),
    row("aura.rise", 0xe0, &[]),
    row("aura.contract", 0xa4, &[]),
    row("aura.orbit", 0xa5, &[]),
    row("limit.tifa_strike", 0x9d, &[("strike", Operand::Strike)]),
    row(
        "gunfire.weapon",
        0x96,
        &[("start", BYTE), ("duration", BYTE)],
    ),
    row(
        "gunfire.point",
        0xad,
        &[
            ("point", BYTE),
            ("offset", Operand::Signed),
            ("start", BYTE),
            ("duration", BYTE),
        ],
    ),
    row(
        "gunfire.weapon_offset",
        0xdb,
        &[
            ("offset", Operand::Signed),
            ("start", BYTE),
            ("duration", BYTE),
        ],
    ),
    row(
        "gunfire.socket_a",
        0xdd,
        &[("start", BYTE), ("duration", BYTE)],
    ),
    row(
        "gunfire.socket_b",
        0xde,
        &[("start", BYTE), ("duration", BYTE)],
    ),
    row(
        "gunfire.socket_offset",
        0xdc,
        &[("socket", BYTE), ("value", Operand::Signed)],
    ),
    row(
        "trail",
        0xcb,
        &[
            ("point", BYTE),
            ("projection", Operand::Word),
            ("color", Operand::RgbPacked),
            ("decay", BYTE),
            ("points", BYTE),
        ],
    ),
    row(
        "sprite.flash",
        0xb5,
        &[
            ("x", Operand::Signed),
            ("y", Operand::Signed),
            ("z", Operand::Signed),
            ("delay", BYTE),
            ("scale_x", Operand::Signed),
            ("scale_y", Operand::Signed),
        ],
    ),
    row("ground.flash", 0xf0, &[]),
    row(
        "visual.table",
        0xd7,
        &[("delay", BYTE), ("table", Operand::Prefixed("visual"))],
    ),
    row("visual.state", 0xbf, &[("index", BYTE), ("value", BYTE)]),
    row("screen.flash", 0x91, &[("delay", BYTE)]),
    row("screen.fade_white", 0x93, &[]),
    row(
        "palette.color",
        0x90,
        &[("index", BYTE), ("color", Operand::Rgb5)],
    ),
    row("target_labels.hide", 0x8e, &[]),
    row("target_labels.show", 0x8f, &[]),
    row("render.start", 0xf8, &[("render", Operand::Render)]),
];
