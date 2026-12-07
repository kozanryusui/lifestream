//! Updates command visibility and projects the selected target each render frame.
//!
//! Focus remains authoritative on the battle root. Fixed steps open and close
//! windows with the original's integer size steps; the full-size window shows
//! through a centered clip rectangle of the current size. Projection reads presented
//! model points after transform propagation and updates cursor globals before
//! visibility propagation, keeping camera and actor movement in the same frame.
//! The same pass latches every actor's projected position in
//! [`ActorScreenPositions`]; directional recipient selection in the next
//! frame's menu input reads that latch, as the original copies the projected
//! actor positions once per visual frame before the menu input runs.

use super::{
    column_x, command_columns, sample::MenuAge, CommandCursor, CommandLabel, DefendCursor,
    FocusWindow, ListCursor, SideWindow, TargetCursor, WidthShift, WindowMotion, WindowPhase,
    COMMAND_WIDTHS,
};
use crate::{
    actor::{ActorAttachments, ModelPoints},
    camera::frame::BOTTOM_DROP,
    combatant::{ActorId, ActorIdentity},
    menu::state::{CommandChoice, MenuChoices, MenuState},
    party_switch::{PartySwitch, SwitchPhase},
    presentation,
    square::SquareRound,
    turn::clock::TimerHolds,
};
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::resource::ItemCatalog;
use lifestream_render::layer::SceneLayer;
use lifestream_ui::{
    animation::{UiAnimationToken, UiWindowRectAnimation},
    atlas::UiGlyphMaterial,
    camera::{UiFrame, UI_HEIGHT},
    clip::UiClipRect,
    geometry::{UiRectCoordinates, UiRectLowRes},
    resources::{CURSOR_HAND_HEIGHT, CURSOR_REFUSED_HEIGHT},
    window::UiWindow,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::battle::action::TargetScope;
use std::slice;
use std::time::Duration;

/// Reports whether menu focus, pause, a Battle Square round or the party switch prompt wants a window shown.
fn wanted(
    window: &FocusWindow,
    state: &MenuState,
    holds: &TimerHolds,
    square: bool,
    switch: bool,
    catalog: Option<&ItemCatalog>,
) -> bool {
    match window {
        // The command window stays open under the lists, the Gil window, the reels
        // and recipient selection until the command is submitted. A controlled
        // enemy's list has no command window.
        FocusWindow::Commands => match state {
            MenuState::Commands { .. }
            | MenuState::Gil { .. }
            | MenuState::Reels { .. }
            | MenuState::Slots { .. } => true,
            MenuState::List { action, .. } | MenuState::Targets { action, .. } => {
                action.choice() != CommandChoice::Control
            }
            _ => false,
        },
        FocusWindow::Change => matches!(
            state,
            MenuState::Commands {
                choice: CommandChoice::Change { .. },
                ..
            }
        ),
        FocusWindow::Defend => matches!(
            state,
            MenuState::Commands {
                choice: CommandChoice::Defend { .. },
                ..
            }
        ),
        FocusWindow::List { choice } => {
            // Throw and Manipulate control list their entries in the Item window.
            matches!(state, MenuState::List { action, .. } | MenuState::Targets { action, .. }
                if action.choice() == *choice
                    || (*choice == CommandChoice::Item
                        && matches!(action.choice(), CommandChoice::Throw | CommandChoice::Control)))
        }
        // Cancel and submission leave recipient selection and close the window.
        FocusWindow::Detail { condition } => {
            matches!(state, MenuState::Targets { action, .. }
                if catalog.and_then(|catalog| action.condition(catalog)).as_ref() == Some(condition))
        }
        FocusWindow::Gil => matches!(state, MenuState::Gil { .. }),
        FocusWindow::Reels => matches!(state, MenuState::Reels { .. } | MenuState::Slots { .. }),
        FocusWindow::Square => square,
        FocusWindow::PartySwitch => switch,
        FocusWindow::Pause => holds.paused,
    }
}

/// Opens and closes focus windows in [`FixedUpdate`] after the menu clocks advance.
///
/// Each fixed tick runs two 60 Hz menu steps. Opening adds a fifth of each full
/// dimension per step and completes when both exceed the full size. Closing removes
/// a quarter per step and completes when both drop below 1. A window that opened for
/// another menu actor closes before it opens again, so switching the selecting actor
/// closes and reopens the command window. The pause label shows and hides without steps.
pub(crate) fn animate(
    roots: Query<(
        &MenuState,
        &TimerHolds,
        Has<SquareRound>,
        Option<&PartySwitch>,
    )>,
    mut windows: Query<(&FocusWindow, &UiWindow, &mut WindowMotion)>,
    catalog: Option<Res<ItemCatalog>>,
) {
    let Ok((state, holds, square, switch)) = roots.single() else {
        return;
    };
    // Window 9 opens after the prompt's open delay.
    let switch = switch.is_some_and(|switch| matches!(switch.phase, SwitchPhase::Choice { .. }));
    let actor = match state {
        MenuState::Commands { actor, .. }
        | MenuState::List { actor, .. }
        | MenuState::Gil { actor, .. }
        | MenuState::Targets { actor, .. }
        | MenuState::Reels { actor, .. }
        | MenuState::Slots { actor, .. } => Some(actor),
        _ => None,
    };
    for (window, chrome, mut motion) in &mut windows {
        let wanted = wanted(window, state, holds, square, switch, catalog.as_deref());
        let full_width = chrome.width.round() as i32;
        let full_height = chrome.height.round() as i32;
        if matches!(window, FocusWindow::Pause) {
            motion.phase = if wanted {
                WindowPhase::Open
            } else {
                WindowPhase::Closed
            };
            continue;
        }
        for _ in 0..2 {
            let stale = !wanted || motion.owner.as_ref() != actor;
            match motion.phase {
                WindowPhase::Closed if wanted => {
                    // A window opens from 2 by 2 pixels.
                    motion.phase = WindowPhase::Opening;
                    motion.owner = actor.cloned();
                    motion.width = 2;
                    motion.height = 2;
                }
                WindowPhase::Opening | WindowPhase::Open if stale => {
                    motion.phase = WindowPhase::Closing;
                }
                _ => {}
            }
            match motion.phase {
                WindowPhase::Opening => {
                    motion.width += full_width / 5;
                    motion.height += full_height / 5;
                    if motion.width > full_width && motion.height > full_height {
                        motion.phase = WindowPhase::Open;
                    }
                    motion.width = motion.width.min(full_width);
                    motion.height = motion.height.min(full_height);
                }
                WindowPhase::Closing => {
                    motion.width -= full_width / 4;
                    motion.height -= full_height / 4;
                    if motion.width < 1 && motion.height < 1 {
                        motion.phase = WindowPhase::Closed;
                    }
                    motion.width = motion.width.max(1);
                    motion.height = motion.height.max(1);
                }
                _ => {}
            }
        }
    }
}

/// Presents window motion as visibility and clipping, and places the command hand, during [`Update`].
///
/// While the Switch button is held, every menu window except the pause label
/// hides with its hands, so the party panel under them shows completely; the
/// party panel is not a menu window and stays.
pub(crate) fn refresh(
    mut commands: Commands,
    input: Option<Res<PlayerInput>>,
    roots: Query<(&MenuState, Option<&MenuChoices>)>,
    mut windows: Query<(
        Entity,
        &FocusWindow,
        &WindowMotion,
        &mut Visibility,
        Option<&UiClipRect>,
    )>,
    mut cursors: Query<&mut Transform, (With<CommandCursor>, Without<FocusWindow>)>,
) {
    let Ok((state, choices)) = roots.single() else {
        return;
    };
    let switch = input
        .as_ref()
        .is_some_and(|input| input.is_held(InputButton::Switch));
    for (entity, window, motion, mut visibility, clip) in &mut windows {
        let peeked = switch && !matches!(window, FocusWindow::Pause);
        visibility.set_if_neq(presentation::shown(
            motion.phase != WindowPhase::Closed && !peeked,
        ));
        // The full-size window shows through a centered clip rectangle of the displayed size.
        let size = Vec2::new(motion.width as f32, motion.height as f32);
        let moving = !matches!(window, FocusWindow::Pause)
            && matches!(motion.phase, WindowPhase::Opening | WindowPhase::Closing);
        if moving {
            if clip.is_none_or(|clip| clip.size != size) {
                commands.entity(entity).insert(UiClipRect {
                    size,
                    offset: Vec2::ZERO,
                });
            }
        } else if clip.is_some() {
            commands.entity(entity).remove::<UiClipRect>();
        }
    }
    if let MenuState::Commands { choice, .. } = state {
        // Defend's window draws its own hand at row zero.
        let row = choices
            .and_then(|choices| {
                choices
                    .commands
                    .iter()
                    .position(|entry| entry.as_ref() == Some(choice))
            })
            .map_or(0.0, |index| (index % 4) as f32);
        for mut transform in &mut cursors {
            // Window-local Y points upward; authored cursor rows are twelve pixels apart downward.
            transform.translation.y = 28.0 - 7.0 - CURSOR_HAND_HEIGHT / 2.0 - 12.0 * row;
        }
    }
}

/// Hides window hands in [`Update`] after list and focus presentation while their window is not fully open.
///
/// The command hand also hides while another window, including Defend's, or
/// recipient selection owns focus, because the command window stays open under them.
pub(crate) fn hide_moving_hands(
    roots: Query<&MenuState>,
    windows: Query<&WindowMotion>,
    parents: Query<&ChildOf>,
    mut hands: Query<
        (
            &ChildOf,
            &mut Visibility,
            Has<ListCursor>,
            Has<CommandCursor>,
        ),
        Or<(With<CommandCursor>, With<DefendCursor>, With<ListCursor>)>,
    >,
) {
    // Defend's window has focus while the command window stays open beside it.
    let commands_focused = roots.iter().any(|state| {
        matches!(state, MenuState::Commands { choice, .. }
            if !matches!(choice, CommandChoice::Change { .. } | CommandChoice::Defend { .. }))
    });
    for (content, mut visibility, list, command) in &mut hands {
        // Hands sit under the window's content root, whose parent is the window.
        let open = parents
            .get(content.parent())
            .ok()
            .and_then(|window| windows.get(window.parent()).ok())
            .is_none_or(|motion| motion.phase == WindowPhase::Open);
        if !open || (command && !commands_focused) {
            visibility.set_if_neq(Visibility::Hidden);
        } else if !list {
            // List presentation sets list hands each frame; the other hands show with their window.
            visibility.set_if_neq(Visibility::Inherited);
        }
    }
}

/// Latched projected actor positions on the battle menu root.
///
/// [`latch_positions`] replaces it each render frame. Positions are
/// high-resolution screen pixels, X right and Y down: logical frame
/// coordinates times two, rounded. Actors without a projectable anchor are
/// absent.
#[derive(Component, Debug, Clone, Default)]
pub(crate) struct ActorScreenPositions {
    /// Actor identities with their projected anchor positions.
    pub actors: Vec<(ActorId, IVec2)>,
}

/// Returns the frame position of an actor's first attachment point.
///
/// The position is in logical frame pixels, X right and Y down. It is absent
/// when the actor has no presented attachment or the projection is not finite.
fn anchor_frame_position(
    camera: &Camera,
    transform: &GlobalTransform,
    attachments: &ActorAttachments,
    points: &ModelPoints,
) -> Option<Vec2> {
    let viewport = camera.logical_viewport_rect()?;
    let frame = UiFrame::new(viewport.size())?;
    let selector = attachments
        .selectors
        .first()
        .and_then(|selector| *selector)?;
    let anchor = points.presented.as_ref()?.get(selector)?.translation();
    let affine = transform.affine();
    let determinant = affine.matrix3.determinant();
    if !anchor.is_finite()
        || !affine.is_finite()
        || !determinant.is_finite()
        || determinant.abs() <= f32::EPSILON
        || !camera.clip_from_view().is_finite()
    {
        return None;
    }
    let position = camera.world_to_viewport(transform, anchor).ok()?;
    let position = frame.to_frame(position - viewport.min);
    position.is_finite().then_some(position)
}

/// Latches the projected positions of all actors in [`PostUpdate`] after presented model points publish.
pub(crate) fn latch_positions(
    mut commands: Commands,
    roots: Query<Entity, With<MenuState>>,
    actors: Query<(&ActorIdentity, &ActorAttachments, &ModelPoints)>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    let positions = camera.map_or_else(Vec::new, |(camera, transform, _)| {
        actors
            .iter()
            .filter_map(|(identity, attachments, points)| {
                let position = anchor_frame_position(camera, transform, attachments, points)?;
                // High-resolution screen pixels are two per logical pixel.
                let position = (position * 2.0).round();
                Some((
                    identity.id,
                    IVec2::new(position.x as i32, position.y as i32),
                ))
            })
            .collect()
    });
    for root in &roots {
        commands.entity(root).insert(ActorScreenPositions {
            actors: positions.clone(),
        });
    }
}

/// Top-left of the recipient hands under the battle lock in logical UI pixels,
/// Y downward: the high-resolution anchor `(64, 268)` at half scale.
const LOCKED_ANCHOR: Vec2 = Vec2::new(32.0, 134.0);

/// Projects recipient hands in [`PostUpdate`] after presented model points publish.
///
/// Missing or non-projectable attachments hide the cursor for that frame. Viewport
/// positions convert to logical frame coordinates through [`UiFrame`].
/// While [`TimerHolds::battle_locked`] is set, every recipient hand sits at
/// [`LOCKED_ANCHOR`] instead and alternates between the hand and the hand with a
/// red cross every eight 60 Hz menu ticks; the shadow stays below the hand's place.
///
/// A group selection shows a hand on one recipient at a time and moves it to
/// the next recipient every four 60 Hz menu ticks, a 15 Hz battle frame, so
/// the hands appear to blink over the whole group.
pub(crate) fn project(
    roots: Query<(&MenuState, &MenuChoices, &TimerHolds, Option<&MenuAge>)>,
    actors: Query<(&ActorIdentity, &ActorAttachments, &ModelPoints)>,
    cameras: Query<(&Camera, &GlobalTransform, &RenderLayers), With<Camera3d>>,
    mut cursors: Query<
        (
            &TargetCursor,
            &mut Transform,
            &mut GlobalTransform,
            &mut Visibility,
            &mut Mesh2d,
            &mut MeshMaterial2d<UiGlyphMaterial>,
            &Children,
        ),
        (With<TargetCursor>, Without<Camera3d>),
    >,
    mut shadows: Query<
        (&Transform, &mut GlobalTransform),
        (Without<TargetCursor>, Without<Camera3d>),
    >,
) {
    let battle_layer = RenderLayers::layer(SceneLayer::Battle.id());
    let camera = cameras
        .iter()
        .find(|(camera, _, layers)| camera.is_active && layers.intersects(&battle_layer));
    let (locked, refused) = roots.single().map_or((false, false), |(_, _, holds, age)| {
        let locked = holds.battle_locked();
        // Bit 8 of the 60 Hz menu age selects the hand with the red cross.
        (
            locked,
            locked && age.is_some_and(|age| age.mutations & 8 != 0),
        )
    });
    let targets = roots.single().ok().and_then(|(state, choices, ..)| {
        let MenuState::Targets { target, scope, .. } = state else {
            return None;
        };
        if matches!(scope, TargetScope::Group) {
            choices
                .targets
                .groups
                .iter()
                .find(|group| group.focus == *target)
                .map(|group| group.actors.as_slice())
        } else {
            Some(slice::from_ref(target))
        }
    });
    // Four 60 Hz menu ticks make a battle frame.
    let cycled = targets.filter(|targets| targets.len() > 1).map(|targets| {
        let age = roots
            .single()
            .ok()
            .and_then(|(.., age)| age)
            .map_or(0, |age| age.mutations / 4);
        age as usize % targets.len()
    });
    for (cursor, mut local, mut global, mut visibility, mut mesh, mut material, children) in
        &mut cursors
    {
        let position = (|| {
            if cycled.is_some_and(|shown| shown != cursor.index) && !locked {
                return None;
            }
            let target = targets?.get(cursor.index)?;
            let (camera, transform, _) = camera?;
            if locked {
                let viewport = camera.logical_viewport_rect()?;
                let frame = UiFrame::new(viewport.size())?;
                // The anchor is the hand's top-left; the placement below expects
                // the right edge and the vertical center: x + 24, y + 13 / 2.
                // The anchor sits above the command window and keeps its distance
                // to the window bottom; frame Y grows down, the shift is UI Y up.
                return Some(
                    LOCKED_ANCHOR
                        + Vec2::new(
                            24.0,
                            CURSOR_HAND_HEIGHT / 2.0 - frame.bottom_shift() + BOTTOM_DROP,
                        ),
                );
            }
            let (_, attachments, points) = actors
                .iter()
                .find(|(identity, ..)| identity.id == *target)?;
            anchor_frame_position(camera, transform, attachments, points)
        })();
        visibility.set_if_neq(presentation::shown(position.is_some()));
        let Some(position) = position else {
            continue;
        };
        let (face, offset) = if refused {
            // The taller quad shares the hand's top edge, so its center sits lower
            // by half the height difference; canvas Y is upward.
            (
                &cursor.refused,
                (CURSOR_HAND_HEIGHT - CURSOR_REFUSED_HEIGHT) / 2.0,
            )
        } else {
            (&cursor.hand, 0.0)
        };
        if mesh.0 != face.0 {
            mesh.0 = face.0.clone();
        }
        if material.0 != face.1 {
            material.0 = face.1.clone();
        }
        // The hand's right edge points at the presented attachment; canvas Y is upward.
        let base = Transform::from_xyz(
            position.x - 12.0,
            UI_HEIGHT - position.y,
            local.translation.z,
        );
        local.translation.x = base.translation.x;
        local.translation.y = base.translation.y + offset;
        *global = GlobalTransform::from(*local);
        // The shadow keeps its place below the hand for both quads.
        let base = GlobalTransform::from(base);
        for child in children.iter() {
            if let Ok((shadow, mut shadow_global)) = shadows.get_mut(child) {
                *shadow_global = base.mul_transform(*shadow);
            }
        }
    }
}

/// Places the Change or Defend window beside the command row that Left or Right left in [`Update`].
///
/// The window's top edge follows the row's twelve-pixel pitch, as the original
/// opens it at `0xa9 + row * 12`. Defend opens at the command window's right
/// edge, which depends on the column count.
pub(crate) fn side_rows(
    mut commands: Commands,
    roots: Query<(&MenuState, Option<&MenuChoices>)>,
    mut windows: Query<(Entity, &mut SideWindow)>,
) {
    let columns = roots
        .iter()
        .find_map(|(_, choices)| choices.map(|choices| command_columns(&choices.commands)))
        .unwrap_or(1);
    let Some((change, row)) = roots.iter().find_map(|(state, _)| match state {
        MenuState::Commands {
            choice: CommandChoice::Change { cell },
            ..
        } => Some((true, *cell % 4)),
        MenuState::Commands {
            choice: CommandChoice::Defend { cell },
            ..
        } => Some((false, *cell % 4)),
        _ => None,
    }) else {
        return;
    };
    for (entity, mut window) in &mut windows {
        if window.change != change || (window.row == row && window.columns == columns) {
            continue;
        }
        window.row = row;
        window.columns = columns;
        // Defend opens at the command window's right edge: x 72 + width - 8.
        let width = COMMAND_WIDTHS
            .get(columns - 1)
            .cloned()
            .unwrap_or(COMMAND_WIDTHS[0]);
        let x = if change { 24.0 } else { 72.0 + width - 8.0 };
        let rect = UiRectLowRes::new(x, 169.0 + 12.0 * row as f32, 56.0, 24.0);
        commands
            .entity(entity)
            .insert(UiWindowRectAnimation::linear(
                rect.logical_rect(),
                rect.logical_rect(),
                Duration::ZERO,
                UiAnimationToken(0),
                window.z,
            ));
    }
}

/// Sizes the command window for the selecting actor's column count in [`Update`].
///
/// The window keeps its left edge at x 72 and takes the width from
/// [`COMMAND_WIDTHS`]. A closing window keeps the width of the actor it opened
/// for. Command labels and the hand keep their top-left placement through
/// [`WidthShift`]; the hand also moves to the selected command's column.
pub(crate) fn command_widths(
    mut commands: Commands,
    roots: Query<(&MenuState, Option<&MenuChoices>)>,
    windows: Query<(
        Entity,
        &FocusWindow,
        &WindowMotion,
        &UiWindow,
        &Transform,
        Has<UiWindowRectAnimation>,
    )>,
    mut content: Query<
        (
            &mut Transform,
            &mut WidthShift,
            Option<&CommandLabel>,
            Has<CommandCursor>,
        ),
        Without<FocusWindow>,
    >,
) {
    let Ok((state, choices)) = roots.single() else {
        return;
    };
    let Some((entity, motion, window, transform, animating)) = windows
        .iter()
        .find(|(_, focus, ..)| matches!(focus, FocusWindow::Commands))
        .map(|(entity, _, motion, window, transform, animating)| {
            (entity, motion, window, transform, animating)
        })
    else {
        return;
    };
    let columns = choices.map_or(1, |choices| command_columns(&choices.commands));
    let width = COMMAND_WIDTHS
        .get(columns - 1)
        .cloned()
        .unwrap_or(COMMAND_WIDTHS[0]);
    if motion.phase != WindowPhase::Closing && !animating && window.width != width {
        let rect = UiRectLowRes::new(72.0, 170.0, width, 56.0);
        commands
            .entity(entity)
            .insert(UiWindowRectAnimation::linear(
                rect.logical_rect(),
                rect.logical_rect(),
                Duration::ZERO,
                UiAnimationToken(0),
                transform.translation.z,
            ));
    }
    // Content was placed for the one-column width; the window center moves right
    // by half of the extra width.
    let shift = -(window.width - COMMAND_WIDTHS[0]) / 2.0;
    let column = match state {
        MenuState::Commands { choice, .. } => choices
            .and_then(|choices| {
                choices
                    .commands
                    .iter()
                    .position(|entry| entry.as_ref() == Some(choice))
            })
            .map_or(0, |index| index / 4),
        _ => 0,
    };
    for (mut transform, mut applied, label, hand) in &mut content {
        if label
            .is_some_and(|label| label.row == super::CHANGE_ROW || label.row == super::DEFEND_ROW)
        {
            continue;
        }
        let target = if hand {
            shift + column_x(column)
        } else {
            shift
        };
        if applied.0 != target {
            transform.translation.x += target - applied.0;
            applied.0 = target;
        }
    }
}
