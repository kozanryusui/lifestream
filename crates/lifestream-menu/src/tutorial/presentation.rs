//! Tutorial presentation retains window handles independently of playback state.

use super::TutorialSession;
use bevy::prelude::*;
use lifestream_ui::{
    handles::{UiScreenHandle, UiWindowHandle},
    UiRectHighRes,
};

/// Owns the label and current caption until tutorial cleanup removes their roots.
#[derive(Resource, Default)]
pub(crate) struct TutorialUi {
    /// Session root and blinking label, created when the party screen appears.
    pub(super) mounted: Option<(UiScreenHandle, UiWindowHandle)>,
    /// Caption geometry and content retained through opening and closing.
    pub(super) caption: Option<CaptionUi>,
}

/// Owns the current caption's measured width and presentation phase.
pub(super) struct CaptionUi {
    /// Playback creation tick identifying the text currently displayed.
    pub(super) created: u64,
    /// Full-size window handle; its content remains anchored to settled geometry.
    pub(super) window: UiWindowHandle,
    /// Measured glyph width in native menu pixels, excluding window padding.
    pub(super) width: u16,
    /// Last applied shape; absence requests the first geometry update.
    pub(super) shape: Option<CaptionShape>,
}

/// Selects native caption geometry without numeric phase sentinels.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CaptionShape {
    /// Opening or closing uses one third of the measured width.
    Small,
    /// Opening or closing uses two thirds of the measured width.
    Large,
    /// The full caption displays its text.
    Settled,
}

impl CaptionShape {
    /// Resolves an authored origin and measured glyph width into native menu pixels.
    pub(super) fn rect(&self, position: (u16, u16), text_width: u16) -> UiRectHighRes {
        let (width, height) = match self {
            Self::Small => (text_width / 3, 17),
            Self::Large => ((text_width / 3) * 2, 34),
            Self::Settled => (text_width.saturating_add(27), 51),
        };
        let (x, y) = position;
        UiRectHighRes::new(
            (i32::from(x) + (i32::from(text_width) + 27 - i32::from(width)) / 2)
                .clamp(0, i32::from(i16::MAX)) as i16,
            (i32::from(y)
                + if *self == Self::Settled {
                    0
                } else {
                    26 - i32::from(height) / 2
                })
            .min(i32::from(i16::MAX)) as i16,
            width,
            height,
        )
    }
}

/// Releases tutorial entities and playback ownership after normal party closure.
pub(crate) fn cleanup(commands: &mut Commands, ui: &mut TutorialUi) {
    if let Some((screen, _)) = ui.mounted.take() {
        commands.entity(screen.root).despawn();
    }
    ui.caption = None;
    commands.remove_resource::<TutorialSession>();
}
