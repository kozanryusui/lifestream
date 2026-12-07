//! Hardcoded field-model render gates live here.

use crate::field_run_apply;
use crate::{
    entity::{FieldEntity, PlayerCharacter},
    model::FieldModelRenderGate,
    vm::FieldVmResource,
    FieldDataLoadedSystems, FieldPhase,
};
use lifestream_app::game::GameMemory;

use bevy::prelude::*;

/// Returns whether a field-model slot starts with its compatibility render gate enabled.
pub fn initially_enabled(field_name: &str, model_index: usize) -> bool {
    !matches!((field_name, model_index), ("trnad_3", 1 | 2))
}

/// Applies field `"clsin2_1"` party-dependent model render gates after entity binding.
fn apply_clsin2_1_party_render_gates(
    field_vm: Res<FieldVmResource>,
    field_memory: Res<GameMemory>,
    player_entities: Query<(&FieldEntity, &PlayerCharacter)>,
    mut render_gates: Query<(&FieldModelRenderGate, &mut Visibility)>,
) {
    if field_vm.field_name() != "clsin2_1" {
        return;
    }

    let party_members = field_memory.memory.field_party_members();
    let active_model_slots: Vec<usize> = player_entities
        .iter()
        .filter(|(_, player)| {
            party_members
                .iter()
                .any(|party_member| party_member == &player.character)
        })
        .map(|(field_entity, _)| field_entity.field_model_id)
        .filter(|model_slot| *model_slot < 9)
        .collect();

    for (render_gate, mut visibility) in &mut render_gates {
        if render_gate.field_model_id >= 9 {
            continue;
        }

        *visibility = if active_model_slots.contains(&render_gate.field_model_id) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// Registers field-model visibility compatibility systems.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        OnEnter(FieldPhase::Load),
        apply_clsin2_1_party_render_gates
            .in_set(FieldDataLoadedSystems::VmApply)
            .after(field_run_apply),
    );
}
