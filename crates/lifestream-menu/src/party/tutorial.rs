//! Tutorial delivery waits for screen readiness and cleanup uses ordinary party transitions.

use super::{
    mounted::ActivePartyScreen,
    panel_animation,
    state::{MainPhase, PartyMenuSession},
    transition,
};
use crate::save_browser::SaveBrowser;
use bevy::prelude::*;
use lifestream_ui::LifestreamUi;

impl ActivePartyScreen {
    /// Allows a tutorial pulse before handlers advance local animations.
    /// A busy screen receives no pulse, including the pass that finishes scrolling.
    pub(crate) fn accepts_scripted_input(&self, browser: Option<&SaveBrowser>) -> bool {
        match self {
            Self::Magic { state, .. } => state.accepts_scripted_input(),
            Self::Item { state, .. } => state.accepts_scripted_input(),
            Self::Limit { state, .. } => state.accepts_scripted_input(),
            Self::Equip { state, .. } => state.accepts_scripted_input(),
            Self::Save(_) => browser.is_some_and(SaveBrowser::accepts_scripted_input),
            _ => true,
        }
    }
}

/// Closes a settled tutorial whose program ended without closing Main.
pub(crate) fn abort_tutorial(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    session: &mut PartyMenuSession,
    screen: &ActivePartyScreen,
) {
    if !session.accepts_menu_input() {
        return;
    }
    if let ActivePartyScreen::Main(main) = screen {
        session.main.phase = MainPhase::Closing { remaining: 4 };
        panel_animation::start(commands, ui, main, true);
    } else {
        session.close_after_return = true;
        let (root, command) = screen.transition_surfaces();
        transition::start_to_main(commands, ui, &mut session.transition, root, command);
    }
}
