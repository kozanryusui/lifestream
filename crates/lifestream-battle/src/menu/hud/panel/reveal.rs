//! Opens the party panel at battle start through a growing centered rectangle.
//!
//! Panel construction inserts [`PanelReveal`] and an empty [`UiClipRect`] on
//! both panel windows. [`advance`] grows the rectangle on the fixed clock and
//! removes both components once the rectangle covers the panel. The rectangle
//! is the original's opening clip of the base panel window, which covers the
//! name and resource windows together, so each window offsets its clip to the
//! panel center. The windows follow the [`crate::camera::frame::BottomAnchor`]
//! shift of the menu screen, and the clip follows its window.
//!
//! # Timeline
//!
//! Values are high-resolution pixels (two per logical pixel) of the
//! `640 x 112` panel; the original runs these menu updates at 60 Hz.
//!
//! | Update | Rectangle |
//! | --- | --- |
//! | Start | Opens with the battle frame that draws entry wipe step 2 ([`EntryWipe`]). |
//! | 0 | `2 x 2`, centered on the panel. |
//! | `n` | Width `min(2 + 14n, 640)` (`640 / 45 = 14` per update), height `min(2 + n, 112)`. |
//! | 46 | Full width. |
//! | 110 | Full height (about 1.83 s after the start); the panel is fully shown. |
//!
//! The rectangle's top-left corner is `(320 - width / 2, 56 - height / 2)` with
//! integer halves, so an odd height places the center half a high-resolution
//! pixel below the panel center.

use crate::arena::wipe::EntryWipe;
use lifestream_ui::clip::UiClipRect;

use bevy::prelude::*;

/// Defines the panel width in high-resolution pixels.
const WIDTH: i32 = 640;

/// Defines the panel height in high-resolution pixels.
const HEIGHT: i32 = 112;

/// Defines the rectangle's start edge in high-resolution pixels.
const START: i32 = 2;

/// Defines the width growth per menu update in high-resolution pixels (`640 / 45`, truncated).
const WIDTH_STEP: i32 = WIDTH / 45;

/// Defines the wipe step whose battle frame opens the panel.
const START_STEP: u8 = 2;

/// Defines the menu updates per 30 Hz fixed tick.
const UPDATES_PER_TICK: i32 = 2;

/// Holds a panel window's opening progress until the rectangle covers the panel.
///
/// [`super::spawn`] inserts it with an empty [`UiClipRect`]; [`advance`] owns
/// both and removes them when the panel is fully shown.
#[derive(Component)]
pub(crate) struct PanelReveal {
    /// Panel center X minus the window center X, in logical UI pixels.
    pub offset: f32,
    /// Menu updates since the panel started to open, at 60 Hz; `None` before the start.
    pub updates: Option<i32>,
}

/// Grows the panel rectangle in [`FixedUpdate`] after the wipe step of this tick.
///
/// The rectangle starts when the entry wipe reaches [`START_STEP`] or when no
/// wipe exists, and grows by [`UPDATES_PER_TICK`] menu updates per tick.
pub(crate) fn advance(
    mut commands: Commands,
    wipes: Query<&EntryWipe>,
    mut windows: Query<(Entity, &mut PanelReveal, &mut UiClipRect)>,
) {
    let started = wipes.iter().all(|wipe| wipe.step >= START_STEP);
    for (entity, mut reveal, mut clip) in &mut windows {
        let updates = match reveal.updates {
            Some(updates) => updates + UPDATES_PER_TICK,
            None if started => UPDATES_PER_TICK,
            None => continue,
        };
        reveal.updates = Some(updates);
        let width = (START + WIDTH_STEP * updates).min(WIDTH);
        let height = (START + updates).min(HEIGHT);
        if width == WIDTH && height == HEIGHT {
            commands
                .entity(entity)
                .remove::<(PanelReveal, UiClipRect)>();
            continue;
        }
        // The original places the top edge at `56 - height / 2` with integer
        // division, so the center sits `height / 2 - (height / 2 truncated)`
        // high-resolution pixels below the panel center; halving converts to
        // logical pixels and UI Y points up.
        let below = height as f32 / 2.0 - (height / 2) as f32;
        clip.size = Vec2::new(width as f32, height as f32) / 2.0;
        clip.offset = Vec2::new(reveal.offset, -below / 2.0);
    }
}
