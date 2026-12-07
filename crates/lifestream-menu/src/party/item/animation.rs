//! Item cursor blinking, party cycling, scrolling, and feedback use real elapsed time.

use super::{
    render,
    state::{ItemFocus, ItemMenuState},
    ItemMenuUi,
};
use crate::art::MenuContext;
use crate::feedback::{self, FeedbackStep};
use crate::party::layers::PartyLayer;
use crate::party::state::all_members_row;
use bevy::prelude::*;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_state::FF7Memory;
use lifestream_ui::UiPointHighRes;

/// Advances animations and reports whether input remains blocked this frame.
pub(super) fn advance(
    ctx: &mut MenuContext,
    mounted: &mut ItemMenuUi,
    state: &mut ItemMenuState,
    input: &PlayerInput,
    delta: f32,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> bool {
    state.elapsed += delta;
    let hidden = (state.elapsed * 60.0) as u32 & 2 == 0;
    for (cursor, blink) in [
        (&mounted.tab_cursor, !matches!(state.focus, ItemFocus::Tabs)),
        (
            &mounted.list_cursor,
            matches!(state.focus, ItemFocus::Targets { .. }),
        ),
        (&mounted.swap_cursor, true),
    ] {
        if let Some(cursor) = cursor {
            ctx.commands.entity(cursor.hand).insert(if blink && hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            });
        }
    }
    if let Some(cursor) = &mounted.target_cursor {
        let row = if matches!(state.focus, ItemFocus::Targets { all: true, .. }) {
            all_members_row(memory, state.elapsed)
        } else {
            state.target
        };
        ctx.ui.set_cursor_position(
            ctx.commands,
            &mounted.canvas,
            cursor,
            UiPointHighRes::new(0, 161 + row * 120),
            PartyLayer::PanelCursor.z(),
        );
    }
    if let Some((_, seconds)) = &mut state.message {
        let step = feedback::advance(
            seconds,
            delta,
            [
                InputButton::Ok,
                InputButton::Cancel,
                InputButton::Up,
                InputButton::Down,
                InputButton::Left,
                InputButton::Right,
            ]
            .into_iter()
            .any(|button| input.was_pressed_or_repeated(button)),
        );
        if step == FeedbackStep::Finished {
            state.message = None;
        }
        if step != FeedbackStep::Unchanged {
            render::refresh(ctx, mounted, state, memory, catalog);
        }
        return true;
    }
    if state.scroll.running() {
        if state.scroll.advance(delta) {
            render::refresh(ctx, mounted, state, memory, catalog);
        }
        return true;
    }
    false
}
