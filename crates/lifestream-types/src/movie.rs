//! Movie identifiers that scripts select and the movie table that maps them to files.

mod catalog;

pub use catalog::{movie_entry, movie_path, MovieEntry, MoviePlayback};

/// Identifies a movie by disc and movie number.
///
/// Movie numbers below `0x14` select the same movie on every disc; higher
/// numbers select a movie of `disc`. [`movie_entry`] maps the identifier to
/// files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovieId {
    /// Disc number from 1 through 3 at selection time.
    pub disc: u8,
    /// Movie number that the script selected.
    pub id: u8,
}
