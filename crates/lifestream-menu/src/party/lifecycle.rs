//! Party panel animation completion handling lives here.

use super::{context::PartyMenuContext, state::MainPhase, PartyMenuClosed};
use lifestream_ui::animation::UiAnimationCompleted;

use bevy::prelude::*;

/// Consumes party-window animation completions and writes closure after every endpoint.
pub(super) fn party_handle_animation_completion(
    mut completions: MessageReader<UiAnimationCompleted>,
    mut menu: PartyMenuContext,
    mut closed: MessageWriter<PartyMenuClosed>,
) {
    let Some(main) = menu.main() else {
        for _completion in completions.read() {}
        return;
    };
    let (remaining, closing) = match &mut main.state.phase {
        MainPhase::Opening { remaining } => (remaining, false),
        MainPhase::Closing { remaining } => (remaining, true),
        MainPhase::Interactive => {
            for _ in completions.read() {}
            return;
        }
    };
    for completion in completions.read() {
        let owns_entity = completion.entity == main.ui.party.root
            || completion.entity == main.ui.commands.root
            || completion.entity == main.ui.time.root
            || completion.entity == main.ui.location.root;
        if !owns_entity || completion.token.0 < 0x500 || completion.token.0 > 0x503 {
            continue;
        }
        *remaining = remaining.saturating_sub(1);
    }
    if *remaining != 0 {
        return;
    }
    if closing {
        closed.write(PartyMenuClosed);
    } else {
        main.state.phase = MainPhase::Interactive;
    }
}
