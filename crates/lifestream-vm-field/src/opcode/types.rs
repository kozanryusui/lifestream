//! Shared parameter types used by field opcodes.
//!
//! # The bank system
//!
//! FF7's field VM uses a "bank" system for indirect memory access. Each opcode
//! operand can be either a literal value or a memory address, controlled by a
//! bank selector nibble. When the bank nibble is 0, the operand is used as a
//! literal. When non-zero, the operand is treated as an address in the
//! specified memory bank, and the value at that address is used instead.
//!
//! Bank selectors are packed into bytes:
//! - [`Bank`]: Full byte, single bank selector.
//! - [`HighNibbleBank`]: Upper 4 bits of a byte.
//! - [`LowNibbleBank`]: Lower 4 bits of a byte.
//! - [`BankPair`]: Two nibbles packed into a byte (high = destination bank,
//!   low = source bank, though semantics vary by opcode).
//!
//! # Packed fields
//!
//! [`PriorityFunction`] packs a 3-bit priority and 5-bit script index into a
//! single byte, used by `REQ`/`REQSW`/`REQEW` opcodes for inter-entity
//! script requests.

use crate::script::{ScriptIndex, ScriptPriority};
use lifestream_formats::CharacterId;
use lifestream_state::BankId;
use lifestream_types::{
    FrameDuration, MateriaType, MenuType, NameEntryTarget, PartySelectMode, WindowId, WindowMode,
};

use anyhow::{anyhow, Result};
use binrw::{BinRead, BinResult, Endian};

/// A bank selector parsed from a full opcode byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bank {
    bank: BankId,
}

impl Bank {
    /// Returns the parsed bank identifier.
    pub fn id(&self) -> &BankId {
        &self.bank
    }
}

impl BinRead for Bank {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let position = match reader.stream_position() {
            Ok(pos) => pos.saturating_sub(1),
            Err(_) => 0,
        };

        let bank = BankId::from_raw(raw).map_err(|error| binrw::Error::Custom {
            pos: position,
            err: Box::new(error),
        })?;

        Ok(Self { bank })
    }
}

/// A bank selector stored in the high nibble of a byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighNibbleBank {
    bank: BankId,
}

impl HighNibbleBank {
    /// Returns the parsed bank identifier.
    pub fn id(&self) -> &BankId {
        &self.bank
    }
}

impl BinRead for HighNibbleBank {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let high_raw = (raw >> 4) & 0x0F;
        let position = match reader.stream_position() {
            Ok(pos) => pos.saturating_sub(1),
            Err(_) => 0,
        };

        let bank = BankId::from_raw(high_raw).map_err(|error| binrw::Error::Custom {
            pos: position,
            err: Box::new(error),
        })?;

        Ok(Self { bank })
    }
}

/// A bank selector stored in the low nibble of a byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowNibbleBank {
    bank: BankId,
}

impl LowNibbleBank {
    /// Returns the parsed bank identifier.
    pub fn id(&self) -> &BankId {
        &self.bank
    }
}

impl BinRead for LowNibbleBank {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let low_raw = raw & 0x0F;
        let position = match reader.stream_position() {
            Ok(pos) => pos.saturating_sub(1),
            Err(_) => 0,
        };

        let bank = BankId::from_raw(low_raw).map_err(|error| binrw::Error::Custom {
            pos: position,
            err: Box::new(error),
        })?;

        Ok(Self { bank })
    }
}

/// Packed memory bank pair from a single byte.
///
/// The high nibble (bits 7..4) is typically the destination/LHS bank and the
/// low nibble (bits 3..0) is the source/RHS bank, though exact semantics vary
/// by opcode. When a nibble is 0, the corresponding operand is treated as a
/// literal value rather than a memory address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BankPair {
    high: BankId,
    low: BankId,
}

impl BankPair {
    /// Returns the high-nibble bank.
    pub fn high(&self) -> &BankId {
        &self.high
    }

    /// Returns the low-nibble bank.
    pub fn low(&self) -> &BankId {
        &self.low
    }
}

impl BinRead for BankPair {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let high_raw = (raw >> 4) & 0x0F;
        let low_raw = raw & 0x0F;

        let position = reader.stream_position().unwrap_or_default();

        let high = BankId::from_raw(high_raw).map_err(|error| binrw::Error::Custom {
            pos: position,
            err: Box::new(error),
        })?;
        let low = BankId::from_raw(low_raw).map_err(|error| binrw::Error::Custom {
            pos: position,
            err: Box::new(error),
        })?;

