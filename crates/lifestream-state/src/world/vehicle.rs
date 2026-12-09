//! Sets the ownership flags of the world map vehicles.
//!
//! The world map shows a vehicle when its ownership flag is set and places it
//! at the vehicle's saved position slot.

use crate::{BankId, FF7Memory, WorldPlacementSlot};

use anyhow::Result;
use lifestream_formats::world::snapshot::WorldEntityPosition;

/// Lists the vehicles that the world map can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldVehicle {
    /// The Highwind airship.
    Highwind,
    /// The Buggy.
    Buggy,
    /// The Tiny Bronco plane on water.
    TinyBronco,
    /// The gray submarine of a won submarine chase.
    Submarine,
}

impl WorldVehicle {
    /// Returns the world model id of the vehicle.
    pub fn model(&self) -> u8 {
        match self {
            Self::Highwind => 3,
            Self::Buggy => 6,
            Self::TinyBronco => 5,
            Self::Submarine => 13,
        }
    }

    /// Returns the placement slot that the world map saves the vehicle in.
    fn slot(&self) -> WorldPlacementSlot {
        match self {
            Self::Highwind | Self::Buggy => WorldPlacementSlot::LargeVehicle,
            Self::TinyBronco => WorldPlacementSlot::SmallVehicle,
            Self::Submarine => WorldPlacementSlot::Submarine,
        }
    }
}

/// Places a vehicle on the world map, in world units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VehiclePlacement {
    /// X coordinate: mesh column times `0x2000` plus the X inside the mesh.
    pub x: i32,
    /// Height.
    pub y: i32,
    /// Z coordinate: mesh row times `0x2000` plus the Z inside the mesh.
    pub z: i32,
    /// Heading in native units, `0x1000` per turn.
    pub heading: u16,
}

impl FF7Memory {
    /// Sets the saved world map position of `vehicle`.
    ///
    /// The position goes to the vehicle's placement slot, unless the slot holds
    /// another vehicle that the player owns; then it goes to the extra
    /// positions of the save extension. The Tiny Bronco takes its slot only
    /// when the slot already holds it, because the slot also belongs to the
    /// ridden chocobo.
    pub fn place_vehicle(
        &mut self,
        vehicle: &WorldVehicle,
        placement: &VehiclePlacement,
    ) -> Result<()> {
        let mut snapshot = self.world_snapshot()?;
        let position = WorldEntityPosition {
            model: vehicle.model(),
            x: placement.x,
            y: placement.y,
            z: placement.z,
            heading: placement.heading,
        };
        let index = vehicle.slot() as usize;
        let holder = snapshot.entities[index].model;
        let other_owned = match vehicle {
            WorldVehicle::Highwind => {
                holder == WorldVehicle::Buggy.model() && self.owns_vehicle_bit(0x01)
            }
            WorldVehicle::Buggy => {
                holder == WorldVehicle::Highwind.model() && self.owns_vehicle_bit(0x10)
            }
            // A chocobo that is out on the running world map takes the slot
            // when the map saves, also when the slot does not hold it yet.
            WorldVehicle::TinyBronco => holder != position.model,
            WorldVehicle::Submarine => false,
        };
        snapshot
            .extra_entities
            .retain(|extra| extra.model != position.model);
        if other_owned {
            snapshot.extra_entities.push(position);
        } else {
            snapshot.entities[index] = position;
        }
        self.write_world_snapshot(&snapshot)
    }

    /// Returns whether the save holds a world map position for `model`.
    ///
    /// The world map creates a model without a saved position at the origin
    /// and saves it there, so a position at X 0 and Z 0 counts as absent.
    pub fn has_world_position(&self, model: u8) -> Result<bool> {
        let snapshot = self.world_snapshot()?;
        Ok(snapshot
            .entities
            .iter()
            .chain(&snapshot.extra_entities)
            .find(|position| position.model == model)
            .is_some_and(|position| position.x != 0 || position.z != 0))
    }

