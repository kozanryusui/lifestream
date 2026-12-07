//! Resolves native IDs to the names that decompiled sources show in comments.
//!
//! Sources keep native IDs. The decompilers append `# <name>` to a value
//! whose ID has a name, so that a reader sees what the ID selects. The
//! compilers ignore the comments, so a comment can be stale after an edit of
//! the ID until the next decompile.
//!
//! | Table | Source of the names |
//! | --- | --- |
//! | Attacks | Scene attack names, else the `kernel2.bin` skill names |
//! | Inventory | `kernel2.bin` item, weapon, armor, and accessory names, by inventory ID |
//! | Materia | `kernel2.bin` materia names |
//! | Enemies | Scene enemy names |
//! | Formations | The enemies of the formation, such as `Guard Hound x2` |
//! | Commands | `kernel2.bin` command names |
//! | Fields | `field/maplist` |
//! | Music tracks | `music/music.idx`; music ID `N` is entry `N - 1` |
//! | Movies | The movie table of [`movie_entry`]; IDs from `0x14` name the movie of each disc |
//!
//! IDs whose catalog file carries the ID as its name give the file path
//! instead: [`sound_file`], [`stage_folder`], and [`camera_program`].

use crate::asset::battle::enemy::field_text;
use crate::asset::battle::table_entry;
use crate::lang::text::decode_battle;

use anyhow::{Context, Result};
use lifestream_formats::kernel::kernel1::raw::KernelFile;
use lifestream_formats::kernel::TextArchive;
use lifestream_formats::scene_file::SceneFile;
use lifestream_formats::MapList;
use lifestream_types::{movie_entry, MovieId};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeMap;

/// `kernel2.bin` table of the skill names, indexed by attack ID.
const SKILL_NAMES: usize = 9;
/// Inventory name tables in inventory ID order: items, weapons, armor, accessories.
const INVENTORY_TABLES: [(usize, usize); 4] = [(10, 128), (11, 128), (12, 32), (13, 32)];
/// `kernel2.bin` table of the materia names and its entry count.
const MATERIA_TABLE: (usize, usize) = (14, 96);
/// `kernel2.bin` table of the command names and its entry count.
const COMMAND_TABLE: (usize, usize) = (8, 32);
/// First movie ID that selects a movie of the current disc.
const FIRST_DISC_MOVIE: u8 = 0x14;

/// Names of the native IDs, for source comments. Empty tables give no comments.
#[derive(Default)]
pub struct Names {
    /// Attack names by attack ID.
    pub attacks: BTreeMap<u16, String>,
    /// Item, weapon, armor, and accessory names by inventory ID, 0 to 319.
    pub inventory: Vec<String>,
    /// Materia names by materia ID.
    pub materia: Vec<String>,
    /// Enemy names by enemy ID.
    pub enemies: BTreeMap<u16, String>,
    /// Enemy lists by formation ID.
    pub formations: Vec<String>,
    /// Command names by command ID.
    pub commands: Vec<String>,
    /// Field names by field ID; empty for names built with [`Names::new`].
    pub fields: Vec<String>,
    /// Track names by music ID minus 1; empty for names built with [`Names::new`].
    pub tracks: Vec<String>,
}

/// Returns the text of a name for a comment: on a single line, without surrounding spaces.
fn single_line(text: &str) -> String {
    text.replace('\n', " ").trim().to_string()
}

/// Returns the comment text of a `kernel2.bin` name, without the red window control.
fn display(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xF8, 0x02]).unwrap_or(bytes);
    single_line(&decode_battle(bytes).unwrap_or_default())
}

/// Returns the names of the first `count` entries of a `kernel2.bin` table.
fn table_names(texts: &TextArchive, table: usize, count: usize) -> Vec<String> {
    let bytes = texts
        .tables
        .get(table)
        .map(Vec::as_slice)
        .unwrap_or_default();
    (0..count)
        .map(|index| table_entry(bytes, index).map(display).unwrap_or_default())
        .collect()
}

impl Names {
    /// Returns the names of the stock scene, kernel, and text data.
    pub fn new(scene: &SceneFile, kernel: &KernelFile, texts: &TextArchive) -> Self {
        let mut names = Names::default();
        let skills = texts
            .tables
            .get(SKILL_NAMES)
            .map(Vec::as_slice)
            .unwrap_or_default();
        for id in 0..kernel.attacks.len() {
            if let (Ok(id), Some(entry)) = (u16::try_from(id), table_entry(skills, id)) {
                names.attacks.insert(id, display(entry));
            }
        }
        for collection in &scene.collections {
            for (id, field) in collection.attack_ids.iter().zip(&collection.attack_names) {
                let text = single_line(&field_text(field).unwrap_or_default());
                if *id != 0xFFFF && !text.is_empty() {
                    names.attacks.insert(*id, text);
                }
            }
            for (id, enemy) in collection.enemy_ids.iter().zip(&collection.enemies) {
                if *id != 0xFFFF {
                    names.enemies.insert(
                        *id,
                        single_line(&field_text(&enemy.name).unwrap_or_default()),
                    );
                }
            }
        }
        for collection in &scene.collections {
            for slots in &collection.formations {
                // Counts each enemy name in order of its first slot.
                let mut counts: Vec<(String, usize)> = Vec::new();
                for slot in slots.iter().filter(|slot| slot.enemy_id != 0xFFFF) {
                    let name = names
                        .enemies
                        .get(&slot.enemy_id)
                        .cloned()
                        .unwrap_or_default();
                    match counts.iter_mut().find(|(known, _)| *known == name) {
                        Some((_, count)) => *count += 1,
                        None => counts.push((name, 1)),
                    }
                }
                let list: Vec<String> = counts
                    .into_iter()
                    .filter(|(name, _)| !name.is_empty())
                    .map(|(name, count)| match count {
                        1 => name,
                        _ => format!("{name} x{count}"),
                    })
                    .collect();
                names.formations.push(list.join(", "));
            }
        }
        for (table, count) in INVENTORY_TABLES {
            names.inventory.extend(table_names(texts, table, count));
        }
        names.materia = table_names(texts, MATERIA_TABLE.0, MATERIA_TABLE.1);
        names.commands = table_names(texts, COMMAND_TABLE.0, COMMAND_TABLE.1);
        names
    }

