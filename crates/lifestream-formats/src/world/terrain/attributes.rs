//! Decodes packed terrain identities and gameplay attributes.
//!
//! Identity ranges follow the encoding. Runtime terrain rules and catalog lookup
//! remain with consumers; unknown attribute bits stay available.

use anyhow::ensure;

/// Classifies a triangle for mesh events and random encounter checks.
/// Values 1 and 2 have no known behavioral distinction.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriangleSpecial {
    /// Value 0 permits random encounter checks and clears the mesh-event latch.
    EncounterEligible = 0,
    /// Value 1 suppresses random encounter checks and clears the mesh-event latch.
    EncounterSuppressed1 = 1,
    /// Value 2 suppresses random encounter checks and clears the mesh-event latch.
    EncounterSuppressed2 = 2,
    /// Value 3 selects mesh event 0 and suppresses random encounter checks.
    MeshEvent0 = 3,
    /// Value 4 selects mesh event 1 and suppresses random encounter checks.
    MeshEvent1 = 4,
    /// Value 5 selects mesh event 2 and suppresses random encounter checks.
    MeshEvent2 = 5,
    /// Value 6 selects mesh event 3 and suppresses random encounter checks.
    MeshEvent3 = 6,
    /// Value 7 selects mesh event 4 and suppresses random encounter checks.
    /// It also resets special motion for non-submarine players.
    MeshEvent4 = 7,
}

impl TriangleSpecial {
    /// Decodes the low three bits as a triangle classification.
    pub fn from_bits(bits: u8) -> Self {
        match bits & 7 {
            0 => Self::EncounterEligible,
            1 => Self::EncounterSuppressed1,
            2 => Self::EncounterSuppressed2,
            3 => Self::MeshEvent0,
            4 => Self::MeshEvent1,
            5 => Self::MeshEvent2,
            6 => Self::MeshEvent3,
            _ => Self::MeshEvent4,
        }
    }

    /// Returns the mesh event slot selected by the triangle, if any.
    pub fn event_index(&self) -> Option<u8> {
        match self {
            Self::EncounterEligible | Self::EncounterSuppressed1 | Self::EncounterSuppressed2 => {
                None
            }
            Self::MeshEvent0 => Some(0),
            Self::MeshEvent1 => Some(1),
            Self::MeshEvent2 => Some(2),
            Self::MeshEvent3 => Some(3),
            Self::MeshEvent4 => Some(4),
        }
    }
}

impl From<&TriangleSpecial> for u8 {
    /// Returns the three-bit triangle classification used by script queries.
    fn from(special: &TriangleSpecial) -> Self {
        *special as u8
    }
}

impl TryFrom<u8> for TriangleSpecial {
    type Error = anyhow::Error;

    /// Decodes a three-bit triangle classification at an input boundary.
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        ensure!(value <= 7, "triangle special value outside 0..=7");
        Ok(Self::from_bits(value))
    }
}

/// Names the 32 terrain classifications encoded by world triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum TerrainType {
    /// Type 0: grass.
    Grass = 0,
    /// Type 1: forest.
    Forest = 1,
    /// Type 2: mountain.
    Mountain = 2,
    /// Type 3: sea.
    Sea = 3,
    /// Type 4: river crossing.
    RiverCrossing = 4,
    /// Type 5: river.
    River = 5,
    /// Type 6: water.
    Water = 6,
    /// Type 7: swamp.
    Swamp = 7,
    /// Type 8: desert.
    Desert = 8,
    /// Type 9: wasteland.
    Wasteland = 9,
    /// Type 10: snow.
    Snow = 10,
    /// Type 11: riverside.
    Riverside = 11,
    /// Type 12: cliff.
    Cliff = 12,
    /// Type 13: Corel Bridge.
    CorelBridge = 13,
    /// Type 14: Wutai Bridge.
    WutaiBridge = 14,
    /// Type 15: underwater tunnel.
    UnderwaterTunnel = 15,
    /// Type 16: hill side.
    Hillside = 16,
    /// Type 17: beach.
    Beach = 17,
    /// Type 18: submarine pen.
    SubPen = 18,
    /// Type 19: canyon.
    Canyon = 19,
    /// Type 20: mountain pass.
    MountainPass = 20,
    /// Type 21: classification with an unknown name.
    Unknown21 = 21,
    /// Type 22: waterfall.
    Waterfall = 22,
    /// Type 23: unused classification.
    Unused23 = 23,
    /// Type 24: Gold Saucer desert.
    GoldSaucerDesert = 24,
    /// Type 25: jungle.
    Jungle = 25,
    /// Type 26: second sea classification.
    Sea2 = 26,
    /// Type 27: Northern Cave.
    NorthernCave = 27,
    /// Type 28: Gold Saucer desert border.
    GoldSaucerDesertBorder = 28,
    /// Type 29: bridgehead.
    Bridgehead = 29,
    /// Type 30: back entrance.
    BackEntrance = 30,
    /// Type 31: unused classification.
    Unused31 = 31,
}