    /// Returns whether bank 1 byte 127 has the vehicle ownership bits of `mask`.
    fn owns_vehicle_bit(&self, mask: u8) -> bool {
        self.read_u8(&BankId::Bank1U8, 127) & mask != 0
    }

    /// Sets the flags that make the world map show `vehicle` as owned and usable.
    pub fn give_vehicle(&mut self, vehicle: &WorldVehicle) {
        match vehicle {
            // Bank 1 byte 127 bit 4 owns the Highwind; bit 3 would park it at Rocket Town.
            WorldVehicle::Highwind => self.change_bits(BankId::Bank1U8, 127, 0x10, 0x08),
            // Bit 0 owns the Buggy; bank 2 byte 207 bits 1 and 2 keep it from
            // breaking down at Cosmo Canyon, bit 7 would show it broken.
            WorldVehicle::Buggy => {
                self.change_bits(BankId::Bank1U8, 127, 0x01, 0);
                self.change_bits(BankId::Bank2U8, 207, 0x06, 0x80);
            }
            // Bit 2 owns the Tiny Bronco; bank 2 byte 207 bit 4 would mark it wrecked.
            WorldVehicle::TinyBronco => {
                self.change_bits(BankId::Bank1U8, 127, 0x04, 0);
                self.change_bits(BankId::Bank2U8, 207, 0, 0x10);
            }
            // Bank 4 byte 80 bit 3 owns the gray submarine (colour 1) of a won
            // chase; it also spawns the sunken red submarine underwater, whose
            // contact enters `subin_1b`. Byte 82 bit 2 would own the red one
            // of a lost chase, without the sunken submarine. Bank 1 byte 122
            // bit 2 marks the first surfacing as done: without it, the start
            // event of the submarine drives it east for 75 steps and lets out
            // a party that is not aboard.
            WorldVehicle::Submarine => {
                self.change_bits(BankId::Bank4U8, 80, 0x08, 0);
                self.change_bits(BankId::Bank1U8, 122, 0x04, 0);
            }
        }
    }

    /// Sets the saved world map position of the party leader, which a world
    /// entry at the leader's saved position, such as arrival 53, restores.
    pub fn place_world_leader(&mut self, placement: &VehiclePlacement) -> Result<()> {
        let mut snapshot = self.world_snapshot()?;
        let leader = &mut snapshot.entities[WorldPlacementSlot::Leader as usize];
        leader.x = placement.x;
        leader.y = placement.y;
        leader.z = placement.z;
        leader.heading = placement.heading;
        self.write_world_snapshot(&snapshot)
    }

    /// Sets the saved world map position of a surface model, such as Diamond
    /// WEAPON next to the Weapon of the Weapon slot.
    ///
    /// A placement slot that holds the model takes the position, because the
    /// world map reads the slots first. Otherwise it goes to the extra
    /// positions of the save extension. The world map saves it back on
    /// leaving while the model exists.
    pub fn place_extra_world_model(
        &mut self,
        model: u8,
        placement: &VehiclePlacement,
    ) -> Result<()> {
        let mut snapshot = self.world_snapshot()?;
        let position = WorldEntityPosition {
            model,
            x: placement.x,
            y: placement.y,
            z: placement.z,
            heading: placement.heading,
        };
        snapshot.extra_entities.retain(|extra| extra.model != model);
        match snapshot
            .entities
            .iter_mut()
            .find(|entity| entity.model == model)
        {
            Some(entity) => *entity = position,
            None => snapshot.extra_entities.push(position),
        }
        self.write_world_snapshot(&snapshot)
    }

    /// Sets the bits of `set` and clears the bits of `clear` in a field bank byte.
    fn change_bits(&mut self, bank: BankId, address: u8, set: u8, clear: u8) {
        let value = self.read_u8(&bank, address);
        self.write_u8(&bank, address, (value | set) & !clear);
    }
}
