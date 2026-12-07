//! Names world commands, system values, models, events, and memory.
//!
//! The tables follow `doc/languages/WORLD_REFERENCE.md`. Memory references
//! are pushes of a tag and a payload:
//!
//! | Tag | Reference | Payload |
//! | --- | --- | --- |
//! | `0x110` | Literal | Value 0 to 65535 |
//! | `0x114` | Saved flag | Bit address: byte index × 8 + bit |
//! | `0x115` | Temporary flag | Bit address in `temp` |
//! | `0x118`, `0x119` | Saved and temporary `u8` | Byte index |
//! | `0x11c`, `0x11d` | Saved and temporary `i16` | Byte index, even |
//! | `0x117`, `0x11b`, `0x11f` | System value | Index; each value has one tag, see [`SYSTEM_VALUES`] |
//!
//! Saved byte indexes run from 0 (`bank1[0]`) to 0x4FF (`bank5[255]`).

use crate::diagnostic::{Code, Diagnostic};
use crate::memory::{SavedNames, SavedSymbol, SavedType};
use crate::syntax::declaration::{Declaration, Place};

use std::collections::HashMap;
use std::path::Path;

/// Tag of a literal push.
pub const LITERAL: u16 = 0x110;

/// Describes how a command argument is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgumentKind {
    /// An expression.
    Value,
    /// A world model name or an expression.
    Model,
    /// A text name of `world/en.fftext`; the native value is its index.
    Text,
    /// A world effect `effect_N` or an expression.
    Effect,
    /// `true` (1), `false` (0), or an expression.
    Switch,
    /// `true` (0) or `false` (1): bit 0 of the window option stops the player from closing the window.
    Confirm,
    /// `normal` (0), `borderless` (1), `transparent` (2), or an expression.
    Style,
    /// A value the game does not read; the source writes it only when it is not 0.
    Unused,
}

/// Describes a native world command.
pub struct Command {
    /// Command word.
    pub word: u16,
    /// Dotted source name.
    pub name: &'static str,
    /// Arguments in push order.
    pub arguments: &'static [(&'static str, ArgumentKind)],
}

/// Shortens the argument kinds in [`COMMANDS`].
use ArgumentKind::{Confirm, Effect, Model, Style, Switch, Text, Unused, Value};

