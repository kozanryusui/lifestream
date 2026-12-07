//! Plays Super Nova's additive gray screen overlays.
//!
//! Each overlay adds gray `(sin(phase * 0x33) * 0xff) >> 12` of 255 to
//! the screen on every battle frame, then changes its phase. A phase of 20
//! gives the angle `0x3fc`, close to a quarter turn, and gray 254.
//!
//! | Main counter | Kind | Draws | Phase |
//! | ---: | --- | ---: | --- |
//! | 441 | Pulse | 60 | Rises from 0 to 20 over the first 20 draws, holds, falls to 0 over the last 20. |
//! | 850 | Fall | 40 | Holds 20, falls over the last 20 draws. |
//! | 961 | Fall | 20 | Falls from 20 over all 20 draws. |
//! | 1358 | Pulse | 60 | As at 441. |
//! | 1618 | Pulse | 50 | As at 441, with a 10-draw hold. |
//!
//! A draw shows the phase before its update: a pulse adds 1 after each of its
//! first 20 draws and subtracts 1 after each of its last 20; a fall subtracts
//! 1 after each of its last 20. The pulse phase starts at 0 and the fall
//! phase at 20, and each overlay returns its phase there. Counter 441 also
//! plays sound `0x130` on channel 1.

use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::recipe::{EffectOperation, SoundRecipe, SoundVoice};

use bevy::prelude::*;
use lifestream_types::SoundChannel;

const PULSE_SOUND: u16 = 0x130;

/// Defines the phase updates at each end of an overlay.
const RAMP: i32 = 20;

/// Returns the overlay operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    match counter {
        441 => vec![
            EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel1),
                recipe: SoundRecipe::center(PULSE_SOUND),
            },
            overlay(0, 60, true),
        ],
        850 => vec![overlay(RAMP, 40, false)],
        961 => vec![overlay(RAMP, 20, false)],
        1358 => vec![overlay(0, 60, true)],
        1618 => vec![overlay(0, 50, true)],
        _ => Vec::new(),
    }
}

/// Builds an overlay of `draws` battle frames from phase `phase`; `rises` selects a pulse.
fn overlay(mut phase: i32, draws: i32, rises: bool) -> EffectOperation {
    let colors: Vec<Vec3> = (0..draws)
        .map(|draw| {
            let gray = Trig::F32Trunc.sin(Angle(phase * 0x33)).mul(0xff) & 0xff;
            if rises && draw < RAMP {
                phase += 1;
            }
            if draw >= draws - RAMP {
                phase -= 1;
            }
            Vec3::splat(color::flat(gray))
        })
        .collect();
    EffectOperation::ScreenColors(colors.into())
}