impl TerrainType {
    /// Decodes the low five terrain bits from a packed triangle attribute.
    pub fn from_packed(low: u8) -> Self {
        match low & 0x1f {
            0 => Self::Grass,
            1 => Self::Forest,
            2 => Self::Mountain,
            3 => Self::Sea,
            4 => Self::RiverCrossing,
            5 => Self::River,
            6 => Self::Water,
            7 => Self::Swamp,
            8 => Self::Desert,
            9 => Self::Wasteland,
            10 => Self::Snow,
            11 => Self::Riverside,
            12 => Self::Cliff,
            13 => Self::CorelBridge,
            14 => Self::WutaiBridge,
            15 => Self::UnderwaterTunnel,
            16 => Self::Hillside,
            17 => Self::Beach,
            18 => Self::SubPen,
            19 => Self::Canyon,
            20 => Self::MountainPass,
            21 => Self::Unknown21,
            22 => Self::Waterfall,
            23 => Self::Unused23,
            24 => Self::GoldSaucerDesert,
            25 => Self::Jungle,
            26 => Self::Sea2,
            27 => Self::NorthernCave,
            28 => Self::GoldSaucerDesertBorder,
            29 => Self::Bridgehead,
            30 => Self::BackEntrance,
            _ => Self::Unused31,
        }
    }
}

/// Supplies gameplay attributes attached to an unbent terrain triangle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerrainAttributes {
    /// Terrain classification supplied by the triangle.
    pub terrain: TerrainType,
    /// Triangle classification for encounter checks and mesh events.
    pub special: TriangleSpecial,
    /// Five-bit encounter area in 0..=31, before runtime table clamping.
    pub encounter_area: u8,
    /// Chocobo-encounter eligibility supplied by the triangle.
    pub chocobo: bool,
    /// Attribute bit 14, whose meaning is unknown.
    pub unknown_bit_14: bool,
}

impl TerrainAttributes {
    /// Decodes gameplay bits while leaving the overlapping texture bit to its caller.
    pub(super) fn decode(low: u8, texture_and_flags: u16) -> Self {
        let special = TriangleSpecial::from_bits(low >> 5);
        Self {
            terrain: TerrainType::from_packed(low),
            special,
            encounter_area: ((texture_and_flags >> 9) & 0x1f) as u8,
            chocobo: texture_and_flags & 0x8000 != 0,
            unknown_bit_14: texture_and_flags & 0x4000 != 0,
        }
    }

    /// Returns the packed attribute byte and the attribute bits 9 to 15 of the texture word.
    ///
    /// The texture word bits 0 to 8 stay 0 for the caller's texture ID.
    pub fn encode(&self) -> (u8, u16) {
        let low = (self.terrain as u8) | (u8::from(&self.special) << 5);
        let high = (u16::from(self.encounter_area & 0x1f) << 9)
            | (u16::from(self.unknown_bit_14) << 14)
            | (u16::from(self.chocobo) << 15);
        (low, high)
    }
}
