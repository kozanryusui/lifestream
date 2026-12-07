//! Cloud demonstration loadout capture and restoration live here.
//!
//! The host retains the snapshot until restoration. Memory operations replace
//! only the captured equipment, materia, and menu party; field ordering and
//! character availability remain under their existing owners.

use crate::{FF7Memory, MateriaInstance};
use lifestream_formats::{ArmorId, CharacterId, Equipped, WeaponId, PARTY_SLOT_COUNT};

use std::{array, mem};

/// Captures the equipment, materia, and menu party used by Cloud's demonstration.
///
/// The host owns this temporary value outside persistent save state. HP/MP,
/// accessories, field party order, and availability and locking masks are excluded.
#[derive(Debug, Clone)]
pub struct CloudLoadoutSnapshot {
    /// Menu party identities at capture time, including empty positions.
    party: [CharacterId; PARTY_SLOT_COUNT],
    /// Cloud's equipped weapon at capture time.
    weapon: Equipped<WeaponId>,
    /// Cloud's equipped armor at capture time.
    armor: Equipped<ArmorId>,
    /// First three party stock positions, preserving materia progression and holes.
    stock: [Option<MateriaInstance>; 3],
    /// Cloud's eight weapon sockets, preserving materia progression and holes.
    weapon_materia: [Option<MateriaInstance>; 8],
    /// Cloud's eight armor sockets, preserving materia progression and holes.
    armor_materia: [Option<MateriaInstance>; 8],
}

impl FF7Memory {
    /// Captures Cloud's demonstration loadout and clears its materia positions.
    ///
    /// Weapon id zero replaces Cloud's weapon without an inventory exchange.
    /// Armor and menu party remain unchanged. The caller retains the returned
    /// [`CloudLoadoutSnapshot`] and refreshes catalog-derived HP/MP maxima.
    pub fn capture_cloud_loadout(&mut self) -> CloudLoadoutSnapshot {
        let record = &mut self.savemap.character_records[0];
        CloudLoadoutSnapshot {
            party: self.savemap.party_slots,
            // The default weapon identity is zero, the demonstration's Buster Sword.
            weapon: mem::replace(&mut record.weapon, Equipped::Kernel(WeaponId::default())),
            armor: record.armor.clone(),
            stock: array::from_fn(|index| self.savemap.party_materia[index].take()),
            weapon_materia: mem::replace(&mut record.materia_weapon, array::from_fn(|_| None)),
            armor_materia: mem::replace(&mut record.materia_armor, array::from_fn(|_| None)),
        }
    }

    /// Restores the captured loadout and menu party without inventory exchanges.
    ///
    /// Demonstration materia in the captured positions is discarded. Stock
    /// beyond the first three positions and all uncaptured state stay unchanged.
    /// The caller refreshes catalog-derived HP/MP maxima afterward.
    pub fn restore_cloud_loadout(&mut self, snapshot: CloudLoadoutSnapshot) {
        let record = &mut self.savemap.character_records[0];
        record.weapon = snapshot.weapon;
        record.armor = snapshot.armor;
        record.materia_weapon = snapshot.weapon_materia;
        record.materia_armor = snapshot.armor_materia;
        for (target, saved) in self.savemap.party_materia.iter_mut().zip(snapshot.stock) {
            *target = saved;
        }
        // Party setters grant availability; restoring this snapshot must not.
        self.savemap.party_slots = snapshot.party;
    }
}
