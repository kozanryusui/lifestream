//! Registers prepared AI programs and action definitions on the accepted scene.
//!
//! Construction runs after actor and timer registration. Scene teardown releases
//! every program arena and action binding with the scene root.

use super::{
    catalog::PreparedAi,
    formation::PendingFormationScripts,
    globals::AiGlobals,
    history::{AiHistory, ElementResponse},
    output::AiOutputs,
    react::AiDispatch,
    runtime::AiRuntime,
};
use crate::combatant::affinities::ResponseCategory;
use crate::{catalog::FormationId, combatant::state::AiActor};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::BattleLayout;
use lifestream_vm_battle::memory::MemoryAccess;
use log::warn;

/// Retains formation selectors used by script initialization and group lookup.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component)]
pub(crate) struct AiFormation {
    /// Logical formation identity latched before scene acceptance.
    pub id: FormationId,
    /// Definition layout supplied to script globals.
    pub layout: BattleLayout,
}

/// Transfers AI inputs to scene root `root` during scene construction in [`Last`] after timer construction.
pub(crate) fn spawn(
    In((root, prepared)): In<(Entity, PreparedAi)>,
    mut commands: Commands,
    actors: Query<Entity, With<AiActor>>,
) {
    let mut globals = AiGlobals { bytes: [0; 0x3c] };
    let initialized = (|| -> Result<()> {
        MemoryAccess::Byte { byte: 4 }
            .write(&mut globals.bytes, u32::from(prepared.layout as u8))?;
        MemoryAccess::Word { byte: 0x28 }
            .write(&mut globals.bytes, u32::from(prepared.formation.value))?;
        Ok(())
    })();
    if let Err(error) = initialized {
        warn!("AI global initialization failed: {error:#}");
        return;
    }
    commands.entity(root).insert((
        globals,
        AiRuntime::default(),
        AiOutputs::default(),
        AiDispatch::default(),
        PendingFormationScripts::default(),
        prepared.programs.clone(),
        prepared.actions.clone(),
        AiFormation {
            id: prepared.formation,
            layout: prepared.layout,
        },
    ));
    for actor in &actors {
        commands.entity(actor).insert((
            AiHistory::default(),
            ElementResponse {
                category: ResponseCategory::Normal.index() as u8,
            },
        ));
    }
}