/// Lists the native commands. `camera.mode` takes the packed value here;
/// the source splits it into `view` and `minimap`.
pub const COMMANDS: [Command; 78] = [
    Command {
        word: 0x300,
        name: "model.spawn",
        arguments: &[("model", Model)],
    },
    Command {
        word: 0x302,
        name: "player.set",
        arguments: &[],
    },
    Command {
        word: 0x303,
        name: "model.speed",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x304,
        name: "model.facing",
        arguments: &[("steps", Value)],
    },
    Command {
        word: 0x305,
        name: "countdown",
        arguments: &[("frames", Value)],
    },
    Command {
        word: 0x306,
        name: "countdown.run",
        arguments: &[],
    },
    Command {
        word: 0x307,
        name: "player.control",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x308,
        name: "model.mesh",
        arguments: &[("x", Value), ("z", Value)],
    },
    Command {
        word: 0x309,
        name: "model.local",
        arguments: &[("x", Value), ("z", Value)],
    },
    Command {
        word: 0x30A,
        name: "model.sink_step",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x30B,
        name: "model.vertical_offset",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x30C,
        name: "vehicle.board",
        arguments: &[],
    },
    Command {
        word: 0x30D,
        name: "model.restore_position",
        arguments: &[],
    },
    Command {
        word: 0x30E,
        name: "model.animation",
        arguments: &[("clip", Value), ("loop", Switch)],
    },
    Command {
        word: 0x310,
        name: "zone.select",
        arguments: &[("zone", Value), ("type", Value)],
    },
    Command {
        word: 0x311,
        name: "zone.mesh",
        arguments: &[("x", Value), ("z", Value)],
    },
    Command {
        word: 0x312,
        name: "zone.local",
        arguments: &[("x", Value), ("z", Value)],
    },
    Command {
        word: 0x313,
        name: "zone.light",
        arguments: &[("red", Value), ("green", Value), ("blue", Value)],
    },
    Command {
        word: 0x314,
        name: "zone.radius",
        arguments: &[("width", Value), ("inner", Value)],
    },
    Command {
        word: 0x315,
        name: "zone.sky_top",
        arguments: &[("red", Value), ("green", Value), ("blue", Value)],
    },
    Command {
        word: 0x316,
        name: "zone.sky_bottom",
        arguments: &[("red", Value), ("green", Value), ("blue", Value)],
    },
    Command {
        word: 0x317,
        name: "battle.start",
        arguments: &[("formation", Value)],
    },
    Command {
        word: 0x318,
        name: "field.enter",
        arguments: &[("destination", Value), ("entrance", Value)],
    },
    Command {
        word: 0x319,
        name: "camera.mode",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x31A,
        name: "model.remove",
        arguments: &[],
    },
    Command {
        word: 0x31B,
        name: "nop",
        arguments: &[],
    },
    Command {
        word: 0x31C,
        name: "camera.manual",
        arguments: &[("mode", Value)],
    },
    Command {
        word: 0x31D,
        name: "sound.play",
        arguments: &[("sound", Value)],
    },
    Command {
        word: 0x31E,
        name: "camera.yaw",
        arguments: &[("steps", Value)],
    },
    Command {
        word: 0x31F,
        name: "camera.yaw_speed",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x320,
        name: "zolom.enable",
        arguments: &[],
    },
    Command {
        word: 0x321,
        name: "model.face_zone",
        arguments: &[("zone", Value)],
    },
    Command {
        word: 0x324,
        name: "window.layout",
        arguments: &[
            ("x", Value),
            ("y", Value),
            ("width", Value),
            ("height", Value),
        ],
    },
    Command {
        word: 0x325,
        name: "message.show",
        arguments: &[("text", Text)],
    },
    Command {
        word: 0x326,
        name: "message.choice",
        arguments: &[("text", Text), ("first", Value), ("last", Value)],
    },
    Command {
        word: 0x327,
        name: "message.choice_wait",
        arguments: &[],
    },
    Command {
        word: 0x328,
        name: "model.direction",
        arguments: &[("steps", Value)],
    },
    Command {
        word: 0x329,
        name: "camera.tilt_speed",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x32A,
        name: "camera.distance_speed",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x32B,
        name: "encounters",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x32C,
        name: "window.style",
        arguments: &[("style", Style), ("confirm", Confirm)],
    },
    Command {
        word: 0x32D,
        name: "message.close",
        arguments: &[],
    },
    Command {
        word: 0x32E,
        name: "message.wait",
        arguments: &[],
    },
    Command {
        word: 0x32F,
        name: "camera.yaw_snap",
        arguments: &[("steps", Value)],
    },
    Command {
        word: 0x330,
        name: "model.select",
        arguments: &[("model", Model)],
    },
    Command {
        word: 0x331,
        name: "vehicle.dismount",
        arguments: &[],
    },
    Command {
        word: 0x332,
        name: "chocobo.release",
        arguments: &[],
    },
    Command {
        word: 0x333,
        name: "model.face_model",
        arguments: &[("model", Model), ("offset_steps", Value)],
    },
    Command {
        word: 0x334,
        name: "request.wait",
        arguments: &[],
    },
    Command {
        word: 0x335,
        name: "vehicle.restore_rider",
        arguments: &[],
    },
    Command {
        word: 0x336,
        name: "model.speed_x16",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x337,
        name: "tiny_bronco.flight",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x338,
        name: "model.show",
        arguments: &[],
    },
    Command {
        word: 0x339,
        name: "model.hide",
        arguments: &[],
    },
    Command {
        word: 0x33A,
        name: "model.rise_step",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x33B,
        name: "fade.out",
        arguments: &[("rate", Value), ("unused", Unused)],
    },
    Command {
        word: 0x33C,
        name: "world.special_exit",
        arguments: &[],
    },
    Command {
        word: 0x33D,
        name: "world.exit",
        arguments: &[("destination", Value)],
    },
    Command {
        word: 0x33E,
        name: "music.state",
        arguments: &[("state", Value)],
    },
    Command {
        word: 0x343,
        name: "vehicle.replace",
        arguments: &[("model", Model)],
    },
    Command {
        word: 0x344,
        name: "point.save",
        arguments: &[("slot", Value)],
    },
    Command {
        word: 0x345,
        name: "model.face_point",
        arguments: &[("slot", Value)],
    },
    Command {
        word: 0x346,
        name: "model.identity",
        arguments: &[("model", Model)],
    },
    Command {
        word: 0x347,
        name: "model.copy_position",
        arguments: &[("model", Model)],
    },
    Command {
        word: 0x348,
        name: "fade.in",
        arguments: &[("rate", Value), ("unused", Unused)],
    },
    Command {
        word: 0x349,
        name: "terrain.stage",
        arguments: &[("stage", Value)],
    },
    Command {
        word: 0x34A,
        name: "effect.spawn",
        arguments: &[("effect", Effect)],
    },
    Command {
        word: 0x34B,
        name: "chocobo.color",
        arguments: &[("color", Value)],
    },
    Command {
        word: 0x34C,
        name: "submarine.color",
        arguments: &[("color", Value)],
    },
    Command {
        word: 0x34D,
        name: "effect.repeat",
        arguments: &[("slot", Value), ("effect", Effect), ("interval", Value)],
    },
    Command {
        word: 0x34E,
        name: "effect.stop",
        arguments: &[("slot", Value)],
    },
    Command {
        word: 0x34F,
        name: "model.altitude",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x350,
        name: "meteor.visible",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x351,
        name: "music.volume",
        arguments: &[("value", Value)],
    },
    Command {
        word: 0x352,
        name: "camera.shake",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x353,
        name: "player.return",
        arguments: &[],
    },
    Command {
        word: 0x354,
        name: "model.requests",
        arguments: &[("enabled", Switch)],
    },
    Command {
        word: 0x355,
        name: "battle.countdown",
        arguments: &[("seconds", Value)],
    },
];

