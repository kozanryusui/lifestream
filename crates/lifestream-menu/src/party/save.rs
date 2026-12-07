//! The party Save host retains pause and command-window transition ownership.

use super::{mounted::ActivePartyScreen, state::PartyMenuSession, transition};
use crate::party::layout;
use crate::save_browser::{self, SaveBrowser, SaveBrowserOutcome};
use lifestream_ui::{
    handles::{UiScreenHandle, UiWindowHandle},
    resources::FontColor,
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_app::game::save::NativeSaveDirectory;
use lifestream_state::FF7Memory;

/// Owns party transition anchors while the browser owns its page geometry.
#[derive(Debug)]
pub(crate) struct SaveMenuUi {
    /// Root retained until the party closing transition reaches black.
    pub(super) screen: UiScreenHandle,
    /// Save title remains above the party overlay.
    pub(super) command: UiWindowHandle,
}

/// Constructs the Save title and suspended browser beneath the party fade.
pub(super) fn spawn(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    memory: &FF7Memory,
    directory: &NativeSaveDirectory,
) -> SaveMenuUi {
    let screen = ui.spawn_screen(commands, ());
    let command = ui.spawn_screen_window_with_colors(
        commands,
        &screen,
        UiWindowId::Party { depth: 8 },
        layout::SAVE_TITLE_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    ui.label(
        commands,
        &command.surface,
        ui.text.game.menu.commands.save,
        FontColor::White,
        // The title settles at screen (508, 13) like every submenu title.
        UiPointHighRes::new(32, 13),
        command.z + 8.0,
        1.0,
    );
    save_browser::open_save(
        commands,
        ui,
        memory.window_corner_colors(),
        directory,
        false,
    );
    SaveMenuUi { screen, command }
}

impl SaveMenuUi {
    /// Releases browser state and host anchors after the outbound fade.
    pub(super) fn unmount(&self, commands: &mut Commands, browser: Option<&SaveBrowser>) {
        save_browser::cleanup(commands, browser);
        commands.entity(self.screen.root).despawn();
    }
}

/// Enables settled Save input and routes browser cancellation into party transitions.
pub(super) fn update(
    mut commands: Commands,
    mut session: ResMut<PartyMenuSession>,
    screen: Res<ActivePartyScreen>,
    browser: Option<ResMut<SaveBrowser>>,
    mut outcomes: MessageReader<SaveBrowserOutcome>,
    mut ui: LifestreamUi,
) {
    let ActivePartyScreen::Save(mounted) = &*screen else {
        return;
    };
    if !session.accepts_menu_input() {
        return;
    }
    for outcome in outcomes.read() {
        if matches!(outcome, SaveBrowserOutcome::SaveClosed) {
            transition::start_to_main(
                &mut commands,
                &mut ui,
                &mut session.transition,
                &mounted.screen,
                &mounted.command,
            );
            return;
        }
    }
    if let Some(mut browser) = browser {
        save_browser::activate(&mut browser);
    }
}