        Ok(Self { high, low })
    }
}

/// Packed request priority and script function index.
///
/// Bit layout: `PPPFFFFF`
/// - `PPP` (bits 7..5): Priority level (0..=7).
/// - `FFFFF` (bits 4..0): Script slot index (0..=31).
#[derive(Clone, Copy, PartialEq, Eq, BinRead)]
pub struct PriorityFunction(u8);

impl PriorityFunction {
    /// Returns the typed request priority value.
    pub fn priority(&self) -> ScriptPriority {
        ScriptPriority::from_u8((self.0 >> 5) & 0x07)
    }

    /// Returns the typed 5-bit script slot index.
    pub fn function(&self) -> ScriptIndex {
        ScriptIndex::from_u8(self.0 & 0x1F)
    }
}

impl std::fmt::Debug for PriorityFunction {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PriorityFunction")
            .field("raw", &format_args!("{:#04x}", self.0))
            .field("priority", &self.priority().as_u8())
            .field("function", &self.function().as_u8())
            .finish()
    }
}

/// Comparison operation used by IF-style opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonOp {
    /// Equality comparison.
    Equal,
    /// Inequality comparison.
    NotEqual,
    /// Greater-than comparison.
    GreaterThan,
    /// Less-than comparison.
    LessThan,
    /// Greater-than-or-equal comparison.
    GreaterEqual,
    /// Less-than-or-equal comparison.
    LessEqual,
    /// Bitwise AND comparison.
    BitAnd,
    /// Bitwise XOR comparison.
    BitXor,
    /// Bitwise OR comparison.
    BitOr,
    /// Non-zero bit-test comparison.
    BitSet,
    /// Modular comparison.
    BitNotSet,
}

impl BinRead for ComparisonOp {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        let position = match reader.stream_position() {
            Ok(pos) => pos.saturating_sub(1),
            Err(_) => 0,
        };

        let op = match raw {
            0 => Self::Equal,
            1 => Self::NotEqual,
            2 => Self::GreaterThan,
            3 => Self::LessThan,
            4 => Self::GreaterEqual,
            5 => Self::LessEqual,
            6 => Self::BitAnd,
            7 => Self::BitXor,
            8 => Self::BitOr,
            9 => Self::BitSet,
            10 => Self::BitNotSet,
            _ => {
                return Err(binrw::Error::AssertFail {
                    pos: position,
                    message: format!("invalid comparison operator: {raw:#04x}"),
                });
            }
        };
        Ok(op)
    }
}

/// Parses a window operand byte into a [`WindowId`].
#[binrw::parser(reader, endian)]
pub(crate) fn window_id() -> BinResult<WindowId> {
    let raw = u8::read_options(reader, endian, ())?;
    WindowId::new(raw)
        .ok_or_else(|| invalid_operand(reader, format!("invalid window id: {raw:#04x}")))
}

/// Parses a window mode operand byte into a [`WindowMode`].
#[binrw::parser(reader, endian)]
pub(crate) fn window_mode() -> BinResult<WindowMode> {
    match u8::read_options(reader, endian, ())? {
        0 => Ok(WindowMode::Normal),
        1 => Ok(WindowMode::NoBorder),
        2 => Ok(WindowMode::Transparent),
        raw => Err(invalid_operand(
            reader,
            format!("invalid window mode: {raw:#04x}"),
        )),
    }
}

/// Builds the parse error for an invalid operand byte that ends at the reader position.
fn invalid_operand<R: std::io::Seek>(reader: &mut R, message: String) -> binrw::Error {
    let pos = match reader.stream_position() {
        Ok(position) => position.saturating_sub(1),
        Err(_) => 0,
    };
    binrw::Error::AssertFail { pos, message }
}

/// Binary switch operand where `0` means disabled and non-zero means enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinarySwitch {
    /// Disabled state.
    Disabled,
    /// Enabled state.
    Enabled,
}

impl BinarySwitch {
    /// Returns whether this switch represents an enabled state.
    pub fn enabled(&self) -> bool {
        matches!(self, Self::Enabled)
    }
}

impl BinRead for BinarySwitch {
    type Args<'a> = ();

    /// Parses a single byte. Zero maps to disabled, any non-zero value maps
    /// to enabled. The original engine treats non-zero values as truthy, and
    /// some fields use values other than 1 (e.g. `0x22` in `elmin4_2`).
    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Disabled),
            _ => Ok(Self::Enabled),
        }
    }
}

