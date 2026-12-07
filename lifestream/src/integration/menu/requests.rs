//! Forwards scene-selected menu requests without taking screen ownership.
//!
//! Fixed forwarding follows scene input and script dispatch. Tutorial forwarding
//! resolves field compatibility paths before Update menu input begins.

use bevy::prelude::*;
use lifestream_field::{
    input::PartyMenuOpenRequest,
    quirks,
    simulation::FieldSimulation,
    ui::{FieldMenuRequest, FieldTutorialRequest},
};
use lifestream_menu::host::{MenuRequest, PartyHost, PartyMenuRequest, TutorialRequest};
use lifestream_vm_field::VmSignal;
use lifestream_worldmap::WorldMenuRequest;
use log::warn;

/// Forwards accepted party entry before fixed menu acquisition.
pub(super) fn party(
    mut fields: MessageReader<PartyMenuOpenRequest>,
    mut worlds: MessageReader<WorldMenuRequest>,
    mut requests: MessageWriter<PartyMenuRequest>,
) {
    for _ in fields.read() {
        requests.write(PartyMenuRequest {
            host: PartyHost::Field,
        });
    }
    for _ in worlds.read() {
        requests.write(PartyMenuRequest {
            host: PartyHost::World,
        });
    }
}

/// Forwards field menu operands after VM dispatch and before menu acquisition.
pub(super) fn scripted(
    mut fields: MessageReader<FieldMenuRequest>,
    mut requests: MessageWriter<MenuRequest>,
) {
    for request in fields.read() {
        requests.write(MenuRequest {
            menu_type: request.menu_type.clone(),
        });
    }
}

/// Resolves tutorial resources before menu launch and completes unmapped requests.
pub(super) fn tutorial(
    mut fields: MessageReader<FieldTutorialRequest>,
    mut requests: MessageWriter<TutorialRequest>,
    mut field_simulation: ResMut<FieldSimulation>,
) {
    for request in fields.read() {
        if let Some((path, entry)) = quirks::tutorial::resource(request.map, request.id) {
            requests.write(TutorialRequest {
                path,
                entry,
                id: request.id,
            });
        } else {
            warn!(
                "No tutorial resource for field {} operand {}",
                request.map, request.id
            );
            field_simulation.signal(VmSignal::MenuComplete);
        }
    }
}
