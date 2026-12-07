//! Constructs scene-owned battle result windows and retained content roots.
//!
//! Result initialization supplies actor identities and reward counts. The common
//! UI toolkit owns chrome, portraits, fonts and framed gauges. Render systems
//! control visibility and motion after construction in the last schedule.

mod experience;
mod loot;

use super::{notices, ResultDigits, ResultNumber, ResultScreen, ResultScreenReady, UnitMark};
use crate::{
    combatant::{party::PartyMember, ActorIdentity},
    outcome::reward::RewardProgress,
    result::{GilCounter, ResultProgress},
};
use lifestream_app::game::GameMemory;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::{UI_HEIGHT, UI_WIDTH},
    canvas::UiCanvas,
    draw::UiDrawTarget,
    geometry::UiPointCoordinates,
    window::UiWindowSurface,
    LifestreamUi, UiPointLowRes, UiSizeLowRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Constructs results in [`Last`] after fixed ending and result initialization.
///
/// Suppressed rewards omit the screen. Parenting under the battle root gives
/// scene teardown ownership of every window, text, portrait and gauge.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    game: Res<GameMemory>,
    roots: Query<
        (Entity, &RewardProgress),
        (
            With<ResultProgress>,
            With<GilCounter>,
            Without<ResultScreenReady>,
        ),
    >,
    actors: Query<(Entity, &PartyMember, &ActorIdentity)>,
) {
    for (root, rewards) in &roots {
        let screen = ui.spawn_screen(&mut commands, ResultScreen);
        commands
            .entity(root)
            .add_child(screen.root)
            .insert(ResultScreenReady);
        let canvas = UiCanvas::new_child(
            RenderLayers::layer(UiPlane::Menu.id()),
            UI_HEIGHT,
            screen.root,
        );
        ui.solid_rect_centered(
            &mut commands,
            &canvas,
            UiSizeLowRes::new(UI_WIDTH, UI_HEIGHT),
            Color::BLACK,
            UiPointLowRes::new(160.0, 120.0),
            UiPlane::CONTENT_Z + 110.0,
        );
        experience::spawn(&mut commands, &mut ui, &screen, &game, &actors);
        notices::spawn(&mut commands, &mut ui, &screen, root, &game, &actors);
        let drops =
            matches!(rewards, RewardProgress::Prepared(proposal) if !proposal.drops.is_empty());
        loot::spawn(&mut commands, &mut ui, &screen, &game, &canvas, drops);
    }
}

/// Spawns an empty number root whose top-left corner sits at `point` in `surface`.
///
/// [`present_values`](super::present_values) draws the battle-window digits
/// beneath it. `unit` holds the mark drawn after the digits and its offset from
/// `point` in logical UI pixels.
fn digit_root(
    commands: &mut Commands,
    surface: &UiWindowSurface,
    point: UiPointLowRes,
    number: ResultNumber,
    unit: Option<(UnitMark, Vec2)>,
) {
    let root = commands
        .spawn((
            number,
            ResultDigits { unit, shown: None },
            Transform::from_translation(surface.top_left_position(point.logical_point(), 1.0)),
            Visibility::Inherited,
            surface.render_layers().clone(),
        ))
        .id();
    commands.entity(surface.content_root).add_child(root);
}