    /// Returns the names of the stock data of `vfs`.
    pub fn load(vfs: &VFS) -> Result<Self> {
        let scene =
            SceneFile::from_packed(&vfs.get(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?)?;
        let kernel = KernelFile::from_packed(
            &vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?,
        )?;
        let texts = TextArchive::from_compressed(
            &vfs.get(VFSPath::from("ff7/data/lang-en/kernel/kernel2.bin"))?,
        )?;
        let mut names = Self::new(&scene, &kernel, &texts);
        let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
        names.fields = maplist.fields.iter().map(|name| name.to_string()).collect();
        let tracks = String::from_utf8(vfs.get(VFSPath::from("ff7/data/music/music.idx"))?)
            .context("music.idx is not UTF-8")?;
        names.tracks = tracks
            .split_terminator("\r\n")
            .map(str::to_string)
            .collect();
        Ok(names)
    }

    /// Returns the name of an attack ID.
    pub fn attack(&self, id: u16) -> Option<&str> {
        self.attacks.get(&id).map(String::as_str)
    }

    /// Returns the name of an inventory ID.
    pub fn item(&self, id: u16) -> Option<&str> {
        self.inventory.get(usize::from(id)).map(String::as_str)
    }

    /// Returns the name of a materia ID.
    pub fn materia(&self, id: u32) -> Option<&str> {
        let index = usize::try_from(id).ok()?;
        self.materia.get(index).map(String::as_str)
    }

    /// Returns the name of an enemy ID.
    pub fn enemy(&self, id: u16) -> Option<&str> {
        self.enemies.get(&id).map(String::as_str)
    }

    /// Returns the enemy list of a formation ID.
    pub fn formation(&self, id: u16) -> Option<&str> {
        self.formations.get(usize::from(id)).map(String::as_str)
    }

    /// Returns the name of a command ID.
    pub fn command(&self, id: u16) -> Option<&str> {
        self.commands.get(usize::from(id)).map(String::as_str)
    }

    /// Returns the name of a field ID.
    pub fn field(&self, id: u16) -> Option<&str> {
        self.fields.get(usize::from(id)).map(String::as_str)
    }

    /// Returns the track name of a music ID; music ID 0 has no track.
    pub fn track(&self, id: u16) -> Option<&str> {
        let index = usize::from(id).checked_sub(1)?;
        self.tracks.get(index).map(String::as_str)
    }
}

/// Returns the movie files of a movie ID: one name, or `disc N name` for each disc that has the movie.
pub fn movie(id: u8) -> Option<String> {
    let files: Vec<String> = match id < FIRST_DISC_MOVIE {
        true => movie_entry(&MovieId { disc: 1, id })
            .map(|entry| entry.file.to_string())
            .into_iter()
            .collect(),
        false => (1..=3)
            .filter_map(|disc| {
                movie_entry(&MovieId { disc, id })
                    .map(|entry| format!("disc {disc} {}", entry.file))
            })
            .collect(),
    };
    (!files.is_empty()).then(|| files.join(", "))
}

/// Returns the catalog file of a sound ID, or `None` for 0.
pub fn sound_file(id: u32) -> Option<String> {
    (id != 0).then(|| format!("sound/{id:03}.wav"))
}

/// Returns the catalog folder of a battle stage ID.
pub fn stage_folder(id: u32) -> String {
    format!("models/stage/stage_{id:02}")
}

/// Returns the location of a battle camera ID in the camera banks, or `None` for `0xFFFF`.
pub fn camera_program(id: u32) -> Option<String> {
    (id != 0xFFFF).then(|| format!("battle/cameras camera {id}"))
}

/// Returns the comment ` # <name>`, or an empty text when the name is absent or empty.
pub fn comment(name: Option<&str>) -> String {
    match name {
        Some(name) if !name.is_empty() => format!(" # {name}"),
        _ => String::new(),
    }
}

/// Returns the comment ` # <name>, <name>` for a list of IDs, or an empty text when no ID has a name.
pub fn list_comment<'a>(names: impl IntoIterator<Item = Option<&'a str>>) -> String {
    let known: Vec<&str> = names
        .into_iter()
        .flatten()
        .filter(|name| !name.is_empty())
        .collect();
    match known.is_empty() {
        true => String::new(),
        false => format!(" # {}", known.join(", ")),
    }
}
