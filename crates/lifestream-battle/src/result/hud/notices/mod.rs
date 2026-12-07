//! Presents level, materia-rank, mastered-copy and learned-Limit result notices.
//!
//! Construction creates actor-bound windows beneath the result screen. Fixed
//! notice clocks select visibility and materia identity; render updates change
//! names and orb palettes without consuming notices or applying growth.

mod present;
mod spawn;

pub(crate) use present::present;
pub(super) use spawn::spawn;

use bevy::prelude::*;

/// Selects a notice window's actor binding and logical viewport placement.
#[derive(Component)]
pub(crate) enum NoticeWindow {
    /// Displays a level change beneath the actor's portrait.
    Level {
        /// Construction-owned actor whose displayed level drives the banner.
        actor: Entity,
        /// Physical party slot in0..=2, defining the60-pixel row origin.
        slot: usize,
    },
    /// Displays the actor's active weapon or armor materia-rank notice.
    Materia {
        /// Construction-owned actor whose socket queue drives the banner.
        actor: Entity,
        /// Physical party slot in0..=2, defining the60-pixel row origin.
        slot: usize,
    },
    /// Displays the scene's active mastered-copy notice over the result header.
    Master,
    /// Displays the actor's active learned-Limit notice in the rank notice position.
    Limit {
        /// Construction-owned actor whose learned-Limit clock drives the banner.
        actor: Entity,
        /// Physical party slot in0..=2, defining the60-pixel row origin.
        slot: usize,
    },
}

/// Binds a learned-Limit notice name to its actor's notice clock.
#[derive(Component)]
pub(crate) struct LimitName {
    /// Construction-owned party actor retained through result teardown.
    owner: Entity,
}

/// Binds a notice name to an actor socket queue or the scene's mastered-copy queue.
#[derive(Component)]
pub(crate) struct NoticeName {
    /// Construction-owned actor or scene entity retained through result teardown.
    owner: Entity,
}

/// Binds a category-colored orb to the active notice's materia identity.
#[derive(Component)]
pub(crate) struct NoticeIcon {
    /// Construction-owned actor or scene entity retained through result teardown.
    owner: Entity,
}
