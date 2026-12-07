//! Presents result panels from scene-owned progression and committed rewards.
//!
//! Construction retains windows and actor-bound text roots through battle teardown.
//! Render systems interpolate panel positions and EXP gauges, project selected
//! drop rows and refresh mutable glyphs without changing reward ownership.

mod motion;
mod notices;
mod spawn;
mod values;

pub(crate) use motion::present as present_motion;
pub(crate) use notices::present as present_notices;
pub(crate) use spawn::spawn;
pub(crate) use values::present as present_values;

use crate::art::PanelPalette;

use bevy::prelude::*;

/// Marks a scene whose result screen has been constructed.
#[derive(Component)]
pub(crate) struct ResultScreenReady;

/// Marks the screen hierarchy that retires with its battle scene.
#[derive(Component)]
struct ResultScreen;

/// Selects result-window placement and phase visibility.
#[derive(Component)]
pub(crate) enum ResultWindow {
    /// Slides the EXP header into the top of the viewport.
    ExperienceHeader,
    /// Slides EXP or AP totals horizontally toward their open positions.
    ExperienceTotal {
        /// Construction-owned flag choosing the AP pane rather than EXP.
        ap: bool,
    },
    /// Slides a party row vertically according to its physical slot.
    Party {
        /// Construction-owned physical party slot in0..=2.
        slot: usize,
    },
    /// Displays stationary gil and inventory windows through loot and closing.
    Loot,
    /// Displays capacity feedback while loot selection retains a failed row.
    Capacity,
}

/// Selects a mutable result text value.
#[derive(Component)]
pub(crate) enum ResultLabel {
    /// Displays an encoded kernel battle-text entry.
    Kernel {
        /// Construction-owned entry identity in kernel section16.
        entry: usize,
    },
    /// Displays the phase-appropriate result heading.
    Heading {
        /// Construction-owned flag choosing the gil/drop heading.
        loot: bool,
    },
    /// Displays a party actor's saved name and result palette.
    Name {
        /// Construction-owned actor entity supplying character identity.
        actor: Entity,
    },
    /// Displays an offered or selected drop name in the scrolling viewport.
    DropName {
        /// Construction-owned visible row in0..=3.
        row: usize,
        /// Construction-owned flag selecting the acquired-items column.
        selected: bool,
    },
    /// Displays the drop whose selection exceeds available inventory capacity.
    Capacity,
}

/// Selects a fixed-advance numeric field in the result screen.
#[derive(Component, Debug)]
pub(crate) enum ResultNumber {
    /// Displays the offered EXP total in points.
    ExperienceTotal,
    /// Displays the offered AP total in points.
    ApTotal,
    /// Displays the remaining gil credit in gil units.
    GilRemaining,
    /// Displays persistent gil in gil units.
    GilOwned,
    /// Displays a party actor's EXP or level.
    Party {
        /// Construction-owned actor whose fixed samples drive this number.
        actor: Entity,
        /// Construction-owned numeric channel retained until screen teardown.
        field: PartyField,
    },
    /// Displays the quantity of an offered or selected drop.
    Drop {
        /// Construction-owned visible row in0..=3.
        row: usize,
        /// Construction-owned flag selecting the acquired-items column.
        selected: bool,
    },
}

/// Retains the value drawn under a [`ResultNumber`] root until screen teardown.
#[derive(Component)]
pub(crate) struct ResultDigits {
    /// Construction-owned unit mark and its offset from the number origin in logical UI pixels.
    unit: Option<(UnitMark, Vec2)>,
    /// Last drawn value and palette; absent before the first draw. An absent value draws no digits.
    shown: Option<(Option<u64>, PanelPalette)>,
}

/// Selects the unit mark drawn after a result number.
pub(crate) enum UnitMark {
    /// Draws the "p" after EXP and AP values in the number's palette.
    Points,
    /// Draws the "G" after gil values in palette 7.
    Gil,
}

/// Selects a party result number's unit.
#[derive(Debug)]
pub(crate) enum PartyField {
    /// Displays current cumulative EXP points.
    Current,
    /// Displays EXP points remaining until the next level.
    Next,
    /// Displays the current displayed level in1..=99.
    Level,
}

/// Binds a framed EXP gauge to its party actor through result teardown.
#[derive(Component)]
pub(crate) struct ExperienceGauge {
    /// Construction-owned actor supplying fixed EXP samples.
    actor: Entity,
}

/// Marks the loot hand whose position follows result selection.
#[derive(Component)]
pub(crate) struct ResultCursor;

/// Marks the full-screen black overlay used during loot transitions.
#[derive(Component)]
pub(crate) struct ResultFade;
