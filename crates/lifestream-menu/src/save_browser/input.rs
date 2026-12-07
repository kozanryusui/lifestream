//! Browser input navigates bounded file and slot selections and requests operations.

use super::state::{BrowserMode, CarryOver};
use super::state::{Page, Phase, Preview, SaveBrowser, Scroll, SlotList};
use super::{carry_over, confirmation, SaveBrowserOutcome};
use crate::input::MenuInput;
use lifestream_app::game::save::NativeWriteRequest;
use lifestream_app::player_input::InputButton;
use lifestream_localization::Localization;
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::prelude::*;
use lifestream_state::{CarryOverSelection, FF7Memory};
use log::warn;
use std::mem;

/// Consumes semantic browser input during Update after clocks advance and before rendering.
pub(super) fn input(
    input: Res<MenuInput>,
    mut browser: ResMut<SaveBrowser>,
    mut sounds: MessageWriter<PlaySound>,
    mut writes: MessageWriter<NativeWriteRequest>,
    mut outcomes: MessageWriter<SaveBrowserOutcome>,
    text: Res<Localization>,
) {
    if browser.settled {
        return;
    }
    if confirmation::handle(&input, &mut browser, &mut sounds, &mut writes)
        || carry_over::handle(&input, &mut browser, &mut sounds)
    {
        return;
    }
    if !matches!(browser.phase, Phase::Browsing(_)) {
        return;
    }
    let mut sound = None;
    let phase = mem::replace(&mut browser.phase, Phase::Reading);
    browser.phase = match phase {
        Phase::Browsing(Page::Files) => {
            let previous = (browser.column, browser.row);
            if input.was_pressed_or_repeated(InputButton::Left) {
                browser.column = browser.column.saturating_sub(1);
            }
            if input.was_pressed_or_repeated(InputButton::Right) {
                browser.column = (browser.column + 1).min(4);
            }
            if input.was_pressed_or_repeated(InputButton::Up)
                || input.was_pressed_or_repeated(InputButton::Down)
            {
                browser.row ^= 1;
            }
            if previous != (browser.column, browser.row) {
                sound = Some(SoundEffect::Cursor);
                browser.dirty = true;
            }
            if input.was_pressed(InputButton::Cancel) {
                sound = Some(SoundEffect::Back);
                if browser.mode.is_save() {
                    outcomes.write(SaveBrowserOutcome::SaveClosed);
                    Phase::Hosted
                } else {
                    Phase::Closing { seconds: 0.0 }
                }
            } else if input.was_pressed(InputButton::Ok) {
                sound = Some(SoundEffect::Cursor);
                Phase::Reading
            } else {
                Phase::Browsing(Page::Files)
            }
        }
        Phase::Browsing(Page::Slots(mut list)) => {
            if !matches!(list.scroll, Scroll::Idle) {
                Phase::Browsing(Page::Slots(list))
            } else if input.was_pressed(InputButton::Cancel) {
                sound = Some(SoundEffect::Back);
                browser.dirty = true;
                Phase::Browsing(Page::Files)
            } else if input.was_pressed(InputButton::Ok) {
                if browser.mode.is_save() {
                    sound = Some(SoundEffect::Cursor);
                    browser.dirty = true;
                    Phase::ConfirmSave {
                        list,
                        yes: true,
                        seconds: 0.0,
                    }
                } else {
                    let new_game_plus = matches!(browser.mode, BrowserMode::NewGamePlus);
                    match list.previews.get(usize::from(list.first + list.row)) {
                        Some(Preview::Saved(preview)) if preview.checksum_valid => {
                            sound = Some(SoundEffect::Cursor);
                            match new_game_plus.then(|| load_source(&list)) {
                                None => Phase::Loading { list, seconds: 0.0 },
                                Some(Some(source)) => {
                                    browser.dirty = true;
                                    Phase::CarryOver(Box::new(CarryOver {
                                        list,
                                        source,
                                        selection: CarryOverSelection::default(),
                                        cursor: 0,
                                        view: None,
                                    }))
                                }
                                Some(None) => {
                                    sound = Some(SoundEffect::Error);
                                    browser.dirty = true;
                                    Phase::Feedback {
                                        page: Page::Slots(list),
                                        text: text.game.save.ruined.into(),
                                        seconds: 0.0,
                                    }
                                }
                            }
                        }
                        Some(Preview::Empty) => {
                            sound = Some(SoundEffect::Error);
                            Phase::Browsing(Page::Slots(list))
                        }
                        _ => {
                            sound = Some(SoundEffect::Error);
                            browser.dirty = true;
                            Phase::Feedback {
                                page: Page::Slots(list),
                                text: text.game.save.ruined.into(),
                                seconds: 0.0,
                            }
                        }
                    }
                }
            } else {
                let previous = (list.first, list.row);
                if input.was_pressed_or_repeated(InputButton::Up) {
                    if list.row > 0 {
                        list.row -= 1;
                    } else if list.first > 0 {
                        list.first -= 1;
                        list.scroll = Scroll::Up { seconds: 0.0 };
                    }
                } else if input.was_pressed_or_repeated(InputButton::Down) {
                    if list.row < 2 {
                        list.row += 1;
                    } else if list.first < 12 {
                        list.scroll = Scroll::Down { seconds: 0.0 };
                    }
                } else if input.was_pressed_or_repeated(InputButton::PagePrevious) {
                    list.first = list.first.saturating_sub(3);
                } else if input.was_pressed_or_repeated(InputButton::PageNext) {
                    list.first = (list.first + 3).min(12);
                }
                if previous != (list.first, list.row) || !matches!(list.scroll, Scroll::Idle) {
                    sound = Some(SoundEffect::Cursor);
                    browser.dirty = true;
                }
                Phase::Browsing(Page::Slots(list))
            }
        }
        other => other,
    };
    if let Some(sound) = sound {
        sounds.write(PlaySound::menu(sound));
    }
}

/// Decodes the selected New Game+ slot, or returns [`None`] when it does not load.
fn load_source(list: &SlotList) -> Option<FF7Memory> {
    let slot = list.selected_slot()?;
    let mut memory = FF7Memory::for_inspection();
    match memory.load_pc_save_slot(&list.save, &slot) {
        Ok(()) => Some(memory),
        Err(error) => {
            warn!("New Game+ source does not load: {error:#}");
            None
        }
    }
}
