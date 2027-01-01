//! Moves the selection, changes values and closes the option list.

use super::{
    render::VISIBLE_ROWS, OptionList, OptionListCancel, OptionListEvent, OptionListEventKind,
    OptionListScreen, OptionListStack, OptionListValue,
};
use crate::input::MenuInput;
use crate::text_entry::{self, TextEntry, TextEntryFinished};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::InputButton;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

use bevy::prelude::*;

/// Handles the input of the option list and the end of its text entry.
///
/// Skips in the update where the list opens, while the text entry is open
/// and in the update where it ends.
/// Cancel despawns the screen and reports [`OptionListEventKind::Closed`].
/// It opens the list below again, or else removes [`OptionList`], and the
/// hosts resume their input in the next update. On a list with
/// [`OptionListCancel::Report`] it reports
/// [`OptionListEventKind::Cancelled`] and keeps the list.
#[allow(clippy::too_many_arguments)]
pub(super) fn input(
    mut commands: Commands,
    mut ui: LifestreamUi,
    input: Res<MenuInput>,
    mut list: ResMut<OptionList>,
    mut screen: ResMut<OptionListScreen>,
    text_entry: Option<Res<TextEntry>>,
    mut finished: MessageReader<TextEntryFinished>,
    mut events: MessageWriter<OptionListEvent>,
    mut sounds: MessageWriter<PlaySound>,
    memory: Res<GameMemory>,
    mut stack: ResMut<OptionListStack>,
) {
    if screen.fresh {
        screen.fresh = false;
        return;
    }
    let (page, row) = (list.page, list.row);
    let owner = list.owner;
    let mut entry_ended = false;
    for TextEntryFinished(value) in finished.read() {
        entry_ended = true;
        screen.dirty = true;
        let Some(text) = value else {
            continue;
        };
        let Some(selected) = list
            .pages
            .get_mut(page)
            .and_then(|page| page.rows.get_mut(row))
        else {
            continue;
        };
        if let OptionListValue::Text { value, .. } = &mut selected.value {
            if value != text {
                *value = text.clone();
                events.write(OptionListEvent {
                    owner,
                    key: selected.key.clone(),
                    kind: OptionListEventKind::Changed,
                });
            }
        }
    }
    // The press that ended the entry must not act on the list as well.
    if entry_ended || text_entry.is_some() {
        return;
    }

    if input.was_pressed(InputButton::Cancel) && list.cancel == OptionListCancel::Report {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        events.write(OptionListEvent {
            owner,
            key: String::new(),
            kind: OptionListEventKind::Cancelled,
        });
        return;
    }
    if input.was_pressed(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        commands.entity(screen.screen.root).despawn();
        // The list below keeps its page and selection; inserting it again
        // draws its content again.
        match stack.0.pop() {
            Some((below_list, below_screen)) => {
                commands.insert_resource(below_list);
                commands.insert_resource(below_screen);
            }
            None => {
                commands.remove_resource::<OptionList>();
                commands.remove_resource::<OptionListScreen>();
            }
        }
        events.write(OptionListEvent {
            owner,
            key: String::new(),
            kind: OptionListEventKind::Closed,
        });
        return;
    }
    let Some(selected) = list.selected().cloned() else {
        return;
    };
    if input.was_pressed(InputButton::Ok) {
        match &selected.value {
            OptionListValue::Action | OptionListValue::Detail(_) => {
                sounds.write(PlaySound::menu(SoundEffect::Confirm));
                events.write(OptionListEvent {
                    owner,
                    key: selected.key,
                    kind: OptionListEventKind::Activated,
                });
            }
            OptionListValue::Text {
                value,
                max_len,
                charset,
            } => {
                sounds.write(PlaySound::menu(SoundEffect::Confirm));
                text_entry::open(
                    &mut commands,
                    &mut ui,
                    memory.memory.window_corner_colors(),
                    &selected.label,
                    value,
                    *max_len,
                    *charset,
                );
            }
            OptionListValue::Choice { .. } | OptionListValue::Range { .. } => {}
        }
        return;
    }

    for (button, kind) in [
        (InputButton::Switch, OptionListEventKind::Switched),
        (InputButton::Menu, OptionListEventKind::Menu),
    ] {
        if input.was_pressed(button) {
            events.write(OptionListEvent {
                owner,
                key: selected.key,
                kind,
            });
            return;
        }
    }

    let page_count = list.pages.len().max(1);
    let page_step = if input.was_pressed(InputButton::PagePrevious) {
        page_count - 1
    } else if input.was_pressed(InputButton::PageNext) {
        1
    } else {
        0
    };
    if page_step != 0 && page_count > 1 {
        list.page = (page + page_step) % page_count;
        list.row = list
            .pages
            .get(list.page)
            .and_then(|page| page.shown_rows().first().copied())
            .unwrap_or(0);
        screen.top = 0;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return;
    }

    // Hidden rows are skipped; the position counts shown rows only.
    let shown = list
        .pages
        .get(page)
        .map(|page| page.shown_rows())
        .unwrap_or_default();
    let count = shown.len();
    // The tracker uses tabs at the root and a scrolling list in each detail view.
    if page_count == 1 && count > VISIBLE_ROWS {
        let top = if input.was_pressed_or_repeated(InputButton::PagePrevious) {
            Some(screen.top.saturating_sub(VISIBLE_ROWS))
        } else if input.was_pressed_or_repeated(InputButton::PageNext) {
            Some((screen.top + VISIBLE_ROWS).min(count - VISIBLE_ROWS))
        } else {
            None
        };
        if let Some(top) = top {
            let position = shown.iter().position(|index| *index == row).unwrap_or(0);
            if let Some(next) = shown.get(top + position.saturating_sub(screen.top)) {
                if list.row != *next {
                    list.row = *next;
                    screen.top = top;
                    sounds.write(PlaySound::menu(SoundEffect::Cursor));
                }
            }
            return;
        }
    }
    let vertical = if input.was_pressed_or_repeated(InputButton::Up) {
        count.saturating_sub(1)
    } else if input.was_pressed_or_repeated(InputButton::Down) {
        1
    } else {
        0
    };
    if vertical != 0 && count > 1 {
        let position = shown.iter().position(|index| *index == row).unwrap_or(0);
        list.row = shown
            .get((position + vertical) % count)
            .copied()
            .unwrap_or(row);
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return;
    }

    let horizontal: i64 = if input.was_pressed_or_repeated(InputButton::Left) {
        -1
    } else if input.was_pressed_or_repeated(InputButton::Right) {
        1
    } else {
        return;
    };
    let changed = match &selected.value {
        OptionListValue::Choice { values, selected } => {
            let next = if horizontal < 0 {
                selected.saturating_sub(1)
            } else {
                (selected + 1).min(values.len().saturating_sub(1))
            };
            (next != *selected).then(|| OptionListValue::Choice {
                values: values.clone(),
                selected: next,
            })
        }
        OptionListValue::Range {
            min,
            max,
            step,
            value,
            min_label,
        } => {
            let next = value.saturating_add(horizontal * step).clamp(*min, *max);
            (next != *value).then_some(OptionListValue::Range {
                min: *min,
                max: *max,
                step: *step,
                value: next,
                min_label: min_label.clone(),
            })
        }
        OptionListValue::Text { .. } | OptionListValue::Action | OptionListValue::Detail(_) => None,
    };
    let Some(value) = changed else {
        return;
    };
    if let Some(row) = list
        .pages
        .get_mut(page)
        .and_then(|page| page.rows.get_mut(row))
    {
        row.value = value;
    }
    sounds.write(PlaySound::menu(SoundEffect::Cursor));
    events.write(OptionListEvent {
        owner,
        key: selected.key,
        kind: OptionListEventKind::Changed,
    });
}
