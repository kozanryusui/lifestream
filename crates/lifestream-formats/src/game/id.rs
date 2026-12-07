//! Validated game identities live here.
//!
//! These values identify table and character entries after sentinel and range
//! validation.

use binrw::{BinRead, BinWrite};
use serde::{Deserialize, Serialize};

/// Defines a checked numeric identity with a fixed inclusive catalog range.
macro_rules! bounded_id {
    ($name:ident, $raw:ty, $max:expr, $summary:literal) => {
        #[doc = $summary]
        #[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize)]
        pub struct $name(
            /// Validated zero-based table index.
            $raw,
        );

        impl $name {
            /// Builds an identity when `raw` addresses its catalog table.
            pub fn new(raw: $raw) -> Option<Self> {
                (raw <= $max).then_some(Self(raw))
            }

            /// Returns the zero-based catalog identity used by serializers.
            pub fn raw(&self) -> $raw {
                self.0
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let raw = <$raw>::deserialize(deserializer)?;
                Self::new(raw).ok_or_else(|| {
                    serde::de::Error::custom(concat!("invalid ", stringify!($name), " value"))
                })
            }
        }
    };
}

bounded_id!(ItemId, u16, 0x013F, "Item identity.");
bounded_id!(WeaponId, u8, 0x7F, "Weapon identity.");
bounded_id!(ArmorId, u8, 0x1F, "Armor identity.");
bounded_id!(AccessoryId, u8, 0x1F, "Accessory identity.");
bounded_id!(MateriaId, u8, 0x7F, "Materia identity.");
bounded_id!(
    KeyItemId,
    u8,
    0x3F,
    "Key item identity: a bit of bank 1 bytes `0x40..0x47`."
);

/// Identifies a Lifestream extended item, outside the item ids of the game data.
///
/// Extended items are items that the game data and the native inventory
/// cannot hold, such as randomizer keys and extended equipment. Their owners
/// keep them in the save extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExtItemId(pub u32);

/// Holds the item in an equipment slot of a character record.
///
/// Records read from game data or native saves hold [`Equipped::Kernel`]
/// items. The native record layout writes an [`Equipped::Extended`] item as
/// its stand-in; the save extension keeps the extended item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Equipped<T> {
    /// Item of the game data.
    Kernel(T),
    /// Lifestream extended item.
    Extended {
        /// Extended item identity.
        id: ExtItemId,
        /// Game data item that native saves hold in place of the item;
        /// [`None`] leaves an accessory slot empty. Weapon and armor slots
        /// need a stand-in.
        stand_in: Option<T>,
    },
}

impl<T> Equipped<T> {
    /// Returns the game data item, or [`None`] for an extended item.
    pub fn kernel(&self) -> Option<&T> {
        match self {
            Self::Kernel(item) => Some(item),
            Self::Extended { .. } => None,
        }
    }

    /// Returns the game data item that the native record layout holds.
    pub fn native(&self) -> Option<&T> {
        match self {
            Self::Kernel(item) => Some(item),
            Self::Extended { stand_in, .. } => stand_in.as_ref(),
        }
    }
}

impl From<&WeaponId> for ItemId {
    /// Converts a weapon-table identity into its unified inventory identity.
    fn from(value: &WeaponId) -> Self {
        Self(u16::from(value.raw()) + 0x080)
    }
}

impl From<&ArmorId> for ItemId {
    /// Converts an armor-table identity into its unified inventory identity.
    fn from(value: &ArmorId) -> Self {
        Self(u16::from(value.raw()) + 0x100)
    }
}

impl From<&AccessoryId> for ItemId {
    /// Converts an accessory-table identity into its unified inventory identity.
    fn from(value: &AccessoryId) -> Self {
        Self(u16::from(value.raw()) + 0x120)
    }
}

/// Character identity encoded by game data records.
#[derive(BinRead, BinWrite, Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[brw(repr = u8)]
pub enum CharacterId {
    /// Cloud Strife.
    Cloud = 0,
    /// Barret Wallace.
    Barret = 1,
    /// Tifa Lockhart.
    Tifa = 2,
    /// Aeris Gainsborough.
    Aeris = 3,
    /// Red XIII, the playable character with raw ID `4`.
    RedXIII = 4,
    /// Yuffie Kisaragi.
    Yuffie = 5,
    /// Cait Sith, the playable character with raw ID `6`.
    CaitSith = 6,
    /// Vincent Valentine.
    Vincent = 7,
    /// Cid Highwind.
    Cid = 8,
    /// Young Cloud, the party character with raw ID `9`.
    YoungCloud = 9,
    /// Sephiroth, the party character with raw ID `10`.
    Sephiroth = 10,
    /// Chocobo party placeholder.
    Chocobo = 11,
    /// Empty party slot.
    None = 0xFE,
    /// Blocked party slot.
    Blocked = 0xFF,
}

impl CharacterId {
    /// Converts a scalar serialized identifier into a character identity.
    pub fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Cloud),
            1 => Some(Self::Barret),
            2 => Some(Self::Tifa),
            3 => Some(Self::Aeris),
            4 => Some(Self::RedXIII),
            5 => Some(Self::Yuffie),
            6 => Some(Self::CaitSith),
            7 => Some(Self::Vincent),
            8 => Some(Self::Cid),
            9 => Some(Self::YoungCloud),
            10 => Some(Self::Sephiroth),
            11 => Some(Self::Chocobo),
            0xFE => Some(Self::None),
            0xFF => Some(Self::Blocked),
            _ => None,
        }
    }

    /// Returns the scalar serialized identifier.
    pub fn to_raw(&self) -> u8 {
        match self {
            Self::Cloud => 0,
            Self::Barret => 1,
            Self::Tifa => 2,
            Self::Aeris => 3,
            Self::RedXIII => 4,
            Self::Yuffie => 5,
            Self::CaitSith => 6,
            Self::Vincent => 7,
            Self::Cid => 8,
            Self::YoungCloud => 9,
            Self::Sephiroth => 10,
            Self::Chocobo => 11,
            Self::None => 0xFE,
            Self::Blocked => 0xFF,
        }
    }
}
