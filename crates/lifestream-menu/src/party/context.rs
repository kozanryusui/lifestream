//! Party systems borrow the active screen and retained host state here.
//!
//! Each screen variant owns its matching state and UI handles. Input projections
//! also check the host transition; animation projections remain available during fades.

use super::{
    config::{ConfigMenuState, ConfigMenuUi},
    equip::{EquipMenuState, EquipMenuUi},
    item::{ItemMenuState, ItemMenuUi},
    limit::{LimitMenuState, LimitMenuUi},
    magic::{MagicMenuState, MagicMenuUi},
    materia::{MateriaMenuState, MateriaMenuUi},
    mounted::{ActivePartyScreen, PartyMainUi},
    outcome::{ActionOutcome, MenuChange},
    state::{PartyMainState, PartyMenuSession, PartyTransitionPhase},
    status::{StatusMenuState, StatusMenuUi},
    transition,
};
use crate::input::MenuInput;
use crate::party_select::{PartySelectState, PartySelectUi};
use bevy::{ecs::system::SystemParam, prelude::*};
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::LifestreamUi;

/// Borrows the host and its active screen for a system invocation.
#[derive(SystemParam)]
pub(super) struct PartyMenuContext<'w> {
    /// Selected input destination prevents a pulse reaching a replacement screen.
    input: Res<'w, MenuInput>,
    /// Retained host selection and transition phase.
    session: ResMut<'w, PartyMenuSession>,
    /// Active screen state and entity ownership.
    screen: ResMut<'w, ActivePartyScreen>,
}

/// Borrows screen interaction and presentation while the host remains authoritative.
/// `State` is the screen-owned interaction type; `Ui` owns its entity handles.
pub(super) struct ScreenContext<'a, State, Ui> {
    /// Host transition phase, retained until the screen closes.
    pub(super) transition: &'a mut PartyTransitionPhase,
    /// Interaction state valid until the borrow ends.
    pub(super) state: &'a mut State,
    /// Entity handles valid until the screen is replaced.
    pub(super) ui: &'a mut Ui,
}

/// Defines variant projections with an optional settled-input gate.
macro_rules! projection {
    ($method:ident, $variant:ident, $state:ty, $ui:ty, $input:literal) => {
        /// Borrows the active screen when its lifecycle permits this operation.
        pub(super) fn $method(&mut self) -> Option<ScreenContext<'_, $state, $ui>> {
            if $input && (!self.session.accepts_menu_input() || !self.input.permits(&self.screen)) {
                return None;
            }
            let ActivePartyScreen::$variant { state, ui } = &mut *self.screen else {
                return None;
            };
            let PartyMenuSession { transition, .. } = &mut *self.session;
            Some(ScreenContext {
                transition,
                state,
                ui,
            })
        }
    };
}

impl PartyMenuContext<'_> {
    /// Applies action feedback and host requests, returning any screen refresh work.
    pub(super) fn apply_outcome(
        &mut self,
        outcome: ActionOutcome,
        commands: &mut Commands,
        ui: &mut LifestreamUi,
        sounds: &mut MessageWriter<PlaySound>,
    ) -> Option<MenuChange> {
        let sound = match outcome {
            ActionOutcome::Unchanged => return None,
            ActionOutcome::Refresh { change, sound } => {
                sounds.write(PlaySound::menu(sound));
                return Some(change);
            }
            ActionOutcome::ReturnToMain => SoundEffect::Back,
            ActionOutcome::ResumeField { sound } => {
                self.session.close_after_return = true;
                sound
            }
        };
        sounds.write(PlaySound::menu(sound));
        let (screen, command) = self.screen.transition_surfaces();
        transition::start_to_main(commands, ui, &mut self.session.transition, screen, command);
        None
    }

    projection!(config_input, Config, ConfigMenuState, ConfigMenuUi, true);
    projection!(item_input, Item, ItemMenuState, ItemMenuUi, true);
    projection!(magic_input, Magic, MagicMenuState, MagicMenuUi, true);
    projection!(equip_input, Equip, EquipMenuState, EquipMenuUi, true);
    projection!(
        materia_input,
        Materia,
        MateriaMenuState,
        MateriaMenuUi,
        true
    );
    projection!(limit_input, Limit, LimitMenuState, LimitMenuUi, true);
    projection!(status_input, Status, StatusMenuState, StatusMenuUi, true);
    projection!(phs_input, Phs, PartySelectState, PartySelectUi, true);
    projection!(equip, Equip, EquipMenuState, EquipMenuUi, false);

    /// Borrows Main during panel animations or settled interaction.
    pub(super) fn main(&mut self) -> Option<ScreenContext<'_, PartyMainState, PartyMainUi>> {
        let ActivePartyScreen::Main(ui) = &mut *self.screen else {
            return None;
        };
        let PartyMenuSession {
            transition, main, ..
        } = &mut *self.session;
        Some(ScreenContext {
            transition,
            state: main,
            ui,
        })
    }

    /// Borrows Main when its panels and host transition are settled.
    pub(super) fn main_input(&mut self) -> Option<ScreenContext<'_, PartyMainState, PartyMainUi>> {
        if !self.session.accepts_menu_input() || !self.input.permits(&self.screen) {
            return None;
        }
        self.main()
    }
}
