//! Presents retained command labels, list cells and selected resource previews.
//!
//! Fixed projection supplies encoded names and availability. Rendering shows
//! three rows from the [`ListScroll`] first visible row and updates text only
//! when its value changes. Target selection retains the list while hiding its hand. Item
//! rows use common inventory icon sprites and publish available stock beside names.

use super::{
    gil::GilValue, sample::MenuAge, CommandLabel, DigitSource, FocusWindow, FooterMark,
    FooterMarkKind, FooterRow, GroupMarker, LimitLevelIcon, LimitTint, LimitWindow, ListCell,
    ListCursor, ListDigits, ListField, ListIcon, WindowMotion, WindowPhase, CHANGE_ROW, DEFEND_ROW,
    LIMIT_WINDOW_HEIGHT,
};
use crate::art::{BattlePanelSprites, PanelPalette};
use crate::{
    combatant::{limit::LimitGauge, ActorIdentity},
    menu::{
        catalog::{EntryCost, SelectedAction},
        state::{CommandChoice, ListScroll, MenuChoices, MenuState},
    },
    presentation::{self, resources::DisplayedActor},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::UNLIMITED_USES;
use lifestream_ui::{
    animation::{UiAnimationToken, UiWindowRectAnimation},
    canvas::UiCanvas,
    geometry::{UiRectCoordinates, UiRectLowRes},
    resources::{FontColor, CURSOR_HAND_HEIGHT},
    text::mutable::UiTextRun,
    LifestreamUi, UiPointLowRes,
};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_formats::common::text::{Character, Field as FieldText, Text, TextColor};
use std::time::Duration;

/// Refreshes list content in [`Update`] before mutable text and transform publication.
///
/// List cells and group markers keep their content outside list and target
/// selection, so a closing list window shrinks with the rows it showed.
pub(crate) fn present(
    roots: Query<(&MenuState, &MenuChoices, &ListScroll, Option<&MenuAge>)>,
    catalog: Option<Res<ItemCatalog>>,
    mut labels: Query<
        (
            Option<&CommandLabel>,
            Option<&ListCell>,
            &mut UiTextRun,
            &mut Visibility,
        ),
        Without<ListCursor>,
    >,
    mut cursors: Query<(&ListCursor, &mut Visibility, &mut Transform), Without<UiTextRun>>,
    mut markers: Query<(&GroupMarker, &mut Visibility), (Without<UiTextRun>, Without<ListCursor>)>,
    windows: Query<(&FocusWindow, &WindowMotion)>,
) {
    let Ok((state, choices, scroll, age)) = roots.single() else {
        return;
    };
    let Some(catalog) = catalog else {
        return;
    };
    // A closing command window keeps the commands of the actor it opened for.
    let closing = windows.iter().any(|(window, motion)| {
        matches!(window, FocusWindow::Commands) && motion.phase == WindowPhase::Closing
    });
    let action = match state {
        MenuState::List { action, .. } | MenuState::Targets { action, .. } => Some(action),
        _ => None,
    };
    let selected = action.and_then(|action| {
        choices
            .list
            .cells
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|entry| entry.action == *action))
    });
    let columns = choices.list.columns;
    let first = scroll.first;
    let change = CommandChoice::Change { cell: 0 };
    let defend = CommandChoice::Defend { cell: 0 };
    for (command, cell, mut run, mut visibility) in &mut labels {
        if closing
            && command.is_some_and(|command| command.row != DEFEND_ROW && command.row != CHANGE_ROW)
        {
            continue;
        }
        let (text, color, visible) = if let Some(command) = command {
            // Change and Defend labels show their command names; grid labels show their cell.
            let choice = if command.row == CHANGE_ROW {
                Some(&change)
            } else if command.row == DEFEND_ROW {
                Some(&defend)
            } else {
                choices
                    .commands
                    .get(command.column * 4 + command.row)
                    .and_then(Option::as_ref)
            };
            // Coin (command 0x07) shows Throw (command 0x08) during its Throw phase.
            let id = choice.map(|choice| {
                if choice.id() == 0x07 && age.is_none_or(MenuAge::coin_throws) {
                    0x08
                } else {
                    choice.id()
                }
            });
            let name = id.and_then(|id| catalog.command_name(id));
            let mut text = name.map_or_else(Vec::new, |name| name.to_vec());
            // Limit (command 0x14) cycles its glyphs through the eight font palettes.
            if choice.is_some_and(|choice| choice.id() == 0x14) {
                text.insert(0, Character::TextColor(TextColor::Rainbow));
            }
            // Disabled commands, and Change in layouts that keep rows, draw in palette 0
            // instead of palette 7.
            let color = if choice.is_some_and(|choice| choices.disabled_commands.contains(choice))
                || (command.row == CHANGE_ROW && !choices.row_change)
            {
                FontColor::Normal
            } else {
                FontColor::White
            };
            (text, color, name.is_some())
        } else if let Some(cell) = cell {
            // A closing list window keeps the rows it showed. The rows refresh
            // while the window is still closed when a list opens again.
            if action.is_none() {
                continue;
            }
            let index = first
                .checked_mul(columns)
                .and_then(|index| index.checked_add(cell.index));
            let entry = index
                .and_then(|index| choices.list.cells.get(index))
                .and_then(Option::as_ref)
                .filter(|entry| match cell.field {
                    ListField::MagicName => columns == 3 && cell.index < 9,
                    ListField::SkillName => columns == 2 && cell.index < 6,
                    ListField::LimitName => {
                        columns == 1
                            && cell.index < 3
                            && matches!(entry.action, SelectedAction::Limit { .. })
                    }
                    ListField::SummonName => {
                        columns == 1
                            && cell.index < 3
                            && matches!(entry.action, SelectedAction::Summon { .. })
                    }
                    _ => {
                        columns == 1
                            && cell.index < 3
                            && matches!(
                                entry.action,
                                SelectedAction::Item { .. }
                                    | SelectedAction::Throw { .. }
                                    | SelectedAction::Control { .. }
                            )
                            && (!matches!(cell.field, ListField::Stock)
                                || matches!(entry.cost, EntryCost::Stock(_)))
                    }
                });
            let text = entry.map_or_else(Vec::new, |entry| match cell.field {
                // The count beside the colon draws with battle-window digits.
                ListField::Stock => Text::<FieldText>::from_str_lossy(":").text,
                _ => entry.label.clone(),
            });
            (
                text,
                if entry.is_some_and(|entry| entry.enabled) {
                    FontColor::White
                } else {
                    FontColor::Normal
                },
                entry.is_some(),
            )
        } else {
            continue;
        };
        if run.text.text != text {
            run.text.text = text;
        }
        if run.style.color != color {
            run.style.color = color;
        }
        visibility.set_if_neq(presentation::shown(visible));
    }
    for (marker, mut visibility) in &mut markers {
        if action.is_none() {
            continue;
        }
        let shown = columns == 3
            && first
                .checked_mul(columns)
                .and_then(|index| index.checked_add(marker.index))
                .and_then(|index| choices.list.cells.get(index))
                .and_then(Option::as_ref)
                .is_some_and(|entry| matches!(entry.cost, EntryCost::Mp { group: true, .. }));
        visibility.set_if_neq(presentation::shown(shown));
    }
    for (cursor, mut visibility, mut transform) in &mut cursors {
        let index = selected.filter(|_| {
            matches!(state, MenuState::List { .. }) && columns != 0 && columns == cursor.columns
        });
        visibility.set_if_neq(presentation::shown(index.is_some()));
        if let Some(index) = index {
            transform.translation.x = cursor.x + (index % columns) as f32 * cursor.spacing;
            // The hand sits two pixels below its row's label top.
            transform.translation.y = 28.0
                - (cursor.top + 2.0)
                - CURSOR_HAND_HEIGHT / 2.0
                - (index / columns).saturating_sub(first) as f32 * cursor.row_height;
        }
    }
}

