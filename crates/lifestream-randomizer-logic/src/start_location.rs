//! Draws the start location of a game and finds what depends on it.
//!
//! | Option | Meaning |
//! | --- | --- |
//! | `start_location` | [`RANDOM_START`] or the key of a [`StartLocation`] |
//! | `start_random_<key>` | The location takes part in the random choice |
//!
//! The rules of the definition test `option.start_location` for the drawn
//! location. [`with_start`] puts it into the option values; every logic call
//! of a game takes these resolved values.

use crate::definition::{Definition, StartLocation, Vehicle, VehiclePlace};
use crate::rng::SeedRng;
use crate::rule::OptionValue;

use anyhow::{Context, Result};
use std::collections::HashMap;

/// Key of the start location option.
pub const START_OPTION: &str = "start_location";

/// Value of the start location option that draws the location.
pub const RANDOM_START: &str = "draw";

/// Returns the key of the option that lets a location take part in the random choice.
pub fn random_option(key: &str) -> String {
    format!("start_random_{key}")
}

/// Returns the start location that the option values name.
///
/// Returns `None` for values whose location is still to be drawn.
pub fn start_location<'d>(
    definition: &'d Definition,
    options: &HashMap<&str, OptionValue>,
) -> Option<&'d StartLocation> {
    let Some(OptionValue::Text(key)) = options.get(START_OPTION) else {
        return None;
    };
    definition
        .start_locations
        .iter()
        .find(|location| location.key == *key)
}

/// Returns the key of the start location of a game.
///
/// A fixed location draws no random number. Fails when the random choice has
/// no location, or when the option names an unknown one.
pub fn draw_start(
    definition: &Definition,
    options: &HashMap<&str, OptionValue>,
    rng: &mut SeedRng,
) -> Result<String> {
    if options.get(START_OPTION) != Some(&OptionValue::Text(RANDOM_START.to_string())) {
        return start_location(definition, options)
            .map(|location| location.key.clone())
            .context("the start location does not exist");
    }
    let enabled: Vec<&StartLocation> = definition
        .start_locations
        .iter()
        .filter(|location| {
            options.get(random_option(&location.key).as_str()) == Some(&OptionValue::Integer(1))
        })
        .collect();
    enabled
        .get(rng.below(enabled.len()))
        .map(|location| location.key.clone())
        .context("Turn on a random start location.")
}

/// Returns the option values with the drawn start location.
pub fn with_start<'d>(
    options: &HashMap<&'d str, OptionValue>,
    start: &str,
) -> HashMap<&'d str, OptionValue> {
    let mut resolved = options.clone();
    resolved.insert(START_OPTION, OptionValue::Text(start.to_string()));
    resolved
}

/// Returns the world map position of a vehicle item in a game from a start location.
pub fn vehicle_place<'d>(
    definition: &'d Definition,
    vehicle: &Vehicle,
    start: &str,
) -> Option<&'d VehiclePlace> {
    let places = || {
        definition
            .vehicle_places
            .iter()
            .filter(|place| place.vehicle == *vehicle)
    };
    places()
        .find(|place| place.starts.iter().any(|key| key == start))
        .or_else(|| places().find(|place| place.starts.is_empty()))
}