/// Binary switch operand where `0` means enabled and non-zero means disabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvertedBinarySwitch {
    /// Disabled state.
    Disabled,
    /// Enabled state.
    Enabled,
}

impl InvertedBinarySwitch {
    /// Returns whether this switch represents an enabled state.
    pub fn enabled(&self) -> bool {
        matches!(self, Self::Enabled)
    }
}

impl BinRead for InvertedBinarySwitch {
    type Args<'a> = ();

    /// Parses a single byte. Zero maps to enabled, any non-zero value maps
    /// to disabled.
    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Enabled),
            // The field elmin4_2 has a non-1 non-zero value (`0x22`) on
            // opcode `VISI` (0xC7). Preserve non-zero parsing as one branch.
            _ => Ok(Self::Disabled),
        }
    }
}

/// Movie camera packet switch operand used by [`crate::opcode::FieldOpcode::MvCam`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovieCameraPlayback {
    /// Enables `.cam` packet playback during [`crate::opcode::FieldOpcode::Movie`].
    Enabled,
    /// Disables `.cam` packet playback during [`crate::opcode::FieldOpcode::Movie`].
    Disabled,
}

impl MovieCameraPlayback {
    /// Returns whether this switch enables `.cam` packet playback.
    pub fn enabled(&self) -> bool {
        matches!(self, Self::Enabled)
    }
}

impl BinRead for MovieCameraPlayback {
    type Args<'a> = ();

    /// Parses the raw [`crate::opcode::FieldOpcode::MvCam`] byte. Raw `1`
    /// locks movie camera packets; all other values are treated as enabled
    /// because checked consumers compare the stored VM byte against `1`.
    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            1 => Ok(Self::Disabled),
            _ => Ok(Self::Enabled),
        }
    }
}

/// Minigame id used by `MINIGAME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinigameType {
    /// Bike minigame.
    Bike,
    /// Chocobo race minigame.
    ChocoboRace,
    /// Snowboard (Icicle area variant).
    SnowboardIcicle,
    /// Fort Condor strategy minigame.
    FortCondor,
    /// Submarine minigame.
    Submarine,
    /// Speed Square minigame.
    SpeedSquare,
    /// Snowboard (Gold Saucer variant).
    SnowboardGoldSaucer,
}

impl BinRead for MinigameType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Bike),
            1 => Ok(Self::ChocoboRace),
            2 => Ok(Self::SnowboardIcicle),
            3 => Ok(Self::FortCondor),
            4 => Ok(Self::Submarine),
            5 => Ok(Self::SpeedSquare),
            6 => Ok(Self::SnowboardGoldSaucer),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid minigame type: {raw:#04x}"),
            }),
        }
    }
}

/// Menu selector byte used by `MENU`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    /// Credits screen.
    Credits,
    /// Character naming screen selector.
    NameEntry,
    /// Party select screen selector with a raw mode byte.
    PartySelect,
    /// Shop screen selector.
    Shop,
    /// Main menu screen.
    MainMenu,
    /// Save screen.
    Save,
    /// Remove all materia from Yuffie event.
    YuffieMateriaSteal,
    /// Capture and strip Cloud's temporary loadout.
    StoreCloudLoadout,
    /// Restore Cloud's previously captured temporary loadout.
    RestoreCloudLoadout,
    /// Restore the Yuffie-stolen materia pool back into loadouts or inventory.
    YuffieMateriaRestore,
    /// Return a reserved departing-character loadout to inventory.
    // las4_0 (bottom of crater), parameter 0
    //   Last Sephiroth fight with Cloud alone?
    // las2_1 (left side of crater, second party split), parameter 1,2,4,5,6,7,8
    //   Whoever is chosen to go another path
    //   Aerith is gone, so no charater ID 3
    // las0_8 (crater halfpoint, first party split), parameter 1,2,4,5,6,7,8
    //   Whoever is chosen to go another path
    //   Aerith is gone, so no charater ID 3
    // ithos (medeel infirmary), parameter 2
    //   When Tifa stays with Cloud
    // blin70_03 (top of shira tower outside), parameter 1,3,4
    // blin69_1 (lobby before shinra president office), parameter 0,2
    //   When Cloud is on top alone
    //   When Tifa waits for Cloud
    // blin67_2 (shinra tower prison block), parameter 4,1
    // mds7plr1 (bottom of sector 7 pillar), parameter 3
    //   When Aerith leaves party
    // southmk2 (mako reactor air buster fight), parameter 1,2
    //   When Cloud falls down
    ReturnCharacterReservedLoadout,
    /// Abort the current field movie loop and wait for cleanup.
    // lastmap (before bizarro fight), parameter 0
    // las4_4 (jenova synthesis map), parameter 0
    //   right before battle, right after battle
    // las4_3 (second descend to jenova synthesis ), parameter 0
    // las4_2 (first descend to jenova synthesis), parameter 0
    //   called only if a random fight happens
    // white2 (currently crashes), parameter 0
    AbortMovie,
    /// Apply bike minigame HP carry-over ratios.
    // blackbgb (minigame introduction map? contains cloud on bike), parameter 0
    //   Opcode right before Motorball fight starts
    //   Adjust HP according to minigame result?
    ApplyBikeHpRatios,
    /// Check if player owns a master version of all materia of a certain type.
    /// If so, write 1 to bank 5 address 0x6F. Parameter determines materia type.
    CheckMasteredMateria,
    /// Remove one instance of every mastered materia of a certain type and
    /// give its master materia instead. Parameter determines materia type.
    GiveMasterMateria,
    /// Cache active character levels for later late-game use.
    // convil_2 (fort conder top hut), parameter 0
    //   Entity 9 (event3), script 2
    //   First opcode, wtf is going on here?
    // las4_4 (jenova synthsis map), parameter 0
    //   ?!?!?!
    CacheActiveCharacterLevels,
    /// Explicit sync point used after special menu work.
    // lastmap (last boss fights)
    //  entity 17 (HEN(sei?)) script 8
    //  right before fight 924 (safer sephiroth)
    //  adjust safer HP based on number of head kills?
    MenuSyncPoint,
}

