//! Generic UI animation infrastructure lives here.
//!
//! Menu and dialog code attach semantic components for window phases,
//! elapsed-time interpolation, or fixed-frame blinking. The parent UI plugin
//! schedules the update systems so feature modules own transition decisions
//! without owning animation clocks.

mod frame;
mod rect;
mod rect_geometry;
mod reveal;
mod tween;
mod window;

use bevy::prelude::*;

/// Applies window geometry after callers attach rectangle animations during Update.
/// Callers requiring same-frame geometry run before this set; completions remain
/// available to transition owners on their next handler pass.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UiWindowRectSystems;

pub use frame::{UiColorBlink, UiVisibilityBlink};
pub use rect::{ui_advance_window_rect_animations, UiWindowRectAnimation};
pub use reveal::{ui_apply_window_reveal, UiWindowReveal};
pub use tween::{
    UiAnimationCompleted, UiAnimationToken, UiColorAlphaAnimation, UiTranslationAnimation,
    UiVisibilityAnimation,
};
pub use window::WindowPhase;

pub(super) use frame::ui_update_frame_effects;
pub(super) use tween::{
    ui_advance_color_alpha_animations, ui_advance_translation_animations,
    ui_advance_visibility_animations,
};
