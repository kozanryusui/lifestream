//! Game-domain values live here.
//!
//! Format parsers resolve encoded identifiers, bitfields, and sentinels into
//! these values and expose them through the [`crate`] root.

mod ability;
mod element;
mod equipment;
mod id;
mod item;
mod limit;
mod materia;
mod savemap;
mod stat;
mod status;

pub use ability::{Command, MagicId, MateriaAbility, SummonId};
pub use element::Element;
pub use equipment::{ElementalDefense, EquipmentEffects, EquipmentSpecialEffect};
pub use id::{
    AccessoryId, ArmorId, CharacterId, Equipped, ExtItemId, ItemId, KeyItemId, MateriaId, WeaponId,
};
pub use item::{ItemInventorySlot, ItemSlot, ItemStack, ITEM_STACK_LIMIT, PACKED_ITEM_ID_MASK};
pub use limit::{LimitAttackSlot, LimitLevel};
pub use materia::{
    decode_packed_materia, encode_packed_materia, read_packed_materia_array,
    write_packed_materia_array, EnemySkillSet, MateriaCategory, MateriaDecodeError,
    MateriaInstance,
};
pub use savemap::{
    SavePreview, Savemap, WindowColor, WindowCornerColors, CHARACTER_RECORD_COUNT, ITEM_SLOT_COUNT,
    PARTY_MATERIA_SLOT_COUNT, PARTY_SLOT_COUNT, SAVEMAP_CHARACTER_RECORD_SIZE, SAVEMAP_SIZE,
    STOLEN_MATERIA_SLOT_COUNT,
};
pub use stat::{Stat, StatChange};
pub use status::StatusEffect;
