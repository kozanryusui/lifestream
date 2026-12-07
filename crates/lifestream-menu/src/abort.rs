//! Cancels menu screens when their gameplay host cannot continue.
//!
//! Update removes party, rename and tutorial state and requests the inactive lifecycle.
//! Scripted screen exit schedules release their own entities and resources.

use super::host::{ContinueRevealed, MenuCompleted};
use super::{
    host::MenuAbort,
    name_entry::{remove_name_entry_screen, NameEntryState, NameEntryUiEntities, StatusRename},
    party::{ActivePartyScreen, PartyMenuSession},
    save_browser::{self, SaveBrowser},
    state::ActiveMenuTransition,
    tutorial::{self, TutorialSession, TutorialUi},
};
use bevy::prelude::*;
use lifestream_ui::{fade::FadeOverlay, LifestreamUi};

/// Releases menu presentation before browser and closure systems run in Update.
pub(super) fn abort(
    mut requests: MessageReader<MenuAbort>,
    mut commands: Commands,
    screen: Option<Res<ActivePartyScreen>>,
    browser: Option<Res<SaveBrowser>>,
    rename: Option<Res<StatusRename>>,
    name_entry_ui: Option<Res<NameEntryUiEntities>>,
    mut tutorial_ui: ResMut<TutorialUi>,
    mut ui: LifestreamUi,
    mut overlays: Query<&mut FadeOverlay>,
    mut completed: ResMut<Messages<MenuCompleted>>,
    mut revealed: ResMut<Messages<ContinueRevealed>>,
) {
    if requests.read().count() == 0 {
        return;
    }
    if let Some(screen) = screen {
        screen.unmount(&mut commands, &mut ui, browser.as_deref());
    }
    save_browser::cleanup(&mut commands, browser.as_deref());
    // A rename above Status has no menu lifecycle state that removes it.
    if rename.is_some() {
        if let Some(ui_entities) = name_entry_ui {
            remove_name_entry_screen(&mut commands, &ui_entities);
        }
        commands.remove_resource::<NameEntryState>();
        commands.remove_resource::<StatusRename>();
    }
    tutorial::cleanup(&mut commands, &mut tutorial_ui);
    commands.remove_resource::<ActivePartyScreen>();
    commands.remove_resource::<PartyMenuSession>();
    commands.remove_resource::<TutorialSession>();
    commands.remove_resource::<ActiveMenuTransition>();
    completed.clear();
    revealed.clear();
    // The abort tears down every owner that waits for a fade, so the fades
    // that the reset ends report no completion.
    for mut overlay in &mut overlays {
        let _ended = overlay.state.reset_transparent();
    }
}