impl BinRead for MenuKind {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0x05 => Ok(Self::Credits),
            0x06 => Ok(Self::NameEntry),
            0x07 => Ok(Self::PartySelect),
            0x08 => Ok(Self::Shop),
            0x09 => Ok(Self::MainMenu),
            0x0E => Ok(Self::Save),
            0x0F => Ok(Self::YuffieMateriaSteal),
            0x10 => Ok(Self::YuffieMateriaRestore),
            0x11 => Ok(Self::ReturnCharacterReservedLoadout),
            0x12 => Ok(Self::StoreCloudLoadout),
            0x13 => Ok(Self::RestoreCloudLoadout),
            0x14 => Ok(Self::AbortMovie),
            0x15 => Ok(Self::ApplyBikeHpRatios),
            0x16 => Ok(Self::CheckMasteredMateria),
            0x17 => Ok(Self::GiveMasterMateria),
            0x18 => Ok(Self::CacheActiveCharacterLevels),
            0x19 => Ok(Self::MenuSyncPoint),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid menu type: {raw:#04x}"),
            }),
        }
    }
}

/// Builds the menu request from the selector and the resolved parameter byte.
pub fn menu_request(menu_kind: &MenuKind, raw: u8) -> Result<MenuType> {
    match menu_kind {
        MenuKind::Credits => parse_zero_menu(raw, MenuType::Credits, "Credits"),
        MenuKind::NameEntry => Ok(MenuType::NameEntry {
            target: NameEntryTarget::from_raw(raw)
                .ok_or_else(|| anyhow!("invalid NameEntry target: {raw:#04x}"))?,
        }),
        MenuKind::PartySelect => Ok(MenuType::PartySelect {
            mode: PartySelectMode::from_raw(raw)
                .ok_or_else(|| anyhow!("invalid PartySelect mode: {raw:#04x}"))?,
        }),
        MenuKind::Shop => Ok(MenuType::Shop { shop_id: raw }),
        MenuKind::MainMenu => parse_zero_menu(raw, MenuType::MainMenu, "MainMenu"),
        MenuKind::Save => parse_zero_menu(raw, MenuType::Save, "Save"),
        MenuKind::YuffieMateriaSteal => {
            parse_zero_menu(raw, MenuType::YuffieMateriaSteal, "YuffieMateriaSteal")
        }
        MenuKind::YuffieMateriaRestore => {
            parse_zero_menu(raw, MenuType::YuffieMateriaRestore, "YuffieMateriaRestore")
        }
        MenuKind::StoreCloudLoadout => {
            parse_zero_menu(raw, MenuType::StoreCloudLoadout, "StoreCloudLoadout")
        }
        MenuKind::RestoreCloudLoadout => {
            parse_zero_menu(raw, MenuType::RestoreCloudLoadout, "RestoreCloudLoadout")
        }
        MenuKind::ReturnCharacterReservedLoadout => Ok(MenuType::UnequipCharacterLoadout {
            character: CharacterId::from_raw(raw).ok_or_else(|| {
                anyhow!("invalid ReturnCharacterReservedLoadout character id: {raw:#04x}")
            })?,
        }),
        MenuKind::AbortMovie => parse_zero_menu(raw, MenuType::AbortMovie, "AbortMovie"),
        MenuKind::ApplyBikeHpRatios => {
            parse_zero_menu(raw, MenuType::ApplyBikeHpRatios, "ApplyBikeHpRatios")
        }
        MenuKind::CheckMasteredMateria => Ok(MenuType::CheckMasteredMateria {
            materia_type: MateriaType::from_raw(raw)
                .ok_or_else(|| anyhow!("invalid CheckMasteredMateria type: {raw:#04x}"))?,
        }),
        MenuKind::GiveMasterMateria => Ok(MenuType::GiveMasterMateria {
            materia_type: MateriaType::from_raw(raw)
                .ok_or_else(|| anyhow!("invalid GiveMasterMateria type: {raw:#04x}"))?,
        }),
        MenuKind::CacheActiveCharacterLevels => parse_zero_menu(
            raw,
            MenuType::CacheActiveCharacterLevels,
            "CacheActiveCharacterLevels",
        ),
        MenuKind::MenuSyncPoint => parse_zero_menu(raw, MenuType::MenuSyncPoint, "MenuSyncPoint"),
    }
}