/// Sizes the Limit window for the selecting actor's Limit count and shows its level icon in [`Update`].
///
/// The window is 25, 41 or 57 pixels tall for 1, 2 or 3 Limits, and the red interior
/// for that count shows. A count change replaces the window rectangle without animation.
/// The interior and the icon keep their visibility outside list and target selection.
pub(crate) fn limit_levels(
    mut commands: Commands,
    roots: Query<(&MenuState, &MenuChoices)>,
    mut windows: Query<(Entity, &mut LimitWindow)>,
    mut contents: Query<&mut Transform>,
    actors: Query<(&ActorIdentity, &LimitGauge)>,
    mut icons: Query<(&LimitLevelIcon, &mut Visibility), Without<LimitTint>>,
    mut tints: Query<(&LimitTint, &mut Visibility), Without<LimitLevelIcon>>,
) {
    let rows = roots.single().ok().map(|(_, choices)| {
        choices
            .list
            .cells
            .iter()
            .flatten()
            .filter(|entry| matches!(entry.action, SelectedAction::Limit { .. }))
            .count()
    });
    if let Some(rows) = rows.filter(|rows| (1..=3).contains(rows)) {
        for (entity, mut window) in &mut windows {
            if window.rows == rows {
                continue;
            }
            window.rows = rows;
            // The window record height is 28, 44 or 60 = 12 + 16 * rows; the border
            // is 3 pixels shorter, so the drawn height is 9 + 16 * rows.
            let height = 9.0 + 16.0 * rows as f32;
            let rect = UiRectLowRes::new(80.0, 174.0, 136.0, height);
            commands
                .entity(entity)
                .insert(UiWindowRectAnimation::linear(
                    rect.logical_rect(),
                    rect.logical_rect(),
                    Duration::ZERO,
                    UiAnimationToken(0),
                    window.z,
                ));
            // Content offsets start from the center of the spawned window. Moving the
            // content by half the height change keeps it at the top edge; Bevy UI Y
            // points up.
            if let Ok(mut content) = contents.get_mut(window.content) {
                content.translation.y = (height - LIMIT_WINDOW_HEIGHT) / 2.0;
            }
        }
    }
    // A closing Limit window keeps its interior and level icon.
    let listing = roots.single().ok().is_some_and(|(state, _)| {
        matches!(state, MenuState::List { .. } | MenuState::Targets { .. })
    });
    if !listing {
        return;
    }
    for (tint, mut visibility) in &mut tints {
        let shown = if rows == Some(tint.rows) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
    }
    let actor = roots.single().ok().and_then(|(state, _)| match state {
        MenuState::List { actor, .. } | MenuState::Targets { actor, .. } => Some(actor),
        _ => None,
    });
    let level = actor.and_then(|actor| {
        actors
            .iter()
            .find(|(identity, _)| identity.id == *actor)
            .map(|(_, gauge)| gauge.level.index())
    });
    for (icon, mut visibility) in &mut icons {
        let shown = if level == Some(icon.level) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
    }
}

