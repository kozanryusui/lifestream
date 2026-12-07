//! Magic cursor, scrolling, and feedback animation use elapsed real time.

use super::{
    render,
    state::{MagicFocus, MagicMenuState},
    MagicMenuUi,
};
use crate::art::MenuContext;
use crate::feedback::{self, FeedbackStep};
use crate::party::layers::PartyLayer;
use crate::party::state::all_members_row;
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_app::resource::ItemCatalog;
use lifestream_ui::UiPointHighRes;

use bevy::prelude::*;
use lifestream_state::FF7Memory;

/// Advances retained animations and reports whether they consume this input frame.
pub(super) fn advance(
    ctx: &mut MenuContext,
    mounted: &mut MagicMenuUi,
    state: &mut MagicMenuState,
    input: &PlayerInput,
    delta_seconds: f32,
    memory: &FF7Memory,
    catalog: &ItemCatalog,
) -> bool {
    state.elapsed += delta_seconds;
    if let Some(cursor) = &mounted.list_cursor {
        ctx.commands.entity(cursor.hand).insert(
            if state.focus == MagicFocus::Targets && (state.elapsed * 60.0) as u32 & 2 == 0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        );
    }
    if let Some(cursor) = &mounted.target_cursor {
        let row = if state.all {
            all_members_row(memory, state.elapsed)
        } else {
            state.target
        };
        ctx.ui.set_cursor_position(
            ctx.commands,
            &mounted.canvas,
            cursor,
            UiPointHighRes::new(167, 167 + row as i16 * 120),
            PartyLayer::TargetCursor.z(),
        );
    }
    if let Some(seconds) = &mut state.message_seconds {
        let step = feedback::advance(
            seconds,
            delta_seconds,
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
            state.message_seconds = None;
        }
        if step != FeedbackStep::Unchanged {
            render::refresh(ctx, mounted, state, memory, catalog);
        }
        return true;
    }
    if state.scroll.running() {
        if state.scroll.advance(delta_seconds) {
            render::refresh(ctx, mounted, state, memory, catalog);
        }
        return true;
    }
    false
}