/// Returns the command of a native word.
pub fn command_by_word(word: u16) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.word == word)
}

/// Returns the command of a source name.
pub fn command_by_name(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.name == name)
}

/// Lists the system values by index, with the push tag that stock code uses for each.
///
/// Values 17 to 20 do not occur in stock code; they use the common tag `0x11b`.
pub const SYSTEM_VALUES: [(&str, u16); 21] = [
    ("mesh_x", 0x11b),
    ("mesh_z", 0x11b),
    ("local_x", 0x11f),
    ("local_z", 0x11f),
    ("facing", 0x11b),
    ("arrival_context", 0x11b),
    ("arrival_destination", 0x11b),
    ("camera_modes", 0x11b),
    ("player_model", 0x11b),
    ("chocobo_rating", 0x11b),
    ("encounter_flag", 0x11b),
    ("chocobo_state", 0x117),
    ("choice", 0x11b),
    ("triangle_special", 0x11b),
    ("leader", 0x11b),
    ("selected_model", 0x11b),
    ("random_byte", 0x11b),
    ("added_first", 0x11b),
    ("added_second", 0x11b),
    ("removed_first", 0x11b),
    ("removed_second", 0x11b),
];

/// Lists the world model names by model number 0 to 30; 31 to 40 are `model31` to `model40`.
const MODELS: [&str; 31] = [
    "cloud",
    "tifa",
    "cid",
    "highwind",
    "chocobo",
    "tiny_bronco",
    "buggy",
    "junon_cannon",
    "warship",
    "tail",
    "diamond_weapon",
    "ultima_weapon",
    "fort_condor",
    "submarine",
    "gold_saucer",
    "rocket",
    "rocket_base",
    "gelnika",
    "underwater_reactor",
    "ridden_chocobo",
    "midgar_cannon",
    "snow_pole_a",
    "snow_pole_b",
    "snow_pole_c",
    "barrier",
    "rock",
    "coral_key",
    "underwater_object",
    "submarine_variant",
    "ruby_weapon",
    "emerald_weapon",
];

/// Returns the name of a world model number 0 to 63.
pub fn model_name(number: u16) -> Option<String> {
    match number {
        0..=30 => MODELS.get(usize::from(number)).map(|name| name.to_string()),
        41 => Some("chocobo_variant_a".to_string()),
        42 => Some("chocobo_variant_b".to_string()),
        31..=40 | 43..=63 => Some(format!("model{number}")),
        _ => None,
    }
}

