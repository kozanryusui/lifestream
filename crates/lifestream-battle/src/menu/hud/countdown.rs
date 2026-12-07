//! Shows the shared countdown in timed battles.
//!
//! Timed encounters draw `MM:SS` with the clock window glyphs at logical
//! pixel `(16, 16)` from the top-left corner of the window, without a window
//! frame. In a window wider than the `320x240` frame the clock keeps that
//! distance to the window's left edge. Every battle
//! root receives the quads; they show only while the encounter rules are timed.
//! The display reads the countdown from game memory each frame and stays
//! visible through the ending, until the result screen starts. Minutes count total seconds over 60, so the display clamps at
//! `5999` seconds (`99:59`). The colon switches between its two glyphs on odd
//! and even seconds.

use crate::{
    camera::frame::BattleUiCamera, mode::BattleMode, result::ResultProgress, state::BattleSceneRoot,
};
use lifestream_app::game::GameMemory;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    atlas::{UiAtlasSprite, UiGlyphMaterial},
    camera::{UiFrame, UI_HEIGHT, UI_WIDTH},
    resources::GuiResources,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_state::CountdownTimer;

/// Left edge of the countdown in logical pixels from the window's left edge.
const LEFT: f32 = 16.0;

/// Top edge of the countdown in logical pixels from the top of the screen.
const TOP: f32 = 16.0;

/// Largest displayed countdown in seconds, `99:59`.
const MAX_SECONDS: u32 = 5999;

/// Depth of the countdown in the UI pass, above the battle windows.
const DEPTH_OFFSET: f32 = 50.0;

/// Selects the glyph position of a countdown quad.
#[derive(Clone, Copy, PartialEq)]
enum CountdownSlot {
    /// Minute tens digit.
    MinuteTens,
    /// Minute ones digit.
    MinuteOnes,
    /// Colon between minutes and seconds.
    Colon,
    /// Second tens digit.
    SecondTens,
    /// Second ones digit.
    SecondOnes,
}

/// Holds a countdown quad and the value it shows.
#[derive(Component)]
pub(crate) struct CountdownGlyph {
    /// Glyph position inside `MM:SS`.
    slot: CountdownSlot,
    /// Digit or colon phase the mesh shows; absent before the first update.
    shown: Option<u32>,
}

/// Marks battle roots whose countdown quads exist.
#[derive(Component)]
pub(crate) struct CountdownReady;

/// Spawns hidden countdown quads under each new battle root in [`Last`].
pub(crate) fn spawn(
    mut commands: Commands,
    roots: Query<Entity, (With<BattleSceneRoot>, Without<CountdownReady>)>,
) {
    for root in &roots {
        commands.entity(root).insert(CountdownReady);
        let layer = RenderLayers::layer(UiPlane::Battle.id());
        for slot in [
            CountdownSlot::MinuteTens,
            CountdownSlot::MinuteOnes,
            CountdownSlot::Colon,
            CountdownSlot::SecondTens,
            CountdownSlot::SecondOnes,
        ] {
            commands.spawn((
                CountdownGlyph { slot, shown: None },
                Transform::default(),
                Visibility::Hidden,
                layer.clone(),
                ChildOf(root),
            ));
        }
    }
}

/// Places countdown quads in [`Update`] and rewrites them when the shown time changes.
///
/// Digits advance 16 logical pixels and the colon 8, matching the clock window.
/// Untimed encounters and the result screens keep the quads hidden.
pub(crate) fn present(
    mut commands: Commands,
    cameras: Query<&Camera, With<BattleUiCamera>>,
    modes: Query<&BattleMode>,
    results: Query<(), With<ResultProgress>>,
    memory: Res<GameMemory>,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut glyphs: Query<(Entity, &mut CountdownGlyph, &mut Transform, &mut Visibility)>,
) {
    // The result screens draw no battle clock.
    if !modes.iter().any(|mode| matches!(mode, BattleMode::Timed)) || !results.is_empty() {
        for (_, mut glyph, _, mut visibility) in &mut glyphs {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
                glyph.shown = None;
            }
        }
        return;
    }
    let seconds = CountdownTimer::from_memory(&memory.memory)
        .total_seconds()
        .min(MAX_SECONDS);
    let minutes = seconds / 60;
    let remainder = seconds % 60;
    let clock = &gui.clock;
    // Frame X of the window's left edge; it is negative in wide windows.
    let left = cameras
        .iter()
        .find_map(|camera| camera.logical_viewport_size().and_then(UiFrame::new))
        .or_else(|| UiFrame::new(Vec2::new(UI_WIDTH, UI_HEIGHT)))
        .map_or(0.0, |frame| frame.left());
    for (entity, mut glyph, mut transform, mut visibility) in &mut glyphs {
        let (value, x) = match glyph.slot {
            CountdownSlot::MinuteTens => (minutes / 10, LEFT),
            CountdownSlot::MinuteOnes => (minutes % 10, LEFT + 16.0),
            CountdownSlot::Colon => (seconds & 1, LEFT + 32.0),
            CountdownSlot::SecondTens => (remainder / 10, LEFT + 40.0),
            CountdownSlot::SecondOnes => (remainder % 10, LEFT + 56.0),
        };
        let sprite: Option<&UiAtlasSprite> = match glyph.slot {
            CountdownSlot::Colon if value == 1 => Some(&clock.colon_odd),
            CountdownSlot::Colon => Some(&clock.colon_even),
            _ => usize::try_from(value)
                .ok()
                .and_then(|digit| clock.digits.get(digit)),
        };
        let Some(sprite) = sprite else {
            continue;
        };
        // UI space has Y up from the bottom edge; quads are centered on their position.
        let translation = Vec3::new(
            left + x + sprite.width / 2.0,
            UI_HEIGHT - TOP - sprite.height / 2.0,
            UiPlane::CONTENT_Z + DEPTH_OFFSET,
        );
        if transform.translation != translation {
            transform.translation = translation;
        }
        if glyph.shown == Some(value) {
            continue;
        }
        commands.entity(entity).insert((
            Mesh2d(meshes.add(sprite.build_quad_mesh())),
            MeshMaterial2d::<UiGlyphMaterial>(clock.material.clone()),
        ));
        *visibility = Visibility::Inherited;
        glyph.shown = Some(value);
    }
}
