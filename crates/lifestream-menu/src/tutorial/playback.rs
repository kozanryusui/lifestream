//! Tutorial clocks retain pending pulses until screen-local animations permit input.

use super::{
    state::{Caption, CaptionPhase, Instruction, PlaybackPhase},
    TutorialSession,
};
use crate::{
    input::{InputOrigin, MenuInput},
    party::{abort_tutorial, ActivePartyScreen, PartyMenuSession},
    save_browser::SaveBrowser,
};
use bevy::prelude::*;
use lifestream_app::player_input::PlayerInput;
use lifestream_ui::LifestreamUi;
use log::{debug, warn};
use std::mem::discriminant;

/// Advances clocks before handlers, publishing at most one pulse for a ready screen.
pub(super) fn prepare(
    time: Res<Time<Real>>,
    physical: Res<PlayerInput>,
    mut input: ResMut<MenuInput>,
    mut tutorial: ResMut<TutorialSession>,
    party: Option<Res<PartyMenuSession>>,
    screen: Option<Res<ActivePartyScreen>>,
    browser: Option<Res<SaveBrowser>>,
) {
    input.buttons = PlayerInput::default();
    input.origin = InputOrigin::TutorialWaiting;
    let (Some(party), Some(screen)) = (party, screen) else {
        return;
    };
    input.origin = InputOrigin::Tutorial {
        target: discriminant(&*screen),
    };
    if party.is_closing() {
        tutorial.phase = PlaybackPhase::Ended;
        return;
    }
    let elapsed = time.delta_secs_f64() * 60.0;
    tutorial.fraction += elapsed;
    let ticks = tutorial.fraction.floor() as u64;
    tutorial.fraction -= ticks as f64;
    tutorial.frame = tutorial.frame.saturating_add(ticks);
    let frame = tutorial.frame;
    if let PlaybackPhase::Caption(caption) = &mut tutorial.phase {
        match caption.phase {
            CaptionPhase::Closing { started } if frame.saturating_sub(started) >= 2 => {
                tutorial.phase = PlaybackPhase::CaptionReleased;
            }
            CaptionPhase::Open
                if frame.saturating_sub(caption.created) >= 23 && physical.any_pressed() =>
            {
                caption.phase = CaptionPhase::Closing { started: frame };
            }
            _ => {}
        }
    }
    if matches!(tutorial.phase, PlaybackPhase::Ended) {
        return;
    }
    tutorial.budget += elapsed;
    while tutorial.budget >= 1.0 && !matches!(tutorial.phase, PlaybackPhase::Pending(_)) {
        tutorial.budget -= 1.0;
        if tutorial.delay != 0 {
            tutorial.delay -= 1;
            continue;
        }
        if !party.accepts_menu_input() {
            tutorial.budget = tutorial.budget.fract();
            break;
        }
        match tutorial.phase {
            PlaybackPhase::Caption(_) => {
                tutorial.budget = tutorial.budget.fract();
                break;
            }
            PlaybackPhase::CaptionReleased => {
                tutorial.phase = PlaybackPhase::Running;
                break;
            }
            _ => {}
        }
        let Some(instruction) = tutorial.program.pop_front() else {
            tutorial.phase = PlaybackPhase::Ended;
            break;
        };
        match instruction {
            Instruction::Wait(ticks) => tutorial.delay = ticks,
            Instruction::Noop => {}
            Instruction::Position(x, y) => {
                tutorial.position = (x, y);
                tutorial.delay = 60;
            }
            Instruction::Caption(text) => {
                debug!("Tutorial caption at {:?}", tutorial.position);
                tutorial.phase = PlaybackPhase::Caption(Caption {
                    created: frame,
                    text,
                    phase: CaptionPhase::Open,
                });
                tutorial.delay = 80;
                // A new caption cannot inherit presentation time from before its creation.
                tutorial.budget = tutorial.budget.fract();
                break;
            }
            Instruction::Pulse(button) => {
                tutorial.phase = PlaybackPhase::Pending(button);
                break;
            }
            Instruction::End => {
                tutorial.phase = PlaybackPhase::Ended;
                break;
            }
        }
    }
    if let PlaybackPhase::Pending(button) = &tutorial.phase {
        if party.accepts_menu_input() && screen.accepts_scripted_input(browser.as_deref()) {
            debug!("Tutorial pulse {button:?}");
            input.buttons = PlayerInput::pulse(*button);
            tutorial.phase = PlaybackPhase::Running;
            tutorial.delay = 20;
        } else {
            // Time spent blocked must not turn into a burst after the screen settles.
            tutorial.budget = tutorial.budget.fract();
        }
    }
}

/// Requests normal closure after End without interpreting action rejection as a retry.
pub(super) fn finish(
    mut commands: Commands,
    tutorial: Res<TutorialSession>,
    party: Option<ResMut<PartyMenuSession>>,
    screen: Option<Res<ActivePartyScreen>>,
    mut ui: LifestreamUi,
) {
    if matches!(tutorial.phase, PlaybackPhase::Ended) {
        if let (Some(mut party), Some(screen)) = (party, screen) {
            if party.accepts_menu_input() {
                warn!("Tutorial ended before menu closure; closing the session");
                abort_tutorial(&mut commands, &mut ui, &mut party, &screen);
            }
        }
    }
}
