//! Player-opened party top-menu ownership lives here.
//!
//! The parent menu transition spawns and removes the screen. This module owns
//! uncapped opening and closing animation completion, selector input, Order
//! mutations, and top-menu entities while the field stays paused.

mod character;
mod command;
mod config;
mod context;
mod cursor;
mod equip;
mod helpers;
mod input;
mod item;
pub(crate) mod layers;
mod layout;
mod lifecycle;
mod limit;
mod magic;
mod materia;
mod mount;
mod mounted;
mod outcome;
mod overview;
mod panel_animation;
mod phs;
mod presentation;
mod quit;
mod quit_icon;
mod region;
mod render;
mod rows;
mod save;
mod state;
mod status;
mod transition;
mod transition_command;
mod transition_overlay;
mod tutorial;

pub(super) use mounted::ActivePartyScreen;
pub(super) use render::spawn_party_menu;
pub(super) use state::PartyMenuSession;
pub(super) use tutorial::abort_tutorial;

use crate::actions::{PartyMenuAction, PartyMenuActions};
use crate::option_list::OptionList;
use lifestream_app::scene::run_scene_schedule;

use bevy::{ecs::schedule::ScheduleLabel, prelude::*};

/// Reports that the party top-menu closing slide reached every endpoint.
///
/// [`lifecycle::party_handle_animation_completion`] writes this marker. The
/// parent game-menu handler consumes it through an `on_message` run condition
/// after [`PartyMenuSystems::Update`] finishes.
#[derive(Message, Debug, Clone)]
pub(super) struct PartyMenuClosed;

/// Orders party-menu update work before parent lifecycle message handling.
///
/// In [`Update`] the set holds the gate that runs [`PartyMenuUpdate`]; inside
/// that schedule it holds the party screen systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, SystemSet)]
pub(super) enum PartyMenuSystems {
    /// Runs animation completion handling and player input during `Update`.
    Update,
}

/// Runs the party screen systems each frame while the party menu is open.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct PartyMenuUpdate;

/// Registers uncapped party-menu input and animation systems.
///
/// The screen systems run in [`PartyMenuUpdate`], which an [`Update`] gate in
/// [`PartyMenuSystems::Update`] runs while [`GameMenuState::Party`](super::GameMenuState::Party) is active.
pub(super) fn register(app: &mut App) {
    app.init_schedule(PartyMenuUpdate).add_systems(
        Update,
        run_scene_schedule(PartyMenuUpdate)
            .in_set(PartyMenuSystems::Update)
            .run_if(in_state(super::GameMenuState::Party)),
    );
    equip::register(app);
    materia::register(app);
    limit::register(app);
    status::register(app);
    magic::register(app);
    item::register(app);
    config::register(app);
    app.add_systems(
        Update,
        save::update
            .after(PartyMenuSystems::Update)
            .after(super::save_browser::SaveBrowserSystems)
            .run_if(in_state(super::GameMenuState::Party))
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>),
    );
    app.init_resource::<PartyMenuActions>()
        .add_message::<PartyMenuAction>();
    app.add_message::<PartyMenuClosed>().add_systems(
        PartyMenuUpdate,
        (
            lifecycle::party_handle_animation_completion,
            transition::party_advance_screen_transition,
            // An option list that a party menu action opened owns the input.
            input::party_handle_input.run_if(not(resource_exists::<OptionList>)),
            overview::refresh_time,
            phs::handle_input,
        )
            .chain()
            .in_set(PartyMenuSystems::Update)
            .run_if(resource_exists::<PartyMenuSession>)
            .run_if(resource_exists::<ActivePartyScreen>)
            .run_if(in_state(super::GameMenuState::Party)),
    );
}