/// Refreshes Item row icons in [`Update`] from the retained inventory projection.
///
/// The icons keep their sprites outside list and target selection.
pub(crate) fn icons(
    mut commands: Commands,
    mut ui: LifestreamUi,
    roots: Query<(&MenuState, &MenuChoices, &ListScroll)>,
    mut icons: Query<(Entity, &mut ListIcon, &RenderLayers, Option<&Children>)>,
) {
    let Ok((state, choices, scroll)) = roots.single() else {
        return;
    };
    if choices.list.columns != 1 {
        return;
    }
    // A closing Item window keeps the icons it showed.
    if !matches!(state, MenuState::List { .. } | MenuState::Targets { .. }) {
        return;
    }
    // One column makes the first visible row the first visible cell.
    let first = scroll.first;
    for (entity, mut icon, layer, children) in &mut icons {
        let item = first
            .checked_add(icon.row)
            .and_then(|index| choices.list.cells.get(index))
            .and_then(Option::as_ref)
            .and_then(|entry| match &entry.action {
                SelectedAction::Item { item, .. } | SelectedAction::Throw { item } => Some(item),
                _ => None,
            });
        if icon.shown.as_ref() == item {
            continue;
        }
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        if let Some(item) = item {
            let sprite = ui.gui.shop_icons.item(item).clone();
            let canvas = UiCanvas::new_child(layer.clone(), 0.0, entity);
            ui.atlas_sprite(
                &mut commands,
                &canvas,
                &sprite,
                UiPointLowRes::new(0.0, 0.0),
                0.0,
            );
        }
        icon.shown = item.cloned();
    }
}

