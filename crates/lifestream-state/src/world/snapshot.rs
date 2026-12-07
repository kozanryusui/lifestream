//! Projects world placements and camera state from persistent script memory.
//!
//! [`FF7Memory`] owns the bank bytes; [`WorldSnapshotBlock`] in `lifestream-formats`
//! defines their layout. Snapshot writes update world-owned fields and
//! preserve unrelated bytes. Callers own scene acceptance and terrain placement.

use crate::FF7Memory;

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use lifestream_formats::world::snapshot::{
    SavedCamera, SavedControl, SavedFamily, SavedNavigation, WorldSnapshotBlock, WorldView,
    WORLD_SNAPSHOT_OFFSET, WORLD_SNAPSHOT_SIZE,
};
pub use lifestream_formats::world::snapshot::{WorldEntityPosition, WorldMarkerPosition};
use serde::{Deserialize, Serialize};
use std::io::Cursor;

/// Selects the terrain and event family retained across module handoffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldMapKind {
    /// Family 0 supplies surface terrain and scripts.
    Surface,
    /// Family 2 supplies underwater terrain and scripts.
    Underwater,
    /// Family 3 supplies Great Glacier terrain and scripts.
    Glacier,
}

/// Selects a world placement category retained across scene handoffs.
#[repr(usize)]
pub enum WorldPlacementSlot {
    /// Slot 0 retains the playable leader.
    Leader = 0,
    /// Slot 1 retains an unridden chocobo.
    Chocobo = 1,
    /// Slot 2 retains the Tiny Bronco or a ridden chocobo.
    SmallVehicle = 2,
    /// Slot 3 retains the Highwind or Buggy.
    LargeVehicle = 3,
    /// Slot 4 retains the submarine.
    Submarine = 4,
    /// Slot 5 retains a surface Weapon.
    Weapon = 5,
}

/// Retains script-independent world state for field and module round trips.
#[derive(Debug, Clone)]
pub struct WorldSnapshot {
    /// Six [`WorldPlacementSlot`] categories, including positions for absent models.
    pub entities: [WorldEntityPosition; 6],
    /// Positions of vehicles whose slot in [`Self::entities`] holds another
    /// vehicle, at most one per model; kept in the save extension. Empty in
    /// the original game, which never owns two vehicles of one slot.
    pub extra_entities: Vec<WorldEntityPosition>,
    /// Three Glacier guide pole positions; zero-packed entries are absent.
    pub markers: [Option<WorldMarkerPosition>; 3],
    /// Next Glacier guide pole slot, normalized by the scene owner before use.
    pub next_marker: u8,
    /// Camera target yaw in native angle units, in 0..0x1000.
    pub yaw: u16,
    /// Saved camera mode; restoration returns the flight view to the distant view.
    pub camera: SavedCamera,
    /// Saved navigation overlay, including both hidden selectors.
    pub navigation: SavedNavigation,
    /// Chocobo encounter rating byte owned by encounter gameplay.
    pub chocobo_rating: u8,
    /// Controlled model, or the chocobo carried in the Highwind.
    pub controlled_model: SavedControl,
    /// Family retained for battle and module returns.
    /// Selectors other than 2 and 3 read as [`WorldMapKind::Surface`].
    pub family: WorldMapKind,
    /// Surface bridge amplitudes in source order, in native byte units.
    pub bridge_amplitudes: [u8; 3],
    /// Shared bridge oscillation phase in 30 Hz world ticks modulo 256.
    pub bridge_phase: u8,
    /// Terrain-slide recovery countdown in 30 Hz world ticks.
    pub bridge_recovery: u16,
}

impl FF7Memory {
    /// Reads world placements and camera state from persistent memory.
    pub fn world_snapshot(&self) -> Result<WorldSnapshot> {
        let block = self.world_snapshot_block()?;
        Ok(WorldSnapshot {
            entities: block.entities,
            extra_entities: self.extension.extra_world_entities.clone(),
            markers: block.markers,
            next_marker: block.next_marker,
            yaw: block.view.yaw,
            camera: block.view.camera,
            navigation: block.view.navigation,
            chocobo_rating: block.chocobo_rating,
            controlled_model: block.controlled_model,
            family: match block.family {
                SavedFamily::Surface => WorldMapKind::Surface,
                SavedFamily::Underwater => WorldMapKind::Underwater,
                SavedFamily::Glacier => WorldMapKind::Glacier,
            },
            bridge_amplitudes: block.bridge_amplitudes,
            bridge_phase: block.bridge_phase,
            bridge_recovery: block.bridge_recovery,
        })
    }

    /// Writes representable world-owned fields without changing other bytes.
    pub fn write_world_snapshot(&mut self, snapshot: &WorldSnapshot) -> Result<()> {
        ensure!(snapshot.yaw < 0x1000, "invalid world camera yaw");
        ensure!(
            !matches!(snapshot.controlled_model, SavedControl::Model(model) if model > 42),
            "invalid controlled world model"
        );
        for entity in &snapshot.entities {
            ensure!(
                entity.model < 32
                    && (0..0x80000).contains(&entity.x)
                    && (0..0x40000).contains(&entity.z)
                    && (-8192..8192).contains(&entity.y)
                    && entity.heading < 0x1000,
                "world placement exceeds snapshot representation"
            );
        }
        self.extension.extra_world_entities = snapshot.extra_entities.clone();
        let mut block = self.world_snapshot_block()?;
        block.bridge_recovery = snapshot.bridge_recovery;
        block.entities = snapshot.entities;
        block.markers = snapshot.markers;
        block.bridge_amplitudes = snapshot.bridge_amplitudes;
        block.bridge_phase = snapshot.bridge_phase;
        block.view = WorldView {
            yaw: snapshot.yaw,
            camera: snapshot.camera,
            navigation: snapshot.navigation,
        };
        block.next_marker = snapshot.next_marker;
        block.chocobo_rating = snapshot.chocobo_rating;
        block.controlled_model = snapshot.controlled_model;
        block.family = match snapshot.family {
            WorldMapKind::Surface => SavedFamily::Surface,
            WorldMapKind::Underwater => SavedFamily::Underwater,
            WorldMapKind::Glacier => SavedFamily::Glacier,
        };
        let bytes = self.field_banks[3]
            .get_mut(WORLD_SNAPSHOT_OFFSET..WORLD_SNAPSHOT_OFFSET + WORLD_SNAPSHOT_SIZE)
            .context("world snapshot exceeds bank 3")?;
        block
            .write(&mut Cursor::new(bytes))
            .context("world snapshot block does not fit its bytes")?;
        Ok(())
    }

    /// Parses the world snapshot block of bank 3.
    fn world_snapshot_block(&self) -> Result<WorldSnapshotBlock> {
        let bytes = self.field_banks[3]
            .get(WORLD_SNAPSHOT_OFFSET..WORLD_SNAPSHOT_OFFSET + WORLD_SNAPSHOT_SIZE)
            .context("world snapshot exceeds bank 3")?;
        WorldSnapshotBlock::read(&mut Cursor::new(bytes)).context("world snapshot block is short")
    }
}