/// Returns `menu_request` when `raw` is `0` and an error naming `label` otherwise.
fn parse_zero_menu(raw: u8, menu_request: MenuType, label: &str) -> Result<MenuType> {
    if raw == 0 {
        return Ok(menu_request);
    }

    Err(anyhow!("{label} requires parameter 0, got {raw:#04x}"))
}

/// Map display mode operand for `MPDSP`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapDisplayMode {
    /// `MPDSP 0`: normal field presentation.
    #[default]
    Normal,
    /// `MPDSP 1`: hidden map presentation used around the Junon gas-chamber movie.
    Hidden,
}

impl MapDisplayMode {
    /// Returns whether helper overlays are hidden while this display mode is active.
    pub fn suppresses_helpers(&self) -> bool {
        match self {
            Self::Normal => false,
            Self::Hidden => true,
        }
    }
}

impl BinRead for MapDisplayMode {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or_default();
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Normal),
            1 => Ok(Self::Hidden),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid MPDSP map display mode: {raw:#04x}"),
            }),
        }
    }
}

/// Background layer selector used by `BGPDH`.
///
/// FF7 accepts only layer values `2` and `3`, which target the third and
/// fourth background layers respectively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundDepthLayer {
    /// Third background layer (`2`).
    Third,
    /// Fourth background layer (`3`).
    Fourth,
}

impl BackgroundDepthLayer {
    /// Returns the raw field-script layer value.
    pub fn raw(&self) -> u8 {
        match self {
            Self::Third => 2,
            Self::Fourth => 3,
        }
    }
}

impl BinRead for BackgroundDepthLayer {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            2 => Ok(Self::Third),
            3 => Ok(Self::Fourth),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid BGPDH layer value: {raw:#04x}"),
            }),
        }
    }
}

/// Game-specific parameter used by `MINIGAME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
pub struct MinigameValue(u8);

impl MinigameValue {
    /// Returns the raw byte value.
    pub fn raw(&self) -> u8 {
        self.0
    }
}

/// Window numeric overlay mode used by `WSPCL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSpecialType {
    /// No numeric overlay.
    None,
    /// Clock display (`00:00`).
    Clock,
    /// Six-digit display (`000000`).
    Numeric,
}

impl BinRead for WindowSpecialType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::None),
            1 => Ok(Self::Clock),
            2 => Ok(Self::Numeric),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid window special type: {raw:#04x}"),
            }),
        }
    }
}

/// Shake pattern selector used by `SHAKE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShakeType {
    /// Stop shake and return camera offset to zero.
    Stop,
    /// Shake along X axis.
    XAxis,
    /// Shake along Y axis.
    YAxis,
    /// Shake along both axes.
    BothAxes,
}

impl BinRead for ShakeType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Stop),
            1 => Ok(Self::XAxis),
            2 => Ok(Self::YAxis),
            3 => Ok(Self::BothAxes),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid shake type: {raw:#04x}"),
            }),
        }
    }
}

