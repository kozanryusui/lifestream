//! Parser for the FF7 music track list (`music.idx`).
//!
//! The file is a simple UTF-8 text list with one track name per line. The VM
//! uses numeric music IDs, while the actual files are addressed by these
//! symbolic names. Track IDs start at `1`, so index `0` stays empty for the
//! stop sentinel.

use crate::Parsable;

use anyhow::Result;
use log::debug;
use std::io::Read;

/// Mapping from FF7 music IDs to track names.
#[derive(Debug)]
pub struct TrackList {
    /// Raw lookup table indexed by FF7 music ID.
    id_to_name: Vec<Option<String>>,
}

impl TrackList {
    /// Iterates song identifiers and names in `music.idx` order.
    pub fn entries(&self) -> impl Iterator<Item = (u16, &str)> {
        self.id_to_name.iter().enumerate().filter_map(|(id, name)| {
            let id = u16::try_from(id).ok()?;
            Some((id, name.as_deref()?))
        })
    }

    /// Resolves one FF7 music ID to its track name.
    pub fn id_to_name(&self, id: u16) -> Option<&str> {
        self.id_to_name.get(id as usize).and_then(Option::as_deref)
    }
}

impl Parsable for TrackList {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("music.idx")
    }

    fn from_reader<R: Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut text = String::new();
        reader.read_to_string(&mut text)?;

        // Music ID 0 is reserved as the stop sentinel. The first music.idx line is ID 1.
        let mut id_to_name = vec![None];
        id_to_name.extend(text.lines().map(|line| Some(line.to_string())));

        debug!("loaded {} music track name mappings", id_to_name.len());

        Ok(Self { id_to_name })
    }
}
