//! Countdown timer state stored in script bank 1.
//!
//! [`FF7Memory`] holds the script-visible timer bytes. [`CountdownTimer`] is a
//! typed copy that the field VM advances at 30 Hz and that the clock window,
//! the battle HUD and battle outcomes read.
//!
//! # Bank layout
//!
//! The countdown timer uses bank 1 offsets:
//!
//! | Offset | Unit | Meaning |
//! |---|---:|---|
//! | `0x14` | hours | Hour component, clamped to `0xff` when derived from total seconds. |
//! | `0x15` | minutes | Minute component in `0..=59` when derived from total seconds. |
//! | `0x16` | seconds | Second component in `0..=59` when derived from total seconds. |
//! | `0x17` | VM frames | Latch frames left before the visible second decreases. |

use crate::{BankId, FF7Memory};

/// Bank 1 offset that stores the countdown timer hour component.
const FIELD_COUNTDOWN_HOURS_OFFSET: u8 = 0x14;
/// Bank 1 offset that stores the countdown timer minute component.
const FIELD_COUNTDOWN_MINUTES_OFFSET: u8 = 0x15;
/// Bank 1 offset that stores the countdown timer second component.
const FIELD_COUNTDOWN_SECONDS_OFFSET: u8 = 0x16;
/// Bank 1 offset that stores countdown timer frames left in the visible second.
const FIELD_COUNTDOWN_LATCH_OFFSET: u8 = 0x17;
/// VM frames assigned to each visible countdown second.
const FIELD_COUNTDOWN_LATCH_FRAMES: u8 = 0x1e;
/// Seconds in a minute.
const FIELD_TIMER_SECONDS_PER_MINUTE: u32 = 0x3c;
/// Seconds in an hour.
const FIELD_TIMER_SECONDS_PER_HOUR: u32 = 0xe10;

/// Stores the countdown timer bytes of bank 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CountdownTimer {
    /// Hour component in hours from bank 1 offset `0x14`.
    /// Values derived from timer-start total seconds clamp to `0xff`.
    pub hours: u8,
    /// Minute component in minutes from bank 1 offset `0x15`.
    /// Values derived from timer-start total seconds stay in `0..=59`.
    pub minutes: u8,
    /// Second component in seconds from bank 1 offset `0x16`.
    /// Values derived from timer-start total seconds stay in `0..=59`.
    pub seconds: u8,
    /// Latch duration in VM frames from bank 1 offset `0x17`.
    /// The VM decrements this at 30 Hz before lowering the visible second.
    pub latch_frames: u8,
}

impl CountdownTimer {
    /// Creates the timer snapshot from bank 1 offsets `0x14..=0x17`.
    pub fn from_memory(memory: &FF7Memory) -> Self {
        Self {
            hours: memory.read_u8(&BankId::Bank1U8, FIELD_COUNTDOWN_HOURS_OFFSET),
            minutes: memory.read_u8(&BankId::Bank1U8, FIELD_COUNTDOWN_MINUTES_OFFSET),
            seconds: memory.read_u8(&BankId::Bank1U8, FIELD_COUNTDOWN_SECONDS_OFFSET),
            latch_frames: memory.read_u8(&BankId::Bank1U8, FIELD_COUNTDOWN_LATCH_OFFSET),
        }
    }

    /// Creates the script-visible timer bytes for a timer-start request.
    ///
    /// The operands are converted to total seconds with the raw constants
    /// `0xe10` and `0x3c`, then normalized back to bank 1 bytes. This keeps
    /// out-of-range minute or second operands consistent with the timer math.
    pub fn from_components(hours: u8, minutes: u8, seconds: u8) -> Self {
        let total_seconds = u32::from(hours)
            .saturating_mul(FIELD_TIMER_SECONDS_PER_HOUR)
            .saturating_add(u32::from(minutes).saturating_mul(FIELD_TIMER_SECONDS_PER_MINUTE))
            .saturating_add(u32::from(seconds));

        Self::from_total_seconds(total_seconds)
    }

    /// Creates the script-visible timer bytes for a countdown of `total_seconds` seconds.
    ///
    /// Hours clamp to `0xff`; the latch starts at `0x1e` frames unless the time is zero.
    pub fn from_total_seconds(total_seconds: u32) -> Self {
        Self::from_total_seconds_and_latch(total_seconds, FIELD_COUNTDOWN_LATCH_FRAMES)
    }

    /// Writes the timer snapshot to bank 1 offsets `0x14..=0x17`.
    pub fn write_to_memory(&self, memory: &mut FF7Memory) {
        memory.write_u8(&BankId::Bank1U8, FIELD_COUNTDOWN_HOURS_OFFSET, self.hours);
        memory.write_u8(
            &BankId::Bank1U8,
            FIELD_COUNTDOWN_MINUTES_OFFSET,
            self.minutes,
        );
        memory.write_u8(
            &BankId::Bank1U8,
            FIELD_COUNTDOWN_SECONDS_OFFSET,
            self.seconds,
        );
        memory.write_u8(
            &BankId::Bank1U8,
            FIELD_COUNTDOWN_LATCH_OFFSET,
            self.latch_frames,
        );
    }

    /// Advances the countdown by a VM frame.
    ///
    /// The timer changes only while any bank 1 timer byte is nonzero. The
    /// latch counts frames inside the visible second; when it reaches zero,
    /// the time component decreases by a second and the latch reloads to
    /// `0x1e` if time remains.
    pub fn tick(&mut self) {
        if self.is_zero() {
            return;
        }

        if self.latch_frames > 0 {
            self.latch_frames = self.latch_frames.saturating_sub(1);
        }

        if self.latch_frames == 0 {
            let total_seconds = self.total_seconds();
            if total_seconds > 0 {
                *self = Self::from_total_seconds_and_latch(
                    total_seconds.saturating_sub(1),
                    FIELD_COUNTDOWN_LATCH_FRAMES,
                );
            }
        }
    }

    /// Creates the script-visible timer bytes from normalized total seconds.
    fn from_total_seconds_and_latch(total_seconds: u32, latch_frames: u8) -> Self {
        let hours = (total_seconds / FIELD_TIMER_SECONDS_PER_HOUR).min(u32::from(u8::MAX)) as u8;
        let minutes = ((total_seconds / FIELD_TIMER_SECONDS_PER_MINUTE)
            % FIELD_TIMER_SECONDS_PER_MINUTE) as u8;
        let seconds = (total_seconds % FIELD_TIMER_SECONDS_PER_MINUTE) as u8;
        let latch_frames = if total_seconds == 0 { 0 } else { latch_frames };

        Self {
            hours,
            minutes,
            seconds,
            latch_frames,
        }
    }

    /// Returns the timer duration in seconds represented by the visible bytes.
    pub fn total_seconds(&self) -> u32 {
        u32::from(self.hours)
            .saturating_mul(FIELD_TIMER_SECONDS_PER_HOUR)
            .saturating_add(u32::from(self.minutes).saturating_mul(FIELD_TIMER_SECONDS_PER_MINUTE))
            .saturating_add(u32::from(self.seconds))
    }

    /// Returns whether all script-visible timer bytes are zero.
    fn is_zero(&self) -> bool {
        self.hours == 0 && self.minutes == 0 && self.seconds == 0 && self.latch_frames == 0
    }
}
