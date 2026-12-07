//! Connects gameplay scene ownership to menu screens and lifecycle feedback.
//!
//! Field and world own eligibility and their return from a menu. Menu owns
//! screen transitions and the menu scene push and pop; this adapter forwards
//! requests to the menu and menu feedback to the field in fixed or Update order.

mod commands;
mod requests;

use crate::ui::fade::FadeSystems;
use bevy::prelude::*;
use lifestream_app::state::AppState;
use lifestream_field::{
    field_running, input::FieldInputSystems, FieldFlushSystems, FieldFrameSystems, FieldVmSystems,
};
use lifestream_menu::{
    host::MenuHostSystems, menu_transition_idle, save_browser::SaveBrowserSystems,
};
use lifestream_worldmap::WorldMenuSystems;

/// Registers adapters around scene arbitration, menu transition and pause application.
pub(super) fn configure(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        MenuAdapterSystems.run_if(in_state(AppState::Running)),
    )
    .configure_sets(
        Update,
        MenuAdapterSystems.run_if(in_state(AppState::Running)),
    );
    app.configure_sets(FixedUpdate, FieldInputSystems.run_if(menu_transition_idle))
        .configure_sets(
            FixedUpdate,
            MenuHostSystems::PartyRequests
                .after(FieldFrameSystems::InputArbitration)
                .before(FieldFrameSystems::StateUpdate),
        )
        .configure_sets(
            FixedUpdate,
            MenuHostSystems::ScriptRequests.in_set(FieldVmSystems::VmApply),
        )
        .add_systems(
            FixedUpdate,
            requests::party
                .in_set(MenuAdapterSystems)
                .after(FieldFrameSystems::InputArbitration)
                .after(WorldMenuSystems)
                .before(MenuHostSystems::PartyRequests),
        )
        .add_systems(
            FixedUpdate,
            requests::scripted
                .in_set(MenuAdapterSystems)
                .in_set(FieldVmSystems::VmApply)
                .before(MenuHostSystems::ScriptRequests)
                .run_if(field_running),
        )
        .add_systems(
            FixedUpdate,
            commands::apply
                .in_set(MenuAdapterSystems)
                .after(MenuHostSystems::Advance)
                .after(MenuHostSystems::ScriptRequests)
                .after(FadeSystems::ApplyRequests)
                .before(FieldFlushSystems::VmApply),
        )
        .add_systems(
            Update,
            requests::tutorial
                .in_set(MenuAdapterSystems)
                .before(MenuHostSystems::Tutorial),
        )
        .add_systems(
            Update,
            commands::apply
                .in_set(MenuAdapterSystems)
                .after(MenuHostSystems::Close)
                .after(MenuHostSystems::Tutorial)
                .after(SaveBrowserSystems),
        );
}

/// Gates scene adapters until boot has installed gameplay resources.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MenuAdapterSystems;
