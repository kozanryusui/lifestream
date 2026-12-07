//! Writes the comments that name the IDs of world script commands.
//!
//! | Command | Comment |
//! | --- | --- |
//! | `field.enter(destination=D, entrance=E)` | Field of entrance `E & 1` of destination pair `D` in `field.tbl` |
//! | `battle.start(formation=N)` | Enemies of the formation |
//! | `sound.play(sound=N)` | Sound file in the catalog |

use crate::asset::names::{self, Names};
use crate::lang::statement::{Argument, ArgumentValue, Statement};
use crate::syntax::expr::ExprKind;

use anyhow::Result;
use lifestream_formats::WorldFieldDestinations;
use lifestream_vfs::{VFSPath, VFS};

/// Holds the names of the IDs that world scripts use.
pub struct WorldIds {
    /// Names of the field, formation, and inventory IDs.
    pub names: Names,
    /// Field names of the two entrances of destination pairs 1 to 64; `None` for an unused entrance.
    pub destinations: Vec<[Option<String>; 2]>,
}

impl WorldIds {
    /// Returns the names of the stock data of `vfs`.
    pub fn load(vfs: &VFS) -> Result<Self> {
        let names = Names::load(vfs)?;
        let table =
            vfs.get_parsed::<WorldFieldDestinations>(&VFSPath::from("ff7/data/wm/field.tbl"))?;
        let destinations = table
            .placements
            .iter()
            .map(|pair| {
                (*pair).map(|placement| {
                    // An all-zero placement is an unused entrance.
                    let unused = placement.field == 0
                        && placement.x == 0
                        && placement.y == 0
                        && placement.triangle == 0;
                    match unused {
                        true => None,
                        false => names.field(placement.field).map(str::to_string),
                    }
                })
            })
            .collect();
        Ok(Self {
            names,
            destinations,
        })
    }
}

/// Returns the integer value of a named argument, or `None` when it is absent or not an integer.
fn integer(arguments: &[Argument], name: &str) -> Option<i64> {
    arguments
        .iter()
        .find(|argument| argument.name == name)
        .and_then(|argument| match &argument.value {
            ArgumentValue::Expr(value) => match value.kind {
                ExprKind::Integer(number) => Some(number),
                _ => None,
            },
            _ => None,
        })
}

/// Returns the comment text of a statement, or an empty text.
pub fn statement_note(statement: &Statement, ids: &WorldIds) -> String {
    let Statement::Command {
        name, arguments, ..
    } = statement
    else {
        return String::new();
    };
    let note = match name.as_str() {
        "field.enter" => {
            // Destination pairs are 1-based; bit 0 of the entrance selects the record.
            let pair = integer(arguments, "destination")
                .and_then(|destination| usize::try_from(destination).ok()?.checked_sub(1));
            let entrance = integer(arguments, "entrance").map(|entrance| (entrance & 1) as usize);
            pair.zip(entrance).and_then(|(pair, entrance)| {
                ids.destinations
                    .get(pair)
                    .and_then(|entrances| entrances.get(entrance))
                    .cloned()
                    .flatten()
            })
        }
        "battle.start" => integer(arguments, "formation")
            .and_then(|id| u16::try_from(id).ok())
            .and_then(|id| ids.names.formation(id))
            .map(str::to_string),
        "sound.play" => integer(arguments, "sound")
            .and_then(|id| u32::try_from(id).ok())
            .and_then(names::sound_file),
        _ => None,
    };
    note.unwrap_or_default()
}
