//! File-open completion decodes preview rows without restoring gameplay memory.
//!
//! New Game+ browsing lists only slots that qualify for a New Game+. Files
//! without such a slot show as missing, and a file's qualifying slots fill its
//! first rows.

use super::state::{BrowserMode, Page, Phase, Preview, SaveBrowser, Scroll, SlotList};
use lifestream_app::game::save::{NativeFileStatus, NativeSaveDirectory, NativeSaveFile};
use lifestream_app::game::{save::localize_loaded_save, GameMemory};
use lifestream_localization::Localization;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_randomizer_logic::save::SAVE_SECTION;

use anyhow::bail;
use bevy::prelude::*;
use lifestream_formats::{PcSave, SaveSelection};
use lifestream_state::{FF7Memory, PcSaveSlotIndex, SaveExtensionFile};
use log::warn;

/// Resolves a requested file through the filesystem owner after browser input.
pub(super) fn open_file(
    mut browser: ResMut<SaveBrowser>,
    directory: Res<NativeSaveDirectory>,
    mut sounds: MessageWriter<PlaySound>,
    localization: Res<Localization>,
    game: Res<GameMemory>,
) {
    if !matches!(browser.phase, Phase::Reading) {
        return;
    }
    let index = browser.row * 5 + browser.column;
    let new_game_plus = matches!(browser.mode, BrowserMode::NewGamePlus);
    browser.available = if new_game_plus {
        new_game_plus_availability(&directory)
    } else {
        directory.availability()
    };
    let result = NativeSaveFile::new(index).and_then(|file| {
        let saved = if browser.mode.is_save() {
            directory.read_for_save(&file)?
        } else if browser.available.get(usize::from(index)) == Some(&NativeFileStatus::Readable) {
            Some(directory.read(&file)?)
        } else {
            bail!("file {index} has no listed slots");
        };
        let extension = directory.read_extension(&file).unwrap_or_else(|error| {
            warn!("Save extension of file {index} ignored: {error:#}");
            SaveExtensionFile::default()
        });
        Ok((file, saved.is_some(), saved.unwrap_or_default(), extension))
    });
    browser.phase = match result {
        Ok((file, existed, save, extension)) => {
            let SaveSelection { first, row } = save.selection;
            let (first, row) =
                if !browser.mode.is_save() && !new_game_plus && first <= 12 && row <= 2 {
                    (first, row)
                } else {
                    (0, 0)
                };
            let (slots, previews) = if new_game_plus {
                qualifying_rows(&save, &extension, &game, &localization)
            } else {
                ((0..15).collect(), previews(&save, &game, &localization))
            };
            Phase::Browsing(Page::Slots(Box::new(SlotList {
                file,
                existed,
                save,
                extension,
                slots,
                previews,
                first,
                row,
                scroll: Scroll::Idle,
            })))
        }
        Err(error) => {
            warn!("Cannot open browser file {index}: {error:#}");
            sounds.write(PlaySound::menu(SoundEffect::Error));
            let text =
                if browser.available.get(usize::from(index)) == Some(&NativeFileStatus::Readable) {
                    localization.game.save.invalid_file
                } else {
                    localization.game.save.no_file
                };
            Phase::Feedback {
                page: Page::Files,
                text: text.into(),
                seconds: 0.0,
            }
        }
    };
    browser.dirty = true;
}

/// Decodes all previews after reading or successfully publishing a container.
///
/// A slot of a language with another text encoding shows default names and the
/// unknown location text.
pub(super) fn previews(
    save: &PcSave,
    game: &GameMemory,
    localization: &Localization,
) -> Vec<Preview> {
    (0..15)
        .map(|index| {
            let slot = PcSaveSlotIndex::new(index);
            match slot.and_then(|slot| {
                let preview = FF7Memory::pc_save_preview(save, &slot)?;
                Ok(preview.map(|mut preview| {
                    let mut memory = FF7Memory::for_inspection();
                    if memory.load_pc_save_slot(save, &slot).is_ok()
                        && localize_loaded_save(&mut memory, &game.initial_memory, localization)
                    {
                        let values = &mut preview.values;
                        values.location_text = *memory.current_location_name();
                        if let Some(record) = memory.character_snapshot(&values.lead_portrait) {
                            values.lead_name.fill(0xFF);
                            values.lead_name[..record.name.len()].copy_from_slice(&record.name);
                        }
                    }
                    preview
                }))
            }) {
                Ok(Some(preview)) => Preview::Saved(preview),
                Ok(None) => Preview::Empty,
                Err(error) => {
                    warn!("Save preview {index} is damaged: {error:#}");
                    Preview::Damaged
                }
            }
        })
        .collect()
}

/// Returns the qualifying slots of a container and their previews, padded to fifteen rows.
fn qualifying_rows(
    save: &PcSave,
    extension: &SaveExtensionFile,
    game: &GameMemory,
    localization: &Localization,
) -> (Vec<usize>, Vec<Preview>) {
    let slots: Vec<usize> = (0..15)
        .filter(|slot| qualifies(save, extension, *slot))
        .collect();
    let mut rows: Vec<Preview> = previews(save, game, localization)
        .into_iter()
        .enumerate()
        .filter(|(slot, _)| slots.contains(slot))
        .map(|(_, preview)| preview)
        .collect();
    rows.resize_with(15, || Preview::Empty);
    (slots, rows)
}

/// Reports whether a container slot loads and can start a New Game+.
///
/// A randomizer game, whose save extension holds the randomizer section,
/// does not qualify.
fn qualifies(save: &PcSave, extension: &SaveExtensionFile, slot: usize) -> bool {
    let Ok(index) = PcSaveSlotIndex::new(slot) else {
        return false;
    };
    let mut memory = FF7Memory::for_inspection();
    if memory.load_pc_save_slot(save, &index).is_err() {
        return false;
    }
    memory.load_save_extension(extension, save, &index);
    memory.qualifies_for_new_game_plus() && !memory.has_save_section(SAVE_SECTION)
}

/// Probes the ten files and marks readable only those with a qualifying slot.
pub(crate) fn new_game_plus_availability(
    directory: &NativeSaveDirectory,
) -> [NativeFileStatus; 10] {
    let mut available = directory.availability();
    for (index, status) in (0u8..).zip(available.iter_mut()) {
        if *status != NativeFileStatus::Readable {
            continue;
        }
        let Ok(file) = NativeSaveFile::new(index) else {
            *status = NativeFileStatus::Missing;
            continue;
        };
        let extension = directory.read_extension(&file).unwrap_or_else(|error| {
            warn!("Save extension of file {index} ignored: {error:#}");
            SaveExtensionFile::default()
        });
        let listed = directory
            .read(&file)
            .is_ok_and(|save| (0..15).any(|slot| qualifies(&save, &extension, slot)));
        if !listed {
            *status = NativeFileStatus::Missing;
        }
    }
    available
}