/// Returns the model number of a world model name.
pub fn model_number(name: &str) -> Option<u16> {
    (0..64).find(|number| model_name(*number).as_deref() == Some(name))
}

/// Lists the names of events 0 to 4; other events are `event5` to `event255`.
const EVENT_NAMES: [&str; 5] = ["init", "exit", "idle", "contact", "contact_button"];

/// Returns the generated name of an event number.
pub fn event_name(number: u8) -> String {
    EVENT_NAMES
        .get(usize::from(number))
        .map_or_else(|| format!("event{number}"), |name| name.to_string())
}

/// Describes a memory reference as its push.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reference {
    /// Push tag.
    pub tag: u16,
    /// Push payload.
    pub payload: u16,
}

/// Describes what a name stands for.
#[derive(Clone, Debug)]
pub enum Symbol {
    /// Memory that statements can read and assign.
    Memory(Reference),
    /// A read-only system value.
    System(Reference),
    /// Value of a `.const` declaration.
    Constant(i64),
}

/// Holds the names that the scripts of a world program can use.
pub struct Names {
    /// Symbols by name: system values and the declarations of `definitions.wmasm`.
    symbols: HashMap<String, Symbol>,
    /// Event names of `.event` declarations by number.
    events: HashMap<String, u8>,
    /// Saved memory that the program declares.
    pub saved: SavedNames,
}

impl Names {
    /// Returns the built-in names.
    pub fn builtin() -> Self {
        let mut symbols = HashMap::new();
        for (index, (name, tag)) in SYSTEM_VALUES.iter().enumerate() {
            symbols.insert(
                name.to_string(),
                Symbol::System(Reference {
                    tag: *tag,
                    payload: index as u16,
                }),
            );
        }
        Self {
            symbols,
            events: HashMap::new(),
            saved: SavedNames::default(),
        }
    }

    /// Returns the symbol of a name: a declaration, a system value, or a saved name of the catalog.
    pub fn resolve(&self, name: &str, catalog: &SavedNames) -> Result<Symbol, String> {
        if let Some(symbol) = self.symbols.get(name) {
            return Ok(symbol.clone());
        }
        let declaration = self
            .saved
            .declarations
            .get(name)
            .or_else(|| catalog.declarations.get(name))
            .ok_or_else(|| format!("unknown name `{name}`"))?;
        saved_reference(&declaration.symbol).map(Symbol::Memory)
    }

    /// Returns the number of an event name: `init` to `contact_button`, `event5` to `event255`, or a `.event` name.
    pub fn event(&self, name: &str) -> Option<u8> {
        if let Some(number) = EVENT_NAMES.iter().position(|known| *known == name) {
            return Some(number as u8);
        }
        if let Some(number) = self.events.get(name) {
            return Some(*number);
        }
        name.strip_prefix("event")
            .filter(|digits| !digits.starts_with('0'))
            .and_then(|digits| digits.parse::<u8>().ok())
            .filter(|number| *number >= 5)
    }

