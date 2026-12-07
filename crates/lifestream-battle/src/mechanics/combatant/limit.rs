//! Owns live party Limit gauges and damage-driven gain.
//!
//! Party construction seeds gauges from the saved loadout. Ordered resolution
//! changes amounts. Action completion copies the amount into the timer target,
//! and ATB advancement raises the displayed gauge toward it. A spent gauge
//! shows empty from the end of the spending action. Ending persists the
//! settled amounts. Transformation control can block subsequent gain.

use super::status::StatusSet;
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::{CharacterId, LimitLevel, StatusEffect};
use lifestream_state::character_state::CharacterState;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Retains a party actor's live Limit amount until settled battle writeback.
#[derive(Component)]
pub(crate) struct LimitGauge {
    /// Combat-owned gauge units, bounded from zero through 255.
    pub(in crate::mechanics) amount: u8,
    /// Preparation-selected level used by damage gain and weapon power.
    pub level: LimitLevel,
    /// Suppresses Limit gain; a transformation sets it and the member's Death clears it.
    pub blocked: bool,
    /// Enemies this member killed in the battle; ending adds them to the saved kill total.
    pub kills: u16,
    /// Limit attacks this member used in the battle; ending adds them to the selected level's use total.
    pub uses: u16,
    /// Timer target in gauge units, copied from [`LimitGauge::amount`] when an action finishes.
    pub target: u8,
    /// Displayed gauge units; ATB advancement raises it toward [`LimitGauge::target`].
    ///
    /// It reaching 255 makes the Limit command available and starts the readiness boost.
    /// A gauge that starts the battle full shows 255 without the boost.
    pub displayed: u8,
    /// Marks a gauge that the current action's Limit command emptied.
    ///
    /// Preparation sets it; action completion clears it and empties
    /// [`LimitGauge::displayed`], so the gauge shows full while the Limit plays.
    pub spent: bool,
}

impl LimitGauge {
    /// Publishes the live amount as the displayed gauge's target when an action finishes.
    pub(crate) fn publish_target(&mut self) {
        self.target = self.amount;
    }

    /// Seeds the gauge from a character whose selected level is in the persisted range 1 through 4.
    pub fn new(initial: &CharacterState) -> Result<Self> {
        Ok(Self {
            amount: initial.limit_bar_status,
            level: LimitLevel::from_raw(initial.limit_level)
                .context("party Limit level is outside 1 through 4")?,
            blocked: false,
            kills: 0,
            uses: 0,
            target: initial.limit_bar_status,
            displayed: initial.limit_bar_status,
            spent: false,
        })
    }

    /// Adds enemy HP-damage gain using the post-status hit snapshot and kernel divisor.
    ///
    /// `points` is the final numeric HP amount before remaining-HP clamping.
    /// `maximum` is the recipient's maximum HP in points. Zero maximum or missing
    /// divisor fails without changing the gauge. Blocked gauges retain their amount.
    pub fn gain(
        &mut self,
        character: &CharacterId,
        catalog: Option<&ItemCatalog>,
        points: u32,
        maximum: u32,
        statuses: &StatusSet,
    ) -> Result<()> {
        if points == 0 || self.blocked {
            return Ok(());
        }
        let divisor = catalog
            .and_then(|catalog| catalog.limit_gain_divisor(character, &self.level))
            .context("Limit gain requires a positive kernel divisor")?;
        let scale = if statuses.contains(&StatusEffect::Fury) {
            0x200
        } else if statuses.contains(&StatusEffect::Sadness) {
            0x80
        } else {
            0x100
        };
        // Native gain truncates points*300/maxHP before Fury/Sadness scaling and divisor division.
        let ratio = (u64::from(points) * 300)
            .checked_div(u64::from(maximum))
            .context("Limit gain requires positive maximum HP")?;
        let increment = ratio * scale / u64::from(divisor.get());
        self.amount = (u64::from(self.amount) + increment).min(255) as u8;
        Ok(())
    }
}
