//! Writes the comments that name the catalog asset IDs of field commands.
//!
//! | Asset kind | Comment |
//! | --- | --- |
//! | `field` | Field name |
//! | `item`, `materia` | `kernel2.bin` name |
//! | `formation` | Enemies of the formation |
//! | `movie` | Movie file, per disc for IDs from `0x14` |
//! | `sound` | Sound file in the catalog |
//! | `tutorial` | Tutorial file and entry that the field selects |
//! | `shop` | None; the game data has no shop names |

use crate::asset::names::{self, Names};
use crate::lang::field::commands::{self, Arg, Kind};
use crate::lang::field::statement::Statement;
use crate::syntax::statement::Value;

/// Lists the fields whose `tutorial.start` selects a tutorial file, with the file and whether the
/// entry is the operand (`true`) or always the first entry (`false`).
const TUTORIAL_FIELDS: [(&str, &str, bool); 3] = [
    ("mds7_w2", "mds7_w", true),
    ("mds7pb_1", "mds7pb", false),
    ("junpb_2", "junpb", true),
];

/// Returns the argument of a command form with a name and a value, or `None` when no form has it.
///
/// A tuple value selects the form whose argument has as many parts.
fn command_arg(command: &str, argument: &str, value: &Value) -> Option<&'static Arg> {
    let mut args = commands::by_name(command)
        .flat_map(|spec| spec.args.iter())
        .filter(|arg| arg.name == argument);
    match value {
        Value::Tuple(values) => args.find(|arg| arg.parts.len() == values.len()),
        _ => args.next(),
    }
}

/// Adds the names of the asset IDs in a value of an argument, parts included.
fn collect(arg: &Arg, value: &Value, ids: &Names, field: &str, out: &mut Vec<String>) {
    match (arg.kind, value) {
        (Kind::Asset(kind), Value::Integer(id)) => out.extend(asset_name(kind, *id, ids, field)),
        (_, Value::Tuple(values)) => {
            for (part, value) in arg.parts.iter().zip(values) {
                collect(part, value, ids, field, out);
            }
        }
        (_, Value::Record(fields)) => {
            for argument in fields {
                let part = arg
                    .parts
                    .iter()
                    .find(|part| argument.name.as_deref() == Some(part.name));
                if let Some(part) = part {
                    collect(part, &argument.value, ids, field, out);
                }
            }
        }
        _ => {}
    }
}

/// Returns the name of an asset ID of a kind, or `None` without one.
fn asset_name(kind: &str, id: i64, ids: &Names, field: &str) -> Option<String> {
    let id = u16::try_from(id).ok()?;
    match kind {
        "field" => ids.field(id).map(str::to_string),
        "item" => ids.item(id).map(str::to_string),
        "materia" => ids.materia(u32::from(id)).map(str::to_string),
        "formation" => ids.formation(id).map(str::to_string),
        "movie" => names::movie(u8::try_from(id).ok()?),
        "sound" => names::sound_file(u32::from(id)),
        "tutorial" => {
            let (_, file, by_operand) =
                TUTORIAL_FIELDS.iter().find(|(name, _, _)| *name == field)?;
            let entry = match by_operand {
                true => id,
                false => 1,
            };
            Some(format!("tutorials/{file}.tasm tutorial{entry}"))
        }
        _ => None,
    }
    .filter(|name| !name.is_empty())
}

/// Returns the comment text of a statement: the names of its asset IDs joined with `, `, or an
/// empty text.
///
/// `field` is the name of the field whose script holds the statement.
pub fn note(statement: &Statement, ids: &Names, field: &str) -> String {
    let Statement::Command {
        name, arguments, ..
    } = statement
    else {
        return String::new();
    };
    let mut names = Vec::new();
    for argument in arguments {
        if let Some(arg) = argument
            .name
            .as_deref()
            .and_then(|text| command_arg(name, text, &argument.value))
        {
            collect(arg, &argument.value, ids, field, &mut names);
        }
    }
    names.join(", ")
}