/// Refreshes list digits and footer marks in [`Update`] from the projected list.
///
/// The footer shows the selected entry's MP cost beside the actor's current MP.
/// Its use count rows show only for nonzero counts: Magic lists All uses and
/// Quadra Magic uses, Summon lists remaining uses and Quadra Magic uses, and an
/// unlimited count shows its marker. Item rows show available units in two slots.
/// Every value except the Gil values keeps its digits outside list and target selection.
pub(crate) fn digits(
    mut commands: Commands,
    mut ui: LifestreamUi,
    sprites: Res<BattlePanelSprites>,
    catalog: Option<Res<ItemCatalog>>,
    roots: Query<(&MenuState, &MenuChoices, &ListScroll)>,
    actors: Query<(&ActorIdentity, &DisplayedActor)>,
    mut numbers: Query<(Entity, &mut ListDigits, &RenderLayers, Option<&Children>)>,
    mut marks: Query<(&FooterMark, &mut Visibility, Option<&mut UiTextRun>)>,
) {
    let Ok((state, choices, scroll)) = roots.single() else {
        return;
    };
    let actor = match state {
        MenuState::List { actor, .. } | MenuState::Targets { actor, .. } => Some(actor),
        _ => None,
    };
    let action = match state {
        MenuState::List { action, .. } | MenuState::Targets { action, .. } => Some(action),
        _ => None,
    };
    let selected = action.and_then(|action| {
        choices
            .list
            .cells
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|entry| entry.action == *action))
    });
    let columns = choices.list.columns;
    let first = scroll.first;
    let entry = selected
        .and_then(|index| choices.list.cells.get(index))
        .and_then(Option::as_ref);
    let mp = actor.and_then(|actor| {
        actors
            .iter()
            .find(|(identity, _)| identity.id == *actor)
            .map(|(_, displayed)| u32::from(displayed.snapshot.vitals.mp))
    });
    // Rows: the count, or None to hide it; unlimited counts show the marker instead.
    let uses = |row: &FooterRow| -> Option<u8> {
        let count = match (entry.map(|entry| &entry.cost), row) {
            (Some(EntryCost::Mp { all, .. }), FooterRow::All) => *all,
            (Some(EntryCost::Mp { quadra, .. }), FooterRow::Quadra) => *quadra,
            (Some(EntryCost::Summon { uses, .. }), FooterRow::All) => *uses,
            (Some(EntryCost::Summon { quadra, .. }), FooterRow::Quadra) => *quadra,
            _ => 0,
        };
        (count != 0).then_some(count)
    };
    for (root, mut digits, layer, children) in &mut numbers {
        // A closing list window keeps its counts and footer digits.
        if action.is_none() && !matches!(digits.source, DigitSource::Gil(_)) {
            continue;
        }
        let value = match &digits.source {
            DigitSource::Stock(row) => first
                .checked_mul(columns)
                .and_then(|index| index.checked_add(*row))
                .filter(|_| columns == 1)
                .and_then(|index| choices.list.cells.get(index))
                .and_then(Option::as_ref)
                .and_then(|entry| match entry.cost {
                    EntryCost::Stock(count) => Some((
                        u32::from(count),
                        if entry.enabled {
                            PanelPalette::Healthy
                        } else {
                            PanelPalette::Chosen
                        },
                    )),
                    _ => None,
                }),
            DigitSource::Cost => entry.and_then(|entry| match entry.cost {
                EntryCost::Mp { points, .. } | EntryCost::Summon { points, .. } => {
                    Some((u32::from(points), PanelPalette::Healthy))
                }
                _ => None,
            }),
            DigitSource::Mp => mp.map(|mp| (mp, PanelPalette::Healthy)),
            DigitSource::Uses(row) => uses(row)
                .filter(|count| *count != UNLIMITED_USES)
                .map(|count| (u32::from(count), PanelPalette::Healthy)),
            DigitSource::Gil(value) => match state {
                MenuState::Gil { amount, .. } => Some((
                    match value {
                        GilValue::Selected => *amount,
                        GilValue::Remaining => choices.gil.saturating_sub(*amount),
                        GilValue::Total => choices.gil,
                    },
                    PanelPalette::Healthy,
                )),
                _ => None,
            },
        };
        if digits.shown == value {
            continue;
        }
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        if let Some((number, palette)) = &value {
            let Some(glyphs) = sprites.digits.get(palette).map(|art| &art.low) else {
                continue;
            };
            let canvas = UiCanvas::new_child(layer.clone(), 0.0, root);
            // Ten slots exceed every u32 value, so the clamp computes in u64.
            let number = u32::try_from(10u64.saturating_pow(digits.slots) - 1)
                .map_or(*number, |limit| (*number).min(limit));
            // Leading zero slots stay empty and keep their spacing; the last digit always draws.
            for slot in 0..digits.slots {
                let divisor = 10u32.pow(digits.slots - 1 - slot);
                if number / divisor == 0 && divisor != 1 {
                    continue;
                }
                if let Some(glyph) = glyphs.get(((number / divisor) % 10) as usize) {
                    ui.atlas_sprite(
                        &mut commands,
                        &canvas,
                        glyph,
                        UiPointLowRes::new(slot as f32 * 7.0, 0.0),
                        0.0,
                    );
                }
            }
        }
        digits.shown = value;
    }
    for (mark, mut visibility, run) in &mut marks {
        if action.is_none() {
            continue;
        }
        let count = uses(&mark.row);
        let shown = match mark.kind {
            FooterMarkKind::Label | FooterMarkKind::Times => count.is_some(),
            FooterMarkKind::Unlimited => count == Some(UNLIMITED_USES),
        };
        visibility.set_if_neq(presentation::shown(shown));
        if let (Some(mut run), Some(catalog)) = (run, catalog.as_ref()) {
            // Command names 0x0e ("All:") and 0x0f ("4x:") caption the All and
            // Quadra Magic rows.
            let id = match mark.row {
                FooterRow::All => 0x0e,
                FooterRow::Quadra => 0x0f,
            };
            let text = catalog
                .command_name(id)
                .map_or_else(Vec::new, <[_]>::to_vec);
            if run.text.text != text {
                run.text.text = text;
            }
        }
    }
}
