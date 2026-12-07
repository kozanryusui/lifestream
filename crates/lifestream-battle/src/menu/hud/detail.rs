//! Builds and presents window 21, which lists party HP, MP or statuses during recipient selection.
//!
//! The window opens over the Magic or Item list while recipients are chosen
//! for an entry whose record selects a resource (see [`FocusWindow::Detail`]).
//! Each occupied party slot shows its name and either current and maximum HP
//! or MP with an underbar, or a cycling status name. The rows bind to their
//! actors through the party panel's components, so the panel systems draw the
//! names, digits and underbars; [`present`] draws the status names.
//!
//! Recipients that are dead draw red names and digits. Imprisoned recipients
//! keep their ordinary colors here, unlike the original, which also draws them
//! in palette 2.

use super::{
    bars::{BarResource, Underbar},
    panel::{PanelName, PanelSeparator, ResourceDigits, ResourceField},
    sample::MenuAge,
    FocusWindow, MenuScreen,
};
use crate::{
    art::{BattlePanelSprites, PanelCaption},
    combatant::{party::PartyMember, status::StatusSet, ActorIdentity, ActorSource},
    presentation::resources::DisplayedActor,
};
use lifestream_app::game::GameMemory;
use lifestream_localization::Localization;
use lifestream_ui::{
    draw::UiDrawTarget,
    geometry::{UiPointCoordinates, UiRectLowRes},
    gradient::{UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    handles::UiScreenHandle,
    resources::FontColor,
    text::mutable::UiTextRun,
    window::{UiWindowId, UiWindowSurface},
    LifestreamUi, UiPointLowRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::battle::action::ConditionDisplay;
use lifestream_formats::common::text::{Field as FieldText, Text};
use lifestream_formats::StatusEffect;

/// Marks a battle screen whose target-detail windows have been constructed.
#[derive(Component)]
pub(crate) struct DetailReady;

/// Binds a status name label of the target-detail window to its actor.
#[derive(Component)]
pub(crate) struct StatusName {
    /// Scene-owned actor whose displayed statuses supply the name.
    actor: Entity,
    /// [`StatusEffect::ALL`] index of the status the label shows, from 0 through 26.
    bit: u32,
    /// Menu age of the last periodic step; one step happens per eligible age.
    stepped: Option<u32>,
}

/// Constructs the HP, MP and status variants of window 21 in [`Last`] after the party panel.
///
/// Each variant is a [`FocusWindow::Detail`] at logical (80,178), 190 by 56,
/// drawn above the lists. Rows sit 16 logical pixels apart by party slot.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    game: Res<GameMemory>,
    sprites: Res<BattlePanelSprites>,
    screens: Query<Entity, (With<MenuScreen>, Without<DetailReady>)>,
    actors: Query<(Entity, &ActorIdentity, &PartyMember)>,
) {
    for screen in &screens {
        let handle = UiScreenHandle { root: screen };
        for condition in [
            ConditionDisplay::Hp,
            ConditionDisplay::Mp,
            ConditionDisplay::Status,
        ] {
            let window = ui.spawn_screen_window_with_colors(
                &mut commands,
                &handle,
                UiWindowId::Battle { depth: 3 },
                UiRectLowRes::new(80.0, 178.0, 190.0, 56.0),
                WindowMode::Normal,
                game.memory.window_corner_colors(),
                FocusWindow::Detail { condition },
            );
            let surface = &window.surface;
            let column = match condition {
                ConditionDisplay::Hp => (PanelCaption::Hp, 127.0),
                ConditionDisplay::Mp => (PanelCaption::Mp, 127.0),
                ConditionDisplay::Status => (PanelCaption::Status, 98.0),
            };
            for (caption, x) in [(PanelCaption::Name, 6.0), column] {
                for part in sprites.captions.get(&caption).into_iter().flatten() {
                    ui.atlas_sprite(
                        &mut commands,
                        surface,
                        &part.sprite,
                        UiPointLowRes::new(x + part.offset, 3.0),
                        1.0,
                    );
                }
            }
            for (actor, identity, member) in &actors {
                let ActorSource::Party { slot, .. } = &identity.source else {
                    continue;
                };
                let row = slot.index() as f32 * 16.0;
                let mut text = Text::<FieldText>::new();
                text.text = member.initial.name.clone();
                let name = ui.mutable_text(
                    &mut commands,
                    surface,
                    text,
                    FontColor::White,
                    UiPointLowRes::new(8.0, 8.0 + row),
                    1.0,
                    1.0,
                );
                commands.entity(name.root).insert(PanelName { actor });
                let (current, maximum, bar) = match condition {
                    ConditionDisplay::Hp => {
                        (ResourceField::Hp, ResourceField::HpMaximum, BarResource::Hp)
                    }
                    ConditionDisplay::Mp => {
                        (ResourceField::Mp, ResourceField::MpMaximum, BarResource::Mp)
                    }
                    ConditionDisplay::Status => {
                        let label = ui.mutable_label(
                            &mut commands,
                            surface,
                            "",
                            FontColor::Purple,
                            UiPointLowRes::new(102.0, 8.0 + row),
                            1.0,
                            1.0,
                        );
                        commands.entity(label.root).insert(StatusName {
                            actor,
                            bit: 0,
                            stepped: None,
                        });
                        continue;
                    }
                };
                // Digits sit two pixels below the name; the slash and maximum
                // follow the party panel's spacing from the current value.
                for (field, x) in [(current, 123.0), (maximum, 155.0)] {
                    spawn_digits(&mut commands, surface, actor, field, x, 10.0 + row);
                }
                let slash = ui.atlas_sprite(
                    &mut commands,
                    surface,
                    &sprites.slash,
                    UiPointLowRes::new(151.0, 10.0 + row),
                    1.0,
                );
                commands.entity(slash).insert(PanelSeparator { actor });
                let rectangles = [UiGradientRect::new(
                    0.0,
                    0.0,
                    60.0,
                    2.0,
                    UiGradientCorners::from_argb(0x80500000, 0x80500000, 0x80000000, 0x80000000),
                )];
                let fill = ui.gradient_rects(
                    &mut commands,
                    surface,
                    &rectangles,
                    UiGradientBlendMode::Opaque,
                    UiPointLowRes::new(123.0, 18.0 + row),
                    1.0,
                );
                commands.entity(fill).insert(Underbar {
                    actor,
                    kind: bar,
                    width: 60.0,
                    shown: None,
                });
            }
        }
        commands.entity(screen).insert(DetailReady);
    }
}

/// Spawns an actor-bound resource digit root whose first slot starts at window-local (`x`, `y`).
fn spawn_digits(
    commands: &mut Commands,
    surface: &UiWindowSurface,
    actor: Entity,
    field: ResourceField,
    x: f32,
    y: f32,
) {
    let root = commands
        .spawn((
            ResourceDigits {
                actor,
                field,
                shown: None,
            },
            Transform::from_translation(
                surface.top_left_position(UiPointLowRes::new(x, y).logical_point(), 1.0),
            ),
            Visibility::Inherited,
            surface.render_layers().clone(),
        ))
        .id();
    commands.entity(surface.content_root).add_child(root);
}

/// Cycles status names in [`Update`] from displayed statuses and the menu age.
///
/// A label steps to the next set listed bit in ascending order, wrapping after
/// bit 26, every 16 menu updates (when the 60 Hz age is a multiple of 16) and
/// at once when its bit is no longer set. A recipient without listed statuses
/// shows nothing.
pub(crate) fn present(
    roots: Query<&MenuAge>,
    actors: Query<&DisplayedActor>,
    mut labels: Query<(&mut StatusName, &mut UiTextRun)>,
    text: Res<Localization>,
) {
    let Ok(age) = roots.single() else {
        return;
    };
    for (mut label, mut run) in &mut labels {
        let Ok(displayed) = actors.get(label.actor) else {
            continue;
        };
        let listed = displayed.detail.intersection(&StatusSet::LISTED);
        let shown = |index: u32| {
            StatusEffect::ALL
                .get(index as usize)
                .is_some_and(|effect| listed.contains(effect))
        };
        let periodic = age.mutations & 0xf == 0 && label.stepped != Some(age.mutations);
        if !listed.is_empty() && (periodic || !shown(label.bit)) {
            // A listed status is set, so the scan ends within 27 steps.
            let mut bit = label.bit;
            loop {
                bit = (bit + 1) % 27;
                if shown(bit) {
                    break;
                }
            }
            label.bit = bit;
            if periodic {
                label.stepped = Some(age.mutations);
            }
        }
        let name = if listed.is_empty() {
            ""
        } else {
            text.game
                .battle
                .statuses
                .get(label.bit as usize)
                .copied()
                .unwrap_or("")
        };
        let text = Text::<FieldText>::from_str_lossy(name).text;
        if run.text.text != text {
            run.text.text = text;
        }
    }
}