/// Scroll interpolation selector used by `SCRLC`, `SCRLA`, and `SCRLP`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraScrollType {
    /// No tweening (`1` in script data), represented as an instant move.
    Instant,
    /// Linear interpolation (`2` in script data).
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = step / total_steps`.
    Linear,
    /// Cosine ease-in/ease-out interpolation (`3` in script data).
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = (cos(pi * step / total_steps + pi) + 1) / 2`.
    Cosine,
}

impl BinRead for CameraScrollType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            1 => Ok(Self::Instant),
            2 => Ok(Self::Linear),
            3 => Ok(Self::Cosine),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid camera scroll type: {raw:#04x}"),
            }),
        }
    }
}

/// Ladder key-direction selector used by `LADER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderAdvanceKey {
    /// Forward uses Down, backward uses Up.
    DownUp,
    /// Forward uses Up, backward uses Down.
    UpDown,
    /// Forward uses Right, backward uses Left.
    RightLeft,
    /// Forward uses Left, backward uses Right.
    LeftRight,
}

impl BinRead for LadderAdvanceKey {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::DownUp),
            1 => Ok(Self::UpDown),
            2 => Ok(Self::RightLeft),
            3 => Ok(Self::LeftRight),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid ladder advance key selector: {raw:#04x}"),
            }),
        }
    }
}

/// Movement interpolation selector used by `OFST`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OffsetMovementType {
    /// Apply the offset immediately without interpolation.
    Instant,
    /// Linear interpolation over the specified duration.
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = step / total_steps`.
    Linear(FrameDuration),
    /// Cosine ease-in/ease-out interpolation over the specified duration.
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = (cos(pi * step / total_steps + pi) + 1) / 2`.
    Cosine(FrameDuration),
}

impl BinRead for OffsetMovementType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Instant),
            1 => Ok(Self::Linear(FrameDuration(1))),
            2 => Ok(Self::Cosine(FrameDuration(1))),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid offset movement type: {raw:#04x}"),
            }),
        }
    }
}

/// Turn-side selector used by turn opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnSide {
    /// Rotate clockwise.
    Clockwise,
    /// Rotate counterclockwise.
    CounterClockwise,
    /// Rotate via the shortest direction.
    Closest,
    /// Rotate from the current facing to this target without wrapping it to
    /// one turn, in 256 steps per turn (`TURN`). Opcode bytes never decode to
    /// this variant.
    Unwrapped(i16),
}

impl BinRead for TurnSide {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::CounterClockwise),
            1 => Ok(Self::Clockwise),
            2 => Ok(Self::Closest),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid turn side: {raw:#04x}"),
            }),
        }
    }
}

