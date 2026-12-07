//! Position and facing state for field entities.

use super::index::EntityIndex;
use crate::command::{FieldRotation, MovementCommand};

use std::collections::HashMap;

/// Position and walkmesh triangle of a field entity, in field units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityPosition {
    /// X coordinate in field units.
    pub x: i16,
    /// Y coordinate in field units.
    pub y: i16,
    /// Z coordinate in field units.
    pub z: i16,
    /// Raw walkmesh triangle id.
    pub walkmesh: u16,
}

impl EntityPosition {
    /// Creates a new [`EntityPosition`]; a `None` coordinate becomes `0`.
    pub fn new(x: i16, y: i16, z: Option<i16>, walkmesh: Option<u16>) -> Self {
        Self {
            x,
            y,
            z: z.unwrap_or(0),
            walkmesh: walkmesh.unwrap_or(0),
        }
    }
}

/// Placement and facing that a script gave an entity.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntityPose {
    /// Latest placement, or `None` before the first placement.
    pub position: Option<EntityPosition>,
    /// Latest facing, or `None` before the first direction command.
    pub direction: Option<FieldRotation>,
}

/// Poses of script entities that a host keeps itself.
///
/// The init host keeps the placements and facings of init scripts here, so
/// later init opcodes read them. Other hosts keep entities here that they
/// cannot place elsewhere yet.
#[derive(Debug, Clone, Default)]
pub struct EntityPoses {
    /// Latest pose of each placed or faced entity.
    poses: HashMap<EntityIndex, EntityPose>,
}

impl EntityPoses {
    /// Places an entity.
    ///
    /// A `None` coordinate keeps the entity's value, or `0` for an entity
    /// without a position.
    pub fn place(
        &mut self,
        entity: EntityIndex,
        x: i16,
        y: i16,
        z: Option<i16>,
        walkmesh: Option<u16>,
    ) {
        let pose = self.poses.entry(entity).or_default();
        match &mut pose.position {
            Some(position) => {
                position.x = x;
                position.y = y;
                if let Some(z) = z {
                    position.z = z;
                }
                if let Some(walkmesh) = walkmesh {
                    position.walkmesh = walkmesh;
                }
            }
            None => pose.position = Some(EntityPosition::new(x, y, z, walkmesh)),
        }
    }

    /// Applies the placement or direction of a movement command; other
    /// commands change nothing.
    pub fn record(&mut self, command: &MovementCommand) {
        match command {
            MovementCommand::SetEntityPosition {
                entity,
                x,
                y,
                z,
                walkmesh,
            } => self.place(entity.clone(), *x, *y, *z, *walkmesh),
            MovementCommand::SetEntityDirection { entity, direction } => {
                self.face(entity.clone(), *direction)
            }
            _ => {}
        }
    }

    /// Turns an entity to `direction`.
    pub fn face(&mut self, entity: EntityIndex, direction: FieldRotation) {
        self.poses.entry(entity).or_default().direction = Some(direction);
    }

    /// Returns the position of a placed entity.
    pub fn position(&self, entity: &EntityIndex) -> Option<EntityPosition> {
        self.poses.get(entity)?.position
    }

    /// Returns the facing of an entity, or `0` before its first direction
    /// command.
    pub fn direction(&self, entity: &EntityIndex) -> FieldRotation {
        self.poses
            .get(entity)
            .and_then(|pose| pose.direction)
            .unwrap_or(FieldRotation::from_raw(0))
    }

    /// Removes and returns the pose of an entity.
    pub fn take(&mut self, entity: &EntityIndex) -> Option<EntityPose> {
        self.poses.remove(entity)
    }

    /// Forgets every pose.
    pub fn clear(&mut self) {
        self.poses.clear();
    }
}
