//! Menu input selects physical samples or tutorial pulses before screen dispatch.
//!
//! The snapshot stays authoritative for an Update pass. Field input and caption
//! acknowledgement continue reading their own physical samples.

use super::party::ActivePartyScreen;
use lifestream_app::player_input::PlayerInput;

use bevy::prelude::*;
use std::mem::{discriminant, Discriminant};
use std::ops::Deref;

/// Supplies semantic buttons to party screens and the native save browser.
#[derive(Resource, Default)]
pub(crate) struct MenuInput {
    /// Buttons published before input handlers and retained for this Update pass.
    pub(super) buttons: PlayerInput,
    /// Input ownership and optional scripted destination for this Update pass.
    pub(super) origin: InputOrigin,
}

/// Identifies input ownership independently of whether a pulse is pending.
#[derive(Default)]
pub(super) enum InputOrigin {
    /// Physical controls may reach the currently active host.
    #[default]
    Physical,
    /// Tutorial ownership suppresses physical controls before a destination exists.
    TutorialWaiting,
    /// A tutorial sample belongs to the selected screen for this Update pass.
    Tutorial {
        /// Screen variant captured before dispatch; replacements cannot consume this sample.
        target: Discriminant<ActivePartyScreen>,
    },
}

impl MenuInput {
    /// Permits a sample only at its captured destination, or for physical input.
    pub(super) fn permits(&self, screen: &ActivePartyScreen) -> bool {
        match &self.origin {
            InputOrigin::Physical => true,
            InputOrigin::TutorialWaiting => false,
            InputOrigin::Tutorial { target } => *target == discriminant(screen),
        }
    }

    /// Preserves authored hidden rows for tutorial navigation.
    pub(super) fn includes_hidden_rows(&self) -> bool {
        !matches!(self.origin, InputOrigin::Physical)
    }
}

impl Deref for MenuInput {
    /// Exposes semantic button queries for the selected input source.
    type Target = PlayerInput;

    /// Borrows the selected semantic input sample.
    fn deref(&self) -> &Self::Target {
        &self.buttons
    }
}

/// Publishes physical input before menu clocks, transitions, and screen handlers.
pub(super) fn sample(physical: Res<PlayerInput>, mut input: ResMut<MenuInput>) {
    input.buttons = physical.clone();
    input.origin = InputOrigin::Physical;
}
