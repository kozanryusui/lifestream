//! Tracks the party HP ratios that collisions reduce in the story course.
//!
//! Member 0 is Cloud on the bike; members 1..=4 ride the truck. Ratios are
//! fractions of `0xffff`. The exit writes them in the order of character
//! records 0..=4.

use rand::{Rng, RngExt};

/// Number of party members.
pub(crate) const MEMBER_COUNT: usize = 5;

/// Damage flash value set by a hit; it drops by 8 per frame.
const FLASH: u8 = 0x70;

/// Ratio below which member 2 takes no damage.
const PROTECTED_RATIO: u16 = 30;

/// Holds the HP ratios and the HUD state of the party.
pub(crate) struct Party {
    /// HP ratios, `0xffff` is full HP.
    pub ratios: [u16; MEMBER_COUNT],
    /// Damage flash values for the HUD.
    pub flash: [u8; MEMBER_COUNT],
    /// Face frames for the HUD: `1` open eyes, `2..=3` blink.
    pub face: [u8; MEMBER_COUNT],
}

impl Party {
    /// Starts every member at full HP.
    pub(crate) fn new() -> Self {
        Self {
            ratios: [0xffff; MEMBER_COUNT],
            flash: [0; MEMBER_COUNT],
            face: [1; MEMBER_COUNT],
        }
    }

    /// Damages a member; damage to a member at 0 moves to another member.
    ///
    /// The search starts at `member + 1` and wraps over members 1..=4; each
    /// match restarts the search base, so the last match in the loop takes the
    /// damage.
    pub(crate) fn damage(&mut self, member: usize, amount: u16) {
        let Some(ratio) = self.ratios.get(member).copied() else {
            return;
        };
        let amount = if member == 2 && ratio < PROTECTED_RATIO {
            0
        } else {
            amount
        };
        self.hit(member, amount);
        if self.ratios.get(member).copied() != Some(0) {
            return;
        }
        let mut target = member;
        let mut found = false;
        for step in 0..4 {
            let candidate = (target + step) % 4 + 1;
            if self.ratios.get(candidate).is_some_and(|ratio| *ratio != 0) {
                found = true;
                target = candidate;
            }
        }
        if found {
            self.hit(target, amount);
        }
    }

    /// Subtracts damage from a member and starts its flash.
    fn hit(&mut self, member: usize, amount: u16) {
        if let (Some(flash), Some(ratio)) =
            (self.flash.get_mut(member), self.ratios.get_mut(member))
        {
            *flash = FLASH;
            *ratio = ratio.saturating_sub(amount);
        }
    }

    /// Advances the blink and flash timers of the HUD by a frame.
    pub(crate) fn tick(&mut self, rng: &mut impl Rng) {
        for member in 0..MEMBER_COUNT {
            if rng.random_range(0..30) == 0 && self.face[member] == 1 && self.ratios[member] > 10 {
                self.face[member] = 3;
            }
            if self.face[member] > 1 {
                self.face[member] -= 1;
            }
            self.flash[member] = self.flash[member].saturating_sub(8);
        }
    }

    /// Returns the ratios in the order of character records 0..=4.
    ///
    /// Members 2 and 3 swap places in the record order.
    pub(crate) fn record_ratios(&self) -> [u16; MEMBER_COUNT] {
        let r = &self.ratios;
        [r[0], r[1], r[3], r[2], r[4]]
    }
}
