//! Captures world-owned memory at a scene handoff boundary.
//!
//! World reinitialization and field entry apply the same menu and placement
//! policy after the source stops accepting gameplay.

use crate::{
    navigation::NavigationMode, persistence, session::WorldSimulation, terrain::WorldTerrain,
    vm::WorldRuntime,
};
use lifestream_app::game::GameMemory;

use anyhow::Result;

/// Writes the accepted world placement and menu policy into persistent memory.
pub fn capture(
    runtime: &WorldRuntime,
    simulation: &WorldSimulation,
    terrain: &WorldTerrain,
    navigation: &NavigationMode,
    memory: &mut GameMemory,
) -> Result<()> {
    let snapshot = persistence::capture(
        runtime,
        simulation,
        Some(terrain),
        navigation,
        &memory.memory,
    )?;
    memory.memory.apply_world_menu_exit_policy();
    memory.memory.write_world_snapshot(&snapshot)?;
    Ok(())
}
