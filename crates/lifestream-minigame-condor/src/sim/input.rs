//! Names the pad bits of the battle and builds the pad word of a tick.
//!
//! The pad word mixes held and new buttons: the directions, cross, L1 and
//! R1 count while held; start, select, square, circle, triangle, L2 and R2
//! count only on the tick they are pressed. The new bits of a tick are the
//! pad bits that the last tick did not hold.

use super::CondorSim;

/// Pad bit of L2, counted on the tick it is pressed.
pub(crate) const L2: u32 = 1;
/// Pad bit of R2, counted on the tick it is pressed.
pub(crate) const R2: u32 = 2;
/// Pad bit of L1, counted while held.
pub(crate) const L1: u32 = 4;
/// Pad bit of R1, counted while held.
pub(crate) const R1: u32 = 8;
/// Pad bit of the triangle button, counted on the tick it is pressed.
pub(crate) const TRIANGLE: u32 = 0x10;
/// Pad bit of the circle button, counted on the tick it is pressed.
pub(crate) const CIRCLE: u32 = 0x20;
/// Pad bit of the cross button, counted while held.
pub(crate) const CROSS: u32 = 0x40;
/// Pad bit of the square button, counted on the tick it is pressed.
pub(crate) const SQUARE: u32 = 0x80;
/// Pad bit of the select button, counted on the tick it is pressed.
pub(crate) const SELECT: u32 = 0x100;
/// Pad bit of the start button, counted on the tick it is pressed.
pub(crate) const START: u32 = 0x800;
/// Pad bit of the up direction, counted while held.
pub(crate) const UP: u32 = 0x1000;
/// Pad bit of the right direction, counted while held.
pub(crate) const RIGHT: u32 = 0x2000;
/// Pad bit of the down direction, counted while held.
pub(crate) const DOWN: u32 = 0x4000;
/// Pad bit of the left direction, counted while held.
pub(crate) const LEFT: u32 = 0x8000;
/// Pad bits of the four D-pad directions.
pub(crate) const DIRECTIONS: u32 = UP | RIGHT | DOWN | LEFT;
/// Buttons that count while held.
const HELD: u32 = DIRECTIONS | CROSS | L1 | R1;
/// Buttons that repeat: directions and shoulder buttons.
const REPEATING: u32 = DIRECTIONS | L1 | R1 | L2 | R2;
/// Pad bits of the restart combination: start, select and the four
/// shoulder buttons.
const SOFT_RESET: u32 = START | SELECT | L1 | R1 | L2 | R2;
/// Repeat delay in ticks.
const REPEAT_DELAY: i32 = 10;
/// Repeat period in ticks after the delay.
const REPEAT_PERIOD: i32 = 3;

impl CondorSim {
    /// Builds the pad, new and repeat words of the tick from the held and the
    /// new engine buttons; returns whether the pad holds the restart
    /// combination.
    pub(crate) fn read_pad(&mut self, held: u32, pressed: u32) -> bool {
        self.pad = (held & HELD) | (pressed & !HELD);
        self.pressed = (self.pad ^ self.previous_pad) & self.pad;
        self.repeat = 0;
        if self.pad & REPEATING == 0 {
            self.repeat_timer = REPEAT_DELAY;
        } else {
            if self.pressed & REPEATING != 0 {
                self.repeat_timer = REPEAT_DELAY;
                self.repeat = self.pressed;
            }
            self.repeat_timer -= 1;
            if self.repeat_timer < 0 {
                self.repeat_timer = REPEAT_PERIOD;
                self.repeat = self.pad & REPEATING;
            }
        }
        self.previous_pad = self.pad;
        self.pad & SOFT_RESET == SOFT_RESET
    }
}
