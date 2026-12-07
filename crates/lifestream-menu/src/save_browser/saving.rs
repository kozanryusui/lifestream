//! Gameplay hosts own Save fades while the browser owns write feedback.

use super::{
    files,
    render::palette,
    state::{BrowserMode, Page, Phase},
    SaveBrowser,
};
use lifestream_app::game::save::{NativeSaveDirectory, NativeWriteOutcome};
use lifestream_app::game::GameMemory;
use lifestream_localization::Localization;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_render::layer::UiPlane;
use lifestream_ui::{canvas::UiCanvas, LifestreamUi, UiPointLowRes, UiSizeLowRes};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_formats::WindowCornerColors;
use std::mem;

/// Opens Save beneath its host overlay with input suspended until activation.
pub(crate) fn open_save(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    colors: &WindowCornerColors,
    directory: &NativeSaveDirectory,
    standalone: bool,
) {
    let colors = colors.clone();
    let canvas = UiCanvas::new(RenderLayers::layer(UiPlane::Menu.id()), 240.0);
    let overlay = ui.solid_rect_handle(
        commands,
        &canvas,
        UiSizeLowRes::new(320, 240),
        Color::NONE,
        UiPointLowRes::new(160, 120),
        510.0,
    );
    commands.insert_resource(SaveBrowser {
        available: directory.availability(),
        mode: BrowserMode::Save { colors, standalone },
        column: 0,
        row: 0,
        phase: Phase::Hosted,
        dirty: true,
        settled: false,
        screen: None,
        overlay,
    });
}

/// Enables Save input after the host's opening transition finishes.
pub(crate) fn activate(browser: &mut SaveBrowser) {
    if matches!(browser.phase, Phase::Hosted) {
        browser.phase = Phase::Browsing(Page::Files);
        browser.settled = true;
    }
}

/// Removes browser drawing and state after its host closing fade finishes.
pub(crate) fn cleanup(commands: &mut Commands, browser: Option<&SaveBrowser>) {
    if let Some(browser) = browser {
        if let Some(screen) = &browser.screen {
            commands.entity(screen.root).try_despawn();
        }
        commands.entity(browser.overlay.entity).try_despawn();
    }
    commands.remove_resource::<SaveBrowser>();
}

/// Advances confirmation blink and consumes publication results before browser input.
pub(super) fn advance(
    mut browser: ResMut<SaveBrowser>,
    time: Res<Time<Real>>,
    mut results: MessageReader<NativeWriteOutcome>,
    mut sounds: MessageWriter<PlaySound>,
    directory: Res<NativeSaveDirectory>,
    localization: Res<Localization>,
    game: Res<GameMemory>,
) {
    if let Phase::ConfirmSave { seconds, .. } = &mut browser.phase {
        let old = ((*seconds * 60.0) as u32) & 2;
        *seconds += time.delta_secs();
        if old != ((*seconds * 60.0) as u32) & 2 {
            browser.dirty = true;
        }
    }
    for result in results.read() {
        let phase = mem::replace(&mut browser.phase, Phase::Hosted);
        let Phase::Writing(mut list) = phase else {
            browser.phase = phase;
            continue;
        };
        let text = match result {
            NativeWriteOutcome::Saved(save) => {
                list.save = (**save).clone();
                list.existed = true;
                list.previews = files::previews(save, &game, &localization);
                browser.available = directory.availability();
                sounds.write(PlaySound::menu(SoundEffect::Confirm));
                localization.game.save.saved
            }
            NativeWriteOutcome::Failed => {
                sounds.write(PlaySound::menu(SoundEffect::Error));
                localization.game.save.could_not_save
            }
        };
        browser.phase = Phase::Feedback {
            page: Page::Slots(list),
            text: text.into(),
            seconds: 0.0,
        };
        browser.dirty = true;
    }
}

impl BrowserMode {
    /// Resolves surrounding panel colors without changing saved preview palettes.
    pub(super) fn colors(&self) -> WindowCornerColors {
        match self {
            Self::Load | Self::NewGamePlus => palette(),
            Self::Save { colors, .. } => colors.clone(),
        }
    }
}
