//! Defines the randomizer items, locations and rules and evaluates them.
//!
//! The crate has no Bevy dependency. It serves the local generator, the
//! in-game tracker, the Archipelago client and `tools randomizer build`, so
//! all of them read the same definition and the same rules.
//!
//! | Module | Content |
//! | --- | --- |
//! | [`definition`] | Definition types and the embedded TOML files |
//! | [`rule`] | Rule expressions: parser and evaluation |
//! | [`logic`] | Reachable regions, events and locations of an item set |
//! | [`validate`] | Checks of keys, ids and references |
//! | [`export`] | JSON for the APWorld, with Rule Builder dicts |
//! | [`save`] | Randomizer state of a save |
//! | [`share`] | Share codes of seeds and options |
//! | [`rng`] | Reproducible random numbers of a seed |
//! | [`roster`] | Start roster from the party options |
//! | [`start_location`] | Start location from the start options |
//! | [`generate`] | Item placement of a seed |
//! | [`chain`] | Checks that lead to a location |
//! | [`preset`] | Option presets |
//! | [`patches`] | Embedded field patches |

pub mod chain;
pub mod definition;
pub mod export;
pub mod generate;
pub mod logic;
pub mod patches;
pub mod preset;
pub mod rng;
pub mod roster;
pub mod rule;
pub mod save;
pub mod share;
pub mod start_location;
pub mod validate;
