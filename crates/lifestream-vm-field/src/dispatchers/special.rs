//! SPECIAL opcode handlers.
//!
//! `SPECIAL`-prefixed opcodes are flattened into normal [`FieldOpcode`] variants.

use crate::command::{BattleCommand, MovieCommand, PartyCommand, UiCommand};
use crate::handler_macros::handlers;
use crate::opcode::*;
use lifestream_state::CountdownTimer;

use lifestream_state::BankId;
use log::warn;

/// Maps SpcNm/PName slot indices to savemap character record indices.
///
/// Slots 0..=8 are identity-mapped to the nine character records.
/// Slots 9 and 10 alias Cait Sith (6) and Vincent (7) respectively,
/// matching Young Cloud and Sephiroth's use of those character slots.
const SPCNM_SLOT_TO_RECORD: [usize; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 6, 7];

/// Default raw text speed value (neutral).
const DEFAULT_TEXT_SPEED: u8 = 0x80;

handlers!(
    self;
    /// ARROW: Suppress or allow the field player marker hand.
    Arrow {setting: BinarySwitch}  {
        self.send_ui(UiCommand::SetPlayerMarkerSuppressed {
            suppressed: setting.enabled(),
        });
    },
    /// PNAME: Copy a character record's name into a script memory bank.
    ///
    /// Reads the character slot index from the banked high operand, looks up
    /// the savemap record via [`SPCNM_SLOT_TO_RECORD`], and copies `length`
    /// bytes of the name field into the bank page selected by the low nibble.
    /// A `0xFF` terminator is appended.
    PName {banks: BankPair, address: u8, unused: u8, length: u8}  {
        let slot = self.memory().read_u8(banks.high(), *address) as usize;

        let Some(record_index) = SPCNM_SLOT_TO_RECORD.get(slot).copied() else {
            warn!("PName: slot {} out of range, ignoring", slot);
            return;
        };

        let Some(record) = self.memory().savemap().character_records.get(record_index) else {
            warn!("PName: record index {} out of range, ignoring", record_index);
            return;
        };
        let name = record.name;

        // Determine how many bytes to copy. The original caps at `length`.
        let copy_len = usize::from(*length).min(name.len());

        // Build the output buffer: copied name bytes + 0xFF terminator.
        let mut buf = Vec::with_capacity(copy_len + 1);
        buf.extend_from_slice(&name[..copy_len]);
        buf.push(0xFF);

        // PName uses a non-standard bank selection where the low nibble
        // always targets a field bank page, even when the parser decoded
        // it as `Literal` (nibble 0x0 means field_banks[0], not a literal).
        let bank = match banks.low() {
            BankId::Literal => BankId::Bank1U8,
            BankId::Bank2U8 => BankId::Bank2U8,
            BankId::Bank3U8 => BankId::Bank3U8,
            BankId::Bank4U8 => BankId::Bank4U8,
            BankId::Bank5U8 => BankId::Bank5U8,
            other => {
                warn!("PName: unexpected low bank {:?}, ignoring", other);
                return;
            }
        };

        // Write starting at offset 0 in the destination bank page.
        self.write_bank_slice(&bank, 0, &buf);
    },
    /// GMSPD: Read the current dialog text speed into script memory.
    ///
    /// Writes `0xFF - raw_speed` to the banked address, reversing the
    /// bitwise-NOT encoding that [`SmSpd`] applies on store.
    GmSpd {bank: LowNibbleBank, address: u8}  {
        let raw = self.text_speed();
        let value = 0xFFu8.wrapping_sub(raw);
        self.write_u8(bank.id(), *address, value);
    },
    /// SMSPD: Set the dialog text speed from script memory.
    ///
    /// Reads a banked byte and stores the bitwise NOT as the internal
    /// speed value in persistent configuration.
    SmSpd {bank: LowNibbleBank, address: u8}  {
        let value = self.memory().read_u8(bank.id(), *address);
        let raw = !value;
        self.set_text_speed(raw);

    },
    /// BTLCK: Lock or unlock the battle request latch.
    ///
    /// This is a separate flag from BTLON. While set, a field battle start keeps
    /// the previously latched formation and music, and the world map refuses
    /// battle requests. Field loading clears the flag. Vanilla scripts set it
    /// only in the debug rooms.
    BtlLck {setting: BinarySwitch}  {
        self.send_battle(BattleCommand::SetBattleLock {
            enabled: setting.enabled(),
        });
    },
    /// MVLCK: Enable or disable the script-level movie-skip flag.

    MvLck {setting: BinarySwitch}  {
        self.send_movie(MovieCommand::SetMovieSkip {
            enabled: setting.enabled(),
        });
    },
    /// SPCNM: Copy a dialog text entry into a character record's name field.
    ///
    /// Reads raw bytes from the dialog at `name_id`, truncates to 9 visible
    /// characters (plus `0xFF` terminator), and writes them into the savemap
    /// character record selected by `slot` via [`SPCNM_SLOT_TO_RECORD`].
    SpcNm {slot: u8, name_id: u8}  {
        let Some(record_index) = SPCNM_SLOT_TO_RECORD.get(usize::from(*slot)).copied() else {
            warn!("SpcNm: slot {} out of range, ignoring", slot);
            return;
        };

        let Some(dialog) = self.dialog_state().dialog(*name_id) else {
            warn!("SpcNm: dialog id {} out of range, ignoring", name_id);
            return;
        };

        let raw = dialog.to_raw_bytes();

        if !self.memory().rename_character_record(record_index, &raw) {
            warn!("SpcNm: record index {} out of range, ignoring", record_index);
        }
    },
    /// RSGLB: Reset field globals to initial game state.
    ///
    /// Clears the arrow, battle-lock, and movie-skip flags. Zeros all
    /// five field script banks. Resets the active party to Cloud only with
    /// an available mask of `1`. Clears the map name buffer, resets the
    /// text speed to default, and enables movie camera playback.
    RsGlb {}  {
        // Clear host-side flags.
        self.send_ui(UiCommand::SetPlayerMarkerSuppressed { suppressed: false });
        self.send_battle(BattleCommand::SetBattleLock { enabled: false });
        self.send_movie(MovieCommand::SetMovieSkip { enabled: false });

        // Zero the five persistent field script banks, then restore two
        // sentinel bytes in bank 1. The original writes `0xFF` to offsets
        // `0x1C` and `0x1D` after the bulk clear; bit 2 of `0x1C` is
        // checked during field init to configure a rendering flag.
        self.reset_field_banks();
        self.write_bank_slice(&BankId::Bank1U8, 0x1C, &[0xFF, 0xFF]);

        // Reset party to Cloud only.
        self.memory().reset_menu_party();
        self.send_party(PartyCommand::PartyChanged);

        // Fresh-game reset clears the save-preview location until MPNAM sets it.
        self.memory().set_current_location_name(&[]);

        // The saved speed returns to the new-game value.
        self.set_text_speed(DEFAULT_TEXT_SPEED);

        // Clear bank 1 offsets `0x14..=0x17`, which hold the script-visible
        // countdown timer bytes.
        let timer = CountdownTimer::from_components(0, 0, 0);
        timer.write_to_memory(self.memory());
        self.set_countdown_timer(timer);

        // Reset MVCAM to raw `0`, which lets MOVIE forward `.cam` packets.
        self.set_movie_camera_enabled(true);
    },
);
