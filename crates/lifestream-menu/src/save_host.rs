//! Scripted Save adapts the browser to the existing field pause and fade lifecycle.

use super::{
    fade::write_black_fade,
    save_browser::{self, SaveBrowser, SaveBrowserOutcome},
    state::{ActiveMenuTransition, ScriptedMenu, ScriptedPhase},
};
use lifestream_types::TimedFadeKind;
use lifestream_ui::fade::{FadeLayer, FadeMessage};

use bevy::prelude::*;

/// Enables Save after the scripted fade and starts closing on browser cancellation.
pub(super) fn update(
    mut browser: ResMut<SaveBrowser>,
    mut outcomes: MessageReader<SaveBrowserOutcome>,
    mut transition: ResMut<ActiveMenuTransition>,
    mut fades: MessageWriter<FadeMessage>,
) {
    let ActiveMenuTransition::Scripted {
        menu: ScriptedMenu::Save,
        phase,
    } = &mut *transition
    else {
        return;
    };
    if *phase != ScriptedPhase::Interactive {
        return;
    }
    for outcome in outcomes.read() {
        if matches!(outcome, SaveBrowserOutcome::SaveClosed) {
            *phase = ScriptedPhase::MenuFadeOut;
            write_black_fade(
                &mut fades,
                FadeLayer::MenuOverlay,
                TimedFadeKind::ColorOverlayFadeOut,
                0.0,
            );
            return;
        }
    }
    save_browser::activate(&mut browser);
}

/// Removes the browser after the scripted closing overlay becomes opaque.
pub(super) fn cleanup(mut commands: Commands, browser: Option<Res<SaveBrowser>>) {
    save_browser::cleanup(&mut commands, browser.as_deref());
}
