//! Holds the player-visible text that the game data files do not contain.
//!
//! The text has two parts:
//!
//! | Part | Source | Module |
//! |---|---|---|
//! | [`GameText`] | Text tables of the game executable, written by `tools gen ui-text` | [`game`] |
//! | [`LifestreamText`] | Text of Lifestream features that the original game does not have | [`lifestream`] |
//!
//! Text from the data files, such as kernel, scene and field dialog text,
//! stays with the loaders of those files. Every text is a Unicode string
//! that consumers encode to game text before glyph lookup.
//!
//! # Usage in lifestream
//!
//! Plugins that draw text call `init_resource::<Localization>()` and read
//! [`Localization`] when they build their entities.

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

pub mod game;
pub mod lifestream;

pub use game::GameText;
pub use lifestream::LifestreamText;

use bevy::prelude::Resource;
use lifestream_vfs::Language;

/// Text of the selected language.
///
/// Menu, battle and minigame plugins initialize the resource and read it
/// when they spawn text entities. The default holds the English text.
#[derive(Resource, Clone)]
pub struct Localization {
    /// Language of the text.
    pub language: Language,
    /// Text from the text tables of the game executable.
    pub game: &'static GameText,
    /// Text of Lifestream features that the original game does not have.
    pub lifestream: &'static LifestreamText,
}

impl Localization {
    /// Returns the text of `language`.
    pub fn new(language: &Language) -> Self {
        match language {
            Language::En => Self {
                language: Language::En,
                game: &game::en::GAME_TEXT,
                lifestream: &lifestream::en::LIFESTREAM_TEXT,
            },
            Language::Fr => Self {
                language: Language::Fr,
                game: &game::fr::GAME_TEXT,
                lifestream: &lifestream::fr::LIFESTREAM_TEXT,
            },
            Language::De => Self {
                language: Language::De,
                game: &game::de::GAME_TEXT,
                lifestream: &lifestream::de::LIFESTREAM_TEXT,
            },
            Language::Es => Self {
                language: Language::Es,
                game: &game::es::GAME_TEXT,
                lifestream: &lifestream::es::LIFESTREAM_TEXT,
            },
            Language::Ja => Self {
                language: Language::Ja,
                game: &game::ja::GAME_TEXT,
                lifestream: &lifestream::ja::LIFESTREAM_TEXT,
            },
        }
    }
}

impl Default for Localization {
    fn default() -> Self {
        Self::new(&Language::En)
    }
}