    /// Adds a declaration of `definitions.wmasm`.
    pub fn declare(
        &mut self,
        declaration: &Declaration,
        path: &Path,
        catalog: &SavedNames,
    ) -> Result<(), Diagnostic> {
        let error =
            |message: String| Diagnostic::error(Code::Memory, declaration.span.clone(), message);
        if self.symbols.contains_key(&declaration.name)
            || self.events.contains_key(&declaration.name)
        {
            return Err(Diagnostic::error(
                Code::Name,
                declaration.span.clone(),
                format!("`{}` is already a name", declaration.name),
            ));
        }
        if self.saved.add(declaration, path, Some(catalog))? {
            return Ok(());
        }
        let symbol = match declaration.keyword.as_str() {
            "const" => Symbol::Constant(declaration.value.unwrap_or(0)),
            "event" => {
                let number = declaration
                    .value
                    .and_then(|value| u8::try_from(value).ok())
                    .filter(|number| *number >= 5)
                    .ok_or_else(|| error("an event number is 5 to 255".to_string()))?;
                self.events.insert(declaration.name.clone(), number);
                return Ok(());
            }
            "var" => {
                let Some(Place::Indexed { area, index }) = &declaration.place else {
                    return Err(error("expected a location such as `temp[8]`".to_string()));
                };
                if area != "temp" {
                    return Err(error(format!(
                        "world memory is `temp` or `bank1` to `bank5`, not `{area}`"
                    )));
                }
                let offset = u16::try_from(*index)
                    .ok()
                    .filter(|offset| *offset < 64)
                    .ok_or_else(|| error(format!("`temp` has bytes 0 to 63, not {index}")))?;
                let tag = match declaration.width.as_deref() {
                    Some("u8") => 0x119,
                    Some("i16") if offset % 2 == 0 => 0x11d,
                    Some("i16") => {
                        return Err(error("an `i16` must be at an even byte".to_string()))
                    }
                    _ => return Err(error("world variables are `u8` or `i16`".to_string())),
                };
                Symbol::Memory(Reference {
                    tag,
                    payload: offset,
                })
            }
            "flag" => {
                let bit = declaration
                    .bit
                    .and_then(|bit| u16::try_from(bit).ok())
                    .filter(|bit| *bit < 8)
                    .ok_or_else(|| error("a flag needs `bit` 0 to 7".to_string()))?;
                let byte = match &declaration.place {
                    Some(Place::Indexed { area, index }) if area == "temp" => u16::try_from(*index)
                        .ok()
                        .filter(|offset| *offset < 64)
                        .ok_or_else(|| error(format!("`temp` has bytes 0 to 63, not {index}")))?,
                    Some(Place::Name(name)) => match self.symbols.get(name) {
                        Some(Symbol::Memory(Reference {
                            tag: 0x119,
                            payload,
                        })) => *payload,
                        _ => return Err(error(format!("`{name}` is not a `temp` `u8` variable"))),
                    },
                    _ => {
                        return Err(error(
                            "a flag is at `temp[N]`, a saved byte, or a `u8` variable".to_string(),
                        ))
                    }
                };
                Symbol::Memory(Reference {
                    tag: 0x115,
                    payload: byte * 8 + bit,
                })
            }
            other => {
                return Err(Diagnostic::error(
                    Code::Syntax,
                    declaration.span.clone(),
                    format!("world scripts have no declaration `.{other}`"),
                ))
            }
        };
        self.symbols.insert(declaration.name.clone(), symbol);
        Ok(())
    }
}

/// Returns the push of a saved name.
fn saved_reference(symbol: &SavedSymbol) -> Result<Reference, String> {
    match symbol {
        SavedSymbol::Variable {
            at,
            kind: SavedType::U8,
        } => Ok(Reference {
            tag: 0x118,
            payload: at.index() as u16,
        }),
        SavedSymbol::Variable { at, .. } if at.index() % 2 == 0 => Ok(Reference {
            tag: 0x11c,
            payload: at.index() as u16,
        }),
        SavedSymbol::Variable { .. } => {
            Err("world scripts read 16-bit memory at even bytes only".to_string())
        }
        SavedSymbol::Flag { at, bit } => Ok(Reference {
            tag: 0x114,
            payload: at.index() as u16 * 8 + u16::from(*bit),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::COMMANDS;
    use lifestream_vm_world::opcode::native::table::{arity, NATIVE_COMMANDS};

    /// Lists the native words without a source command: the chocobo sequence
    /// commands, which no stock world script uses.
    const UNWRITTEN: [u16; 4] = [0x33f, 0x340, 0x341, 0x342];

    /// Checks the command words and argument counts against the world VM table.
    #[test]
    fn commands_match_the_native_table() {
        let mismatches: Vec<_> = COMMANDS
            .iter()
            .filter(|command| command.arguments.len() != arity(command.word))
            .map(|command| (command.word, command.name))
            .collect();
        assert!(mismatches.is_empty(), "{mismatches:#x?}");
        let missing: Vec<_> = NATIVE_COMMANDS
            .iter()
            .map(|command| command.word)
            .filter(|word| !UNWRITTEN.contains(word))
            .filter(|word| !COMMANDS.iter().any(|command| command.word == *word))
            .collect();
        assert!(missing.is_empty(), "{missing:#x?}");
    }
}
