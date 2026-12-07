//! Draws the start roster of a game from the party options.
//!
//! | Option | Meaning |
//! | --- | --- |
//! | `character_<key>` | The character exists in the game |
//! | `roster_size` | Characters in the roster at the start, Cloud included; the fewest with `roster_size_random` |
//! | `roster_size_random` | The size is drawn from `roster_size` to `roster_size_max` |
//! | `roster_size_max` | The most characters at the start with `roster_size_random` |
//! | `roster_slot_<n>` | `draw` or the key of a fixed character, for the slots 2 to 9 |
//!
//! Fixed slots take their character first; random slots then draw from the
//! enabled characters that no slot holds yet, in slot order. Every enabled
//! character outside the roster is a character item.

use crate::definition::Character;
use crate::rng::SeedRng;
use crate::rule::OptionValue;

use anyhow::{bail, Result};
use std::collections::HashMap;

/// Value of a roster slot that draws its character.
pub const RANDOM_SLOT: &str = "draw";

/// Returns whether a character exists in a game with these options; Cloud always does.
pub fn character_enabled(options: &HashMap<&str, OptionValue>, character: &Character) -> bool {
    *character == Character::Cloud
        || options.get(format!("character_{}", character.key()).as_str())
            == Some(&OptionValue::Integer(1))
}

/// Returns the characters of the start roster after Cloud, in slot order.
///
/// A random roster size is drawn first, so games without it keep the draws
/// of their seed. Fails when `roster_size` is above `roster_size_max` with a
/// random size, when the roster is larger than the enabled characters plus
/// Cloud, or when a fixed slot names an unknown or disabled character or one
/// that another slot holds.
pub fn draw_roster(
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> Result<Vec<Character>> {
    let size_option = |key: &str| match options.get(key) {
        Some(OptionValue::Integer(size)) => usize::try_from(*size).unwrap_or(1).clamp(1, 9),
        _ => 1,
    };
    let mut size = size_option("roster_size");
    if options.get("roster_size_random") == Some(&OptionValue::Integer(1)) {
        let max = size_option("roster_size_max");
        if size > max {
            bail!("option roster_size is above roster_size_max");
        }
        size += rng.below(max - size + 1);
    }
    let enabled: Vec<Character> = Character::OTHERS
        .into_iter()
        .filter(|character| character_enabled(options, character))
        .collect();
    if size - 1 > enabled.len() {
        bail!(
            "the start roster of {size} needs {} enabled characters besides Cloud, {} are enabled",
            size - 1,
            enabled.len()
        );
    }
    let mut slots: Vec<Option<Character>> = Vec::new();
    for slot in 2..=size {
        let key = format!("roster_slot_{slot}");
        let value = match options.get(key.as_str()) {
            Some(OptionValue::Text(value)) => value.as_str(),
            _ => RANDOM_SLOT,
        };
        if value == RANDOM_SLOT {
            slots.push(None);
            continue;
        }
        let Some(character) = Character::OTHERS
            .into_iter()
            .find(|character| character.key() == value)
        else {
            bail!("{key} names the unknown character {value}");
        };
        if !enabled.contains(&character) {
            bail!("{key} names {value}, whose character option is off");
        }
        if slots.contains(&Some(character)) {
            bail!("{key} names {value}, which an earlier slot holds");
        }
        slots.push(Some(character));
    }
    let mut free: Vec<Character> = enabled
        .into_iter()
        .filter(|character| !slots.contains(&Some(*character)))
        .collect();
    let mut roster = Vec::new();
    for slot in slots {
        let character = match slot {
            Some(character) => character,
            None => free.remove(rng.below(free.len())),
        };
        roster.push(character);
    }
    Ok(roster)
}
