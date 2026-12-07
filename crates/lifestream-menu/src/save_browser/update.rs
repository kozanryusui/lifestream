//! Browser clocks advance at 60 Hz-equivalent elapsed time and own load handoff.

use super::{
    cleanup,
    state::{Page, Phase, SaveBrowser, Scroll},
    SaveBrowserOutcome,
};
use crate::feedback::{self, FeedbackStep};
use crate::host::ContinueRevealed;
use crate::input::MenuInput;
use lifestream_app::game::save::{LoadedDestination, NativeLoadOutcome, NativeLoadRequest};
use lifestream_app::player_input::InputButton;
use lifestream_localization::Localization;
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::color::UiColorMaterial;

use bevy::prelude::*;
use std::mem;

/// Advances transitions before input so a settling scroll consumes this update.
///
/// A Continue that loads its destination enters [`Phase::Loaded`] after the
/// field reveal, or when the world map becomes ready.
pub(super) fn advance(
    mut commands: Commands,
    time: Res<Time<Real>>,
    input: Res<MenuInput>,
    mut browser: ResMut<SaveBrowser>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut load_results: MessageReader<NativeLoadOutcome>,
    mut loads: MessageWriter<NativeLoadRequest>,
    mut outcomes: MessageWriter<SaveBrowserOutcome>,
    mut sounds: MessageWriter<PlaySound>,
    mut revealed: MessageWriter<ContinueRevealed>,
    text: Res<Localization>,
) {
    let delta = time.delta_secs();
    browser.settled = false;
    let mut result = None;
    for outcome in load_results.read() {
        result = Some(outcome);
    }
    let phase = mem::replace(&mut browser.phase, Phase::Reading);
    let mut alpha = 0.0;
    let mut finished = None;
    browser.phase = match phase {
        Phase::Opening { mut seconds } => {
            seconds += delta;
            alpha = 1.0 - ((seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
            if seconds >= 18.0 / 60.0 {
                Phase::Browsing(Page::Files)
            } else {
                Phase::Opening { seconds }
            }
        }
        Phase::Closing { mut seconds } => {
            seconds += delta;
            alpha = ((seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
            if seconds >= 18.0 / 60.0 {
                finished = Some(SaveBrowserOutcome::Cancelled {
                    overlay: browser.overlay.clone(),
                });
            }
            Phase::Closing { seconds }
        }
        Phase::Loading { list, mut seconds } => {
            seconds += delta;
            alpha = ((seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
            if seconds >= 18.0 / 60.0 {
                match list.selected_slot() {
                    Some(slot) => {
                        loads.write(NativeLoadRequest {
                            save: list.save.clone(),
                            slot,
                            extension: list.extension.clone(),
                        });
                        Phase::Pending(list)
                    }
                    None => Phase::Feedback {
                        page: Page::Slots(list),
                        text: text.lifestream.save.invalid_slot.into(),
                        seconds: 0.0,
                    },
                }
            } else {
                Phase::Loading { list, seconds }
            }
        }
        Phase::Starting { carry, mut seconds } => {
            seconds += delta;
            alpha = ((seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
            if seconds >= 18.0 / 60.0 {
                finished = Some(SaveBrowserOutcome::NewGamePlus {
                    source: Box::new(carry.source),
                    selection: carry.selection,
                });
                Phase::Hosted
            } else {
                Phase::Starting { carry, seconds }
            }
        }
        Phase::Pending(list) => {
            alpha = 1.0;
            match result {
                Some(NativeLoadOutcome::Ready(destination)) => {
                    if let Some(screen) = browser.screen.take() {
                        commands.entity(screen.root).despawn();
                    }
                    sounds.write(PlaySound::menu(SoundEffect::Confirm));
                    match destination {
                        LoadedDestination::Field => Phase::Reveal { seconds: 0.0 },
                        // The world map already fades in over the whole window. The
                        // overlay covers only the 4:3 menu frame, so a reveal would
                        // darken the middle of a wider window a second time.
                        LoadedDestination::World => Phase::Loaded,
                    }
                }
                Some(NativeLoadOutcome::Failed) => {
                    alpha = 0.0;
                    browser.dirty = true;
                    sounds.write(PlaySound::menu(SoundEffect::Error));
                    Phase::Feedback {
                        page: Page::Slots(list),
                        text: text.game.save.could_not_load.into(),
                        seconds: 0.0,
                    }
                }
                None => Phase::Pending(list),
            }
        }
        Phase::Reveal { mut seconds } => {
            seconds += delta;
            alpha = 1.0 - ((seconds * 60.0).floor() * 15.0 / 255.0).min(1.0);
            if seconds >= 18.0 / 60.0 {
                revealed.write(ContinueRevealed);
                Phase::Loaded
            } else {
                Phase::Reveal { seconds }
            }
        }
        Phase::Feedback {
            page,
            text,
            mut seconds,
        } => {
            match feedback::advance(
                &mut seconds,
                delta,
                input.was_pressed(InputButton::Ok) || input.was_pressed(InputButton::Cancel),
            ) {
                FeedbackStep::Finished => {
                    browser.dirty = true;
                    browser.settled = true;
                    Phase::Browsing(page)
                }
                step => {
                    if step == FeedbackStep::Redraw {
                        browser.dirty = true;
                    }
                    Phase::Feedback {
                        page,
                        text,
                        seconds,
                    }
                }
            }
        }
        Phase::Browsing(Page::Slots(mut list)) => {
            let previous = list.scroll.step();
            let finished = match &mut list.scroll {
                Scroll::Idle => false,
                Scroll::Up { seconds } => {
                    *seconds += delta;
                    *seconds >= 7.0 / 60.0
                }
                Scroll::Down { seconds } => {
                    *seconds += delta;
                    *seconds >= 8.0 / 60.0
                }
            };
            if finished {
                if matches!(list.scroll, Scroll::Down { .. }) {
                    list.first += 1;
                }
                list.scroll = Scroll::Idle;
                browser.settled = true;
            }
            if previous != list.scroll.step() {
                browser.dirty = true;
            }
            Phase::Browsing(Page::Slots(list))
        }
        other => other,
    };
    if let Some(mut material) = materials.get_mut(&browser.overlay.material) {
        material.color = Color::srgba(0.0, 0.0, 0.0, alpha);
    }
    if let Some(outcome) = finished {
        if let Some(screen) = browser.screen.take() {
            commands.entity(screen.root).despawn();
        }
        if matches!(outcome, SaveBrowserOutcome::NewGamePlus { .. }) {
            commands.entity(browser.overlay.entity).despawn();
        }
        outcomes.write(outcome);
    }
}

/// Removes the browser at the end of its update chain after a Continue loads
/// its destination.
///
/// The destination scene replaced the host that started the Continue, so no
/// host removes the browser.
pub(super) fn release_loaded(mut commands: Commands, browser: Res<SaveBrowser>) {
    if matches!(browser.phase, Phase::Loaded) {
        cleanup(&mut commands, Some(&browser));
    }
}