/// Turn interpolation selector used by `TURNGEN` and `TURN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnInterpolation {
    /// Constant angular step size.
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = step / total_steps`.
    Linear,
    /// Cosine ease-in/ease-out angular step.
    ///
    /// Interpolation coefficient:
    /// `k(step, total_steps) = (cos(pi * step / total_steps + pi) + 1) / 2`.
    Cosine,
}

impl BinRead for TurnInterpolation {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            1 => Ok(Self::Linear),
            2 => Ok(Self::Cosine),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid turn interpolation: {raw:#04x}"),
            }),
        }
    }
}

/// Fade selector shared by `FADE` and `NFADE`.
///
/// Naming convention for timed variants: `[Inverse]{Blend}Fade{In|Out}`.
/// `Inverse` selects the `field_fade_render_inverse_color_overlay`
/// renderer; otherwise the `field_fade_render_color_overlay` renderer is
/// used. `Additive` selects the additive overlay quad; otherwise the alpha
/// quad is used. `In` ramps progress down (overlay clears, scene appears);
/// `Out` ramps progress up (overlay fills, scene hides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FadeType {
    /// Type 0: clear the active overlay immediately. Shared by `FADE` and
    /// `NFADE`.
    ClearInstant,
    /// Type 1: alpha-blended color overlay, scene fades in. Flags
    /// requests whose RGB falls in the "midrange" set
    /// (`any channel in [0x15, 0xdb]`) so the renderer latches the
    /// background modulation path instead of the standard alpha quad.
    /// Later type 1/2 requests keep using that path until type 0 cleanup,
    /// field-load reset, or a solid-black type 1/2 request clears it.
    ColorOverlayFadeIn,
    /// Type 2: alpha-blended color overlay, scene fades out. Same
    /// latched modulation path as [`FadeType::ColorOverlayFadeIn`].
    ColorOverlayFadeOut,
    /// Type 3: 34-frame engine-driven fade-to-black countdown. Used by
    /// the field loader for highway/chocobo/etc transitions; not normally
    /// reached from script bytecode.
    EngineBlackFadeLong,
    /// Type 4: switch to a fully black overlay immediately by setting the
    /// `map_display_mode` flag.
    InstantBlack,
    /// Type 5: additive color overlay, scene fades in.
    AdditiveOverlayFadeIn,
    /// Type 6: additive color overlay, scene fades out.
    AdditiveOverlayFadeOut,
    /// Type 7: inverse color overlay, scene fades in. The dispatcher
    /// unconditionally sets the inverse-midrange flag `DAT_00cffaf4`,
    /// which routes the renderer to the background-tile modulation
    /// path. On the PC engine that branch is gated off, so the ramp draws nothing.
    InverseOverlayFadeIn,
    /// Type 8: inverse color overlay, scene fades out. Same
    /// inverse-midrange behavior as [`FadeType::InverseOverlayFadeIn`].
    InverseOverlayFadeOut,
    /// Type 9: inverse renderer with additive blend, scene fades in.
    InverseAdditiveFadeIn,
    /// Type 10: inverse renderer with additive blend, scene fades out.
    InverseAdditiveFadeOut,
    /// Type 11: `NFADE` per-channel lerp drawn through the additive quad
    /// (visual result is subtractive against the field).
    NFadeSubtractive,
    /// Type 12: `NFADE` per-channel lerp that modulates the scene by a
    /// global RGB multiplier. The PSX renderer implements this by
    /// writing `(0xff - R, 0xff - G, 0xff - B)` into every scene
    /// vertex's diffuse color, yielding a `dst * (1 - lerp)` tint. The
    /// PC port is broken: it packs only the lerped red channel into the
    /// alpha slot of a black alpha quad, leaving green and blue input
    /// discarded and most scene tints invisible. Lifestream reproduces
    /// the PSX behavior.
    NFadeMultiply,
}

impl BinRead for FadeType {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::ClearInstant),
            1 => Ok(Self::ColorOverlayFadeIn),
            2 => Ok(Self::ColorOverlayFadeOut),
            3 => Ok(Self::EngineBlackFadeLong),
            4 => Ok(Self::InstantBlack),
            5 => Ok(Self::AdditiveOverlayFadeIn),
            6 => Ok(Self::AdditiveOverlayFadeOut),
            7 => Ok(Self::InverseOverlayFadeIn),
            8 => Ok(Self::InverseOverlayFadeOut),
            9 => Ok(Self::InverseAdditiveFadeIn),
            10 => Ok(Self::InverseAdditiveFadeOut),
            11 => Ok(Self::NFadeSubtractive),
            12 => Ok(Self::NFadeMultiply),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid fade type: {raw:#04x}"),
            }),
        }
    }
}

/// Player action slot for `CCANM` animation remapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterActionSlot {
    /// Standing animation slot.
    Stand,
    /// Walking animation slot.
    Walk,
    /// Running animation slot.
    Run,
}

impl BinRead for CharacterActionSlot {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::Stand),
            1 => Ok(Self::Walk),
            2 => Ok(Self::Run),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid character action slot: {raw:#04x}"),
            }),
        }
    }
}

/// Active party slot index (0, 1, or 2).
///
/// Many opcodes address a party member by slot position rather than character
/// identity. This enum constrains the value to the three valid slots and
/// rejects anything else at parse time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartySlot {
    /// First party member (index 0).
    First,
    /// Second party member (index 1).
    Second,
    /// Third party member (index 2).
    Third,
}

impl BinRead for PartySlot {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::First),
            1 => Ok(Self::Second),
            2 => Ok(Self::Third),
            _ => Err(binrw::Error::BadMagic {
                pos: reader.stream_position().unwrap_or(0),
                found: Box::new(raw),
            }),
        }
    }
}

/// Battle table selector used by `BTLTB`.
///
/// Field loading selects [`Self::First`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BattleTable {
    /// First battle table.
    #[default]
    First,
    /// Second battle table.
    Second,
}

impl BinRead for BattleTable {
    type Args<'a> = ();

    fn read_options<R: std::io::Read + std::io::Seek>(
        reader: &mut R,
        endian: Endian,
        (): Self::Args<'_>,
    ) -> BinResult<Self> {
        let position = reader.stream_position().unwrap_or(0);
        let raw = u8::read_options(reader, endian, ())?;
        match raw {
            0 => Ok(Self::First),
            1 => Ok(Self::Second),
            _ => Err(binrw::Error::AssertFail {
                pos: position,
                message: format!("invalid battle table selector: {raw:#04x}"),
            }),
        }
    }
}

/// BTLMD/BTMD2 first-byte battle mode flags (parse-only).
///
/// This struct has no public API. Use [`BattleModeFlags`] for decoded flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
pub struct BattleModeFlagsPrimary(u8);

/// BTLMD/BTMD2 second-byte battle mode flags (parse-only).
///
/// This struct has no public API. Use [`BattleModeFlags`] for decoded flags.
///
/// The meaning of bit `0x01` differs by opcode:
/// - `BTLMD`: disable game over.
/// - `BTMD2`: disable victory pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
pub struct BattleModeFlagsSecondary(u8);

/// BTMD2 third-byte battle mode flags (parse-only).
///
/// This struct has no public API. Use [`BattleModeFlags`] for decoded flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
pub struct BattleModeFlagsTertiary(u8);

/// BTMD2 fourth-byte battle mode flags (parse-only).
///
/// This struct has no public API. Use [`BattleModeFlags`] for decoded flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, BinRead)]
pub struct BattleModeFlagsQuaternary(u8);

/// Battle configuration flags shared by `BTLMD` and `BTMD2`.
///
/// Both opcodes replace the whole flag set. The default value has every flag
/// clear, which matches the state before a script sets battle flags.
///
/// | Mode bit | Field |
/// | --- | --- |
/// | `0x0002` | [`Self::timed_battle`] |
/// | `0x0004` | [`Self::preemptive`] |
/// | `0x0008` | [`Self::disable_escape`] |
/// | `0x0020` | [`Self::disable_victory_music`] |
/// | `0x0040` | [`Self::arena_mode`] |
/// | `0x0080` | [`Self::suppress_rewards`] |
/// | `0x0100` | [`Self::disable_victory_pose`], `BTMD2` only |
///
/// A nonzero extra byte sets [`Self::disable_game_over`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BattleModeFlags {
    /// Do not display AP/EXP/Gil/item reward screens.
    pub suppress_rewards: bool,
    /// Activate battle arena mode.
    pub arena_mode: bool,
    /// Do not play the victory fanfare.
    pub disable_victory_music: bool,
    /// Prevent the party from escaping.
    pub disable_escape: bool,
    /// Makes a normal formation preemptive when its scene configuration permits it.
    pub preemptive: bool,
    /// Enable countdown timer; battle fails when time runs out.
    pub timed_battle: bool,
    /// Returns a defeated party to the field script instead of the game over screen.
    pub disable_game_over: bool,
    /// Suppress party victory pose animations.
    pub disable_victory_pose: bool,
}

impl BattleModeFlags {
    /// Constructs flags from `BTLMD` operands (2 bytes).
    ///
    /// `BTLMD` sets only the low mode byte, so the victory pose stays enabled.
    pub(crate) fn from_btlmd(
        primary: BattleModeFlagsPrimary,
        secondary: BattleModeFlagsSecondary,
    ) -> Self {
        Self {
            suppress_rewards: (primary.0 & 0x80) != 0,
            arena_mode: (primary.0 & 0x40) != 0,
            disable_victory_music: (primary.0 & 0x20) != 0,
            disable_escape: (primary.0 & 0x08) != 0,
            preemptive: (primary.0 & 0x04) != 0,
            timed_battle: (primary.0 & 0x02) != 0,
            disable_game_over: secondary.0 != 0,
            disable_victory_pose: false,
        }
    }

    /// Constructs flags from `BTMD2` operands (4 bytes).
    ///
    /// The secondary byte is the high mode byte; its bit `0x01` is mode bit
    /// `0x0100`. The tertiary byte is the extra byte. The quaternary byte has
    /// no effect.
    pub(crate) fn from_btmd2(
        primary: BattleModeFlagsPrimary,
        secondary: BattleModeFlagsSecondary,
        tertiary: BattleModeFlagsTertiary,
        _quaternary: BattleModeFlagsQuaternary,
    ) -> Self {
        Self {
            suppress_rewards: (primary.0 & 0x80) != 0,
            arena_mode: (primary.0 & 0x40) != 0,
            disable_victory_music: (primary.0 & 0x20) != 0,
            disable_escape: (primary.0 & 0x08) != 0,
            preemptive: (primary.0 & 0x04) != 0,
            timed_battle: (primary.0 & 0x02) != 0,
            disable_game_over: tertiary.0 != 0,
            disable_victory_pose: (secondary.0 & 0x01) != 0,
        }
    }
}
