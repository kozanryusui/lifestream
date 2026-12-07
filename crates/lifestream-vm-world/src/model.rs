//! Names world actor models and selectable render resources.
//!
//! Numeric IDs enter through [`WorldModel::try_from`]. VM commands and scene state
//! use these identities even when a source render resource is unresolved. The
//! alternate Highwind identifies a render resource and retains script ID 3.

use anyhow::{anyhow, Result};

/// Identifies a world actor or selectable render resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum WorldModel {
    /// Logical model 0: Cloud.
    Cloud = 0,
    /// Logical model 1: Tifa.
    Tifa = 1,
    /// Logical model 2: Cid.
    Cid = 2,
    /// Logical model 3: Highwind.
    Highwind = 3,
    /// Logical model 4: Chocobo.
    Chocobo = 4,
    /// Logical model 5: TinyBronco.
    TinyBronco = 5,
    /// Logical model 6: Buggy.
    Buggy = 6,
    /// Logical model 7: JunonCannon.
    JunonCannon = 7,
    /// Logical model 8: Warship.
    Warship = 8,
    /// Logical model 9: Tail.
    Tail = 9,
    /// Logical model 10: DiamondWeapon.
    DiamondWeapon = 10,
    /// Logical model 11: UltimaWeapon.
    UltimaWeapon = 11,
    /// Logical model 12: FortCondor.
    FortCondor = 12,
    /// Logical model 13: Submarine.
    Submarine = 13,
    /// Logical model 14: GoldSaucer.
    GoldSaucer = 14,
    /// Logical model 15: Rocket.
    Rocket = 15,
    /// Logical model 16: RocketBase.
    RocketBase = 16,
    /// Logical model 17: Gelnika.
    Gelnika = 17,
    /// Logical model 18: UnderwaterReactor.
    UnderwaterReactor = 18,
    /// Logical model 19: RiddenChocobo.
    RiddenChocobo = 19,
    /// Logical model 20: MidgarCannon.
    MidgarCannon = 20,
    /// Logical model 21: snow pole A.
    SnowPoleA = 21,
    /// Logical model 22: snow pole B.
    SnowPoleB = 22,
    /// Logical model 23: snow pole C.
    SnowPoleC = 23,
    /// Logical model 24: Barrier.
    Barrier = 24,
    /// Logical model 25: Rock.
    Rock = 25,
    /// Logical model 26: CoralKey.
    CoralKey = 26,
    /// Logical model 27: UnderwaterObject.
    UnderwaterObject = 27,
    /// Logical model 28: SubmarineVariant.
    SubmarineVariant = 28,
    /// Logical model 29: RubyWeapon.
    RubyWeapon = 29,
    /// Logical model 30: EmeraldWeapon.
    EmeraldWeapon = 30,
    /// Logical model 31; the source resource is unresolved.
    Unresolved31 = 31,
    /// Logical model 32; the source resource is unresolved.
    Unresolved32 = 32,
    /// Logical model 33; the source resource is unresolved.
    Unresolved33 = 33,
    /// Logical model 34; the source resource is unresolved.
    Unresolved34 = 34,
    /// Logical model 35; the source resource is unresolved.
    Unresolved35 = 35,
    /// Logical model 36; the source resource is unresolved.
    Unresolved36 = 36,
    /// Logical model 37; the source resource is unresolved.
    Unresolved37 = 37,
    /// Logical model 38; the source resource is unresolved.
    Unresolved38 = 38,
    /// Logical model 39; the source resource is unresolved.
    Unresolved39 = 39,
    /// Logical model 40; the source resource is unresolved.
    Unresolved40 = 40,
    /// Logical model 41: Chocobo variant A.
    ChocoboVariantA = 41,
    /// Logical model 42: Chocobo variant B.
    ChocoboVariantB = 42,
    /// Alternate Highwind render resource; script and save data use model 3.
    AlternateHighwind = 43,
}

impl TryFrom<u8> for WorldModel {
    type Error = anyhow::Error;

    /// Converts a script or save model ID into a logical identity.
    fn try_from(value: u8) -> Result<Self> {
        Ok(match value {
            0 => Self::Cloud,
            1 => Self::Tifa,
            2 => Self::Cid,
            3 => Self::Highwind,
            4 => Self::Chocobo,
            5 => Self::TinyBronco,
            6 => Self::Buggy,
            7 => Self::JunonCannon,
            8 => Self::Warship,
            9 => Self::Tail,
            10 => Self::DiamondWeapon,
            11 => Self::UltimaWeapon,
            12 => Self::FortCondor,
            13 => Self::Submarine,
            14 => Self::GoldSaucer,
            15 => Self::Rocket,
            16 => Self::RocketBase,
            17 => Self::Gelnika,
            18 => Self::UnderwaterReactor,
            19 => Self::RiddenChocobo,
            20 => Self::MidgarCannon,
            21 => Self::SnowPoleA,
            22 => Self::SnowPoleB,
            23 => Self::SnowPoleC,
            24 => Self::Barrier,
            25 => Self::Rock,
            26 => Self::CoralKey,
            27 => Self::UnderwaterObject,
            28 => Self::SubmarineVariant,
            29 => Self::RubyWeapon,
            30 => Self::EmeraldWeapon,
            31 => Self::Unresolved31,
            32 => Self::Unresolved32,
            33 => Self::Unresolved33,
            34 => Self::Unresolved34,
            35 => Self::Unresolved35,
            36 => Self::Unresolved36,
            37 => Self::Unresolved37,
            38 => Self::Unresolved38,
            39 => Self::Unresolved39,
            40 => Self::Unresolved40,
            41 => Self::ChocoboVariantA,
            42 => Self::ChocoboVariantB,
            _ => return Err(anyhow!("world model {value} is outside 0..=42")),
        })
    }
}

impl From<&WorldModel> for u8 {
    /// Encodes a logical identity for script and save data.
    /// [`WorldModel::AlternateHighwind`] uses the [`WorldModel::Highwind`] ID.
    fn from(model: &WorldModel) -> Self {
        match model {
            WorldModel::AlternateHighwind => WorldModel::Highwind as u8,
            _ => *model as u8,
        }
    }
}

impl WorldModel {
    /// Identifies playable leaders and their world actor instances.
    pub fn is_leader(&self) -> bool {
        matches!(self, Self::Cloud | Self::Tifa | Self::Cid)
    }

    /// Identifies the chocobo family, models 4, 19, 41 and 42, which carry an attached rider.
    pub fn carries_rider(&self) -> bool {
        matches!(
            self,
            Self::Chocobo | Self::RiddenChocobo | Self::ChocoboVariantA | Self::ChocoboVariantB
        )
    }

    /// Identifies models that accept script-approved vehicle control.
    pub fn is_boardable(&self) -> bool {
        matches!(
            self,
            Self::Highwind
                | Self::Chocobo
                | Self::TinyBronco
                | Self::Buggy
                | Self::Submarine
                | Self::RiddenChocobo
        )
    }
}
