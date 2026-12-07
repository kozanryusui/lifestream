//! Holds the decompiler and compiler of each language.
//!
//! | Module | Language |
//! | --- | --- |
//! | [`actor`] | `actor 1` |
//! | [`battle_ai`] | `battle_ai 1` |
//! | [`camera`] | `camera 1` |
//! | [`field`] | `field 1` |
//! | [`statement`] | Assignments and commands of battle AI and world scripts |
//! | [`text`] | Text block bodies, per domain |
//! | [`tutorial`] | `tutorial 1` |
//! | [`world`] | `world 1` and the world messages |

pub mod actor;
pub mod battle_ai;
pub mod camera;
pub mod field;
pub mod statement;
pub mod text;
pub mod tutorial;
pub mod world;

use crate::source::Span;
use crate::syntax::is_identifier;

/// Returns a source name for a text: lowercase letters, digits, and `_`.
pub(crate) fn identifier(raw: &str) -> String {
    let mut name = String::new();
    for c in raw.chars() {
        match c.is_ascii_alphanumeric() {
            true => name.push(c.to_ascii_lowercase()),
            // Runs of other characters become one `_`.
            false if !name.ends_with('_') => name.push('_'),
            false => {}
        }
    }
    let mut name = name.trim_matches('_').to_string();
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, '_');
    }
    name
}

/// Describes a name of an entry header: `name` or `name[N]`.
pub(crate) struct EntryName<'a> {
    /// Entry name without the `[N]` suffix.
    pub name: &'a str,
    /// The native number of the `name[N]` form; `None` for a plain name.
    pub number: Option<usize>,
    /// Byte range of the name.
    pub span: Span,
}

/// Returns the names of an entry header from the words between `entry` and `{`.
///
/// Returns `None` when the words are no comma-separated list of `name` and
/// `name[N]` items.
pub(crate) fn entry_names<'a>(words: &[(&'a str, Span)]) -> Option<Vec<EntryName<'a>>> {
    words
        .split(|(word, _)| *word == ",")
        .map(|group| match group {
            [(name, span)] if is_identifier(name) => Some(EntryName {
                name,
                number: None,
                span: span.clone(),
            }),
            [(name, span), ("[", _), (number, _), ("]", _)] if is_identifier(name) => {
                Some(EntryName {
                    name,
                    number: Some(number.parse().ok()?),
                    span: span.clone(),
                })
            }
            _ => None,
        })
        .collect()
}
