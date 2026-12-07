//! Tutorial windows retain geometry while label visibility follows the presentation clock.

use super::{
    presentation::{CaptionShape, CaptionUi, TutorialUi},
    state::{CaptionPhase, PlaybackPhase},
    TutorialSession,
};
use crate::party::PartyMenuSession;
use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Field, Text},
    WindowColor, WindowCornerColors,
};
use lifestream_ui::{
    animation::UiAnimationToken,
    handles::{UiScreenHandle, UiWindowHandle},
    resources::{FontColor, UiArtSet},
    settings::FixedWindowColors,
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};
use std::time::Duration;

/// Window band places backgrounds at Z=480 and text at Z=488, below the Z=500 menu fade.
const TUTORIAL_WINDOW_DEPTH: u8 = 14;

/// Updates visibility and caption geometry after playback and ordinary menu handlers.
pub(super) fn render(
    mut commands: Commands,
    tutorial: Res<TutorialSession>,
    mut presentation: ResMut<TutorialUi>,
    party: Option<Res<PartyMenuSession>>,
    mut ui: LifestreamUi,
) {
    let visible = party.is_some_and(|party| !party.is_closing());
    if presentation.mounted.is_none() && visible {
        let screen = ui.spawn_screen(&mut commands, ());
        let title = ui.text.game.menu.tutorial;
        let text = Text::<Field>::from_str_lossy(title);
        let width = (layout_plain_text(
            &text.text,
            &ui.gui,
            &FontColor::Green,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max)
            * 2.0) as u16;
        let label = window(
            &mut commands,
            &mut ui,
            &screen,
            UiRectHighRes::new(53, 418, width.saturating_add(27), 51),
        );
        ui.label(
            &mut commands,
            &label.surface,
            title,
            FontColor::Green,
            UiPointHighRes::new(13, 13),
            5.0,
            1.0,
        );
        presentation.mounted = Some((screen, label));
    }
    let Some((screen, label)) = &presentation.mounted else {
        return;
    };
    commands.entity(screen.root).insert(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    commands
        .entity(label.root)
        .insert(if tutorial.frame & 0x10 != 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    let caption = match &tutorial.phase {
        PlaybackPhase::Caption(caption) => Some(caption),
        _ => None,
    };
    let Some(caption) = caption else {
        if let Some(previous) = presentation.caption.take() {
            commands.entity(previous.window.root).despawn();
        }
        return;
    };
    if presentation
        .caption
        .as_ref()
        .is_none_or(|view| view.created != caption.created)
    {
        if let Some(previous) = presentation.caption.take() {
            commands.entity(previous.window.root).despawn();
        }
        // Font metrics use logical pixels; authored menu widths use twice that size.
        let width = (layout_plain_text(
            &caption.text,
            &ui.gui,
            &FontColor::White,
            TextKerning::Normal,
            &UiArtSet::High,
        )
        .iter()
        .map(|glyph| glyph.x + glyph.width)
        .fold(0.0_f32, f32::max)
            * 2.0) as u16;
        let Some((screen, _)) = &presentation.mounted else {
            return;
        };
        let window = window(
            &mut commands,
            &mut ui,
            screen,
            CaptionShape::Settled.rect(tutorial.position, width),
        );
        ui.characters(
            &mut commands,
            &window.surface,
            &caption.text,
            FontColor::White,
            UiPointHighRes::new(13, 13),
            5.0,
            1.0,
        );
        presentation.caption = Some(CaptionUi {
            created: caption.created,
            window,
            width,
            shape: None,
        });
    }
    let shape = match caption.phase {
        CaptionPhase::Open => match tutorial.frame.saturating_sub(caption.created) {
            0 => CaptionShape::Small,
            1 => CaptionShape::Large,
            _ => CaptionShape::Settled,
        },
        CaptionPhase::Closing { started } => {
            if tutorial.frame == started {
                CaptionShape::Large
            } else {
                CaptionShape::Small
            }
        }
    };
    let Some(view) = &mut presentation.caption else {
        return;
    };
    if view.shape.as_ref() == Some(&shape) {
        return;
    }
    let rect = shape.rect(tutorial.position, view.width);
    // Zero-duration rectangle updates reuse the window chrome and preserve discrete tick geometry.
    ui.animate_window_rect(
        &mut commands,
        &view.window,
        rect,
        rect,
        Duration::ZERO,
        UiAnimationToken(0x701),
    );
    commands
        .entity(view.window.surface.content_root)
        .insert(if shape == CaptionShape::Settled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    view.shape = Some(shape);
}

/// Builds purple tutorial chrome above submenu panels and below the full-menu fade.
fn window(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    rect: UiRectHighRes,
) -> UiWindowHandle {
    let colors = WindowCornerColors {
        upper_left: WindowColor::new(0x70, 0, 0xb0),
        upper_right: WindowColor::new(0x70, 0, 0x50),
        lower_left: WindowColor::new(0x70, 0, 0x80),
        lower_right: WindowColor::new(0x70, 0, 0x20),
    };
    ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Party {
            depth: TUTORIAL_WINDOW_DEPTH,
        },
        rect,
        WindowMode::Normal,
        &colors,
        FixedWindowColors,
    )
}
