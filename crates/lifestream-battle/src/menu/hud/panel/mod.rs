//! Owns party status windows and native resource digit presentation.
//!
//! Screen construction creates stable actor-bound digit and bar entities.
//! Resource digits rebuild their sprite children when the displayed integer or
//! palette changes. Fixed resource samples drive values between render frames.
//! At battle start the panel opens through a growing rectangle ([`reveal`]).

mod digits;
pub(crate) mod reveal;
mod spawn;

pub(crate) use digits::present;
pub(crate) use spawn::spawn;

use super::bars::{PanelGauge, Underbar};
use crate::art::PanelPalette;
use crate::presentation::{self, resources::RemovalSettled};
use crate::turn::clock::TimerSteps;

use bevy::prelude::*;

/// Binds the HP separator of a panel row to its scene actor until screen teardown.
#[derive(Component)]
pub(crate) struct PanelSeparator {
    /// Scene-owned actor whose removal hides the separator.
    pub(super) actor: Entity,
}

/// Hides panel row fields in [`Update`] once their actor's removal has settled.
///
/// The row's name, digits, separator, underbars and gauges hide at the end of
/// the removing action ([`RemovalSettled`]). Open command and list windows draw
/// above the panel and cover the rows themselves.
pub(crate) fn hide_removed(
    removed: Query<(), With<RemovalSettled>>,
    mut rows: Query<(
        &mut Visibility,
        AnyOf<(
            &PanelName,
            &ResourceDigits,
            &PanelSeparator,
            &Underbar,
            &PanelGauge,
        )>,
    )>,
) {
    for (mut visibility, (name, digits, separator, underbar, gauge)) in &mut rows {
        let actor = name
            .map(|name| name.actor)
            .or(digits.map(|digits| digits.actor))
            .or(separator.map(|separator| separator.actor))
            .or(underbar.map(|underbar| underbar.actor))
            .or(gauge.map(|gauge| gauge.actor));
        let removed = actor.is_some_and(|actor| removed.contains(actor));
        visibility.set_if_neq(presentation::shown(!removed));
    }
}

/// Marks a sprite of the TIME or WAIT caption above the ATB column.
#[derive(Component)]
pub(crate) struct TimerCaption {
    /// Whether the sprite belongs to WAIT, which shows while the timers are held.
    pub(super) wait: bool,
}

/// Shows WAIT in place of TIME in [`Update`] while the battle timers are held.
///
/// Reads the hold that the ATB advance latched for its last 60 Hz step. WAIT
/// therefore also shows outside the Wait battle mode, for example while an
/// action holds the timers.
pub(crate) fn present_timer_caption(
    steps: Query<&TimerSteps>,
    mut captions: Query<(&TimerCaption, &mut Visibility)>,
) {
    let Ok(steps) = steps.single() else {
        return;
    };
    for (caption, mut visibility) in &mut captions {
        visibility.set_if_neq(presentation::shown(caption.wait == steps.held));
    }
}

/// Marks a battle screen whose party status windows have been constructed.
#[derive(Component)]
pub(crate) struct PanelReady;

/// Identifies a displayed resource field in the party status panel.
pub(crate) enum ResourceField {
    /// Displays animated current HP.
    Hp,
    /// Displays committed maximum HP.
    HpMaximum,
    /// Displays animated current MP.
    Mp,
    /// Displays committed maximum MP.
    MpMaximum,
}

/// Retains a four-slot digit root until its battle screen retires.
#[derive(Component)]
pub(crate) struct ResourceDigits {
    /// Scene-owned actor whose committed snapshot and menu samples supply this field.
    pub(super) actor: Entity,
    /// Construction-selected resource channel, retained until screen retirement.
    pub(super) field: ResourceField,
    /// Last rendered value in resource points and palette; absent until the first draw update.
    pub(super) shown: Option<(u32, PanelPalette)>,
}

/// Binds a mutable name root to its scene actor until screen teardown.
#[derive(Component)]
pub(crate) struct PanelName {
    /// Scene-owned actor supplying displayed Death and command focus colors.
    pub(super) actor: Entity,
}
