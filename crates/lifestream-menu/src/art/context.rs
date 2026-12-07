//! Bundles the parameters that menu screen drawing functions share.

use super::MenuArt;

use bevy::prelude::*;
use lifestream_ui::LifestreamUi;

/// Holds the menu art, the command queue and the UI drawing parameters of a system.
///
/// Menu systems build it from their parameters and pass it to the spawn,
/// refresh and draw functions of their screens. It lives for one system run.
pub(crate) struct MenuContext<'a, 'cw, 'cs, 'uw, 'us> {
    /// Menu-only sprites.
    pub(crate) art: &'a MenuArt,
    /// Command queue of the system.
    pub(crate) commands: &'a mut Commands<'cw, 'cs>,
    /// Shared UI drawing parameters.
    pub(crate) ui: &'a mut LifestreamUi<'uw, 'us>,
}
