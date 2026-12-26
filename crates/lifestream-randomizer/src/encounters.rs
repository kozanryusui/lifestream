//! Turns random battles off and on with a button and shows an icon while they are off.
//!
//! The "Encounter toggle" option makes [`InputButton::Encounters`] work on the
//! field and the world map. The session keeps the state, so a save restores
//! it, and [`crate::battle::sync_growth`] sets the encounter rate to 0 while
//! random battles are off. Scripted battles and the battle traps ignore the
//! encounter rate.
//!
//! The icon is the item icon of the swords with a small red cross beside it.
//! It sits on the overlay UI plane in the bottom left corner and shows only on
//! the field and the world map.

use crate::session::RandomizerSession;
use crate::{RandomizerDefinition, SAVE_SECTION};

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterToggle;
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::scene::Scene;
use lifestream_formats::ItemId;
use lifestream_randomizer_logic::rule::OptionValue;
use lifestream_render::layer::UiPlane;
use lifestream_ui::camera::EdgeAnchor;
use lifestream_ui::canvas::UiCanvas;
use lifestream_ui::window::UiWindowId;
use lifestream_ui::{LifestreamUi, UiPointHighRes};
use log::{error, info};

/// Logical screen height in low-resolution pixels.
const SCREEN_HEIGHT: f32 = 240.0;

/// Top-left point of the sword in high-resolution pixels of the 640 by 480 screen.
const SWORD_POINT: (i16, i16) = (16, 416);

/// Size of the sword relative to the item lists.
const SWORD_SCALE: f32 = 1.5;

/// Offset of the cross from the sword in high-resolution pixels.
const CROSS_OFFSET: (i16, i16) = (26, 28);

/// Size of the cross relative to the refused hand of battles.
const CROSS_SCALE: f32 = 0.55;

/// Raw item id of the Buster Sword.
const BUSTER_SWORD: u16 = 0x80;

/// Marks the root of the encounter icon.
#[derive(Component)]
pub(crate) struct EncounterIcon;

/// Turns random battles off or on when the player presses the encounter button.
///
/// Writes [`EncounterToggle`] from the options of the session. The button
/// works while the field or the world map is the active scene.
pub(crate) fn toggle_encounters(
    session: Option<ResMut<RandomizerSession>>,
    definition: Res<RandomizerDefinition>,
    input: Res<PlayerInput>,
    scene: Res<State<Scene>>,
    mut memory: ResMut<GameMemory>,
    mut toggle: ResMut<EncounterToggle>,
) {
    let positive = |key: &str| {
        session.as_ref().is_some_and(|session| {
            matches!(
                session.state.option(&definition.0, key),
                Some(OptionValue::Integer(value)) if value >= 1
            )
        })
    };
    let available = positive("encounter_toggle") && positive("encounter_rate");
    toggle.set_if_neq(EncounterToggle { available });
    if !available
        || !input.was_pressed(InputButton::Encounters)
        || !matches!(scene.get(), Scene::Field | Scene::World)
    {
        return;
    }
    if let Some(mut session) = session {
        let off = !session.state.encounters_off;
        session.state.encounters_off = off;
        info!("Random battles {}", if off { "off" } else { "on" });
        if let Err(failure) = memory.memory.set_save_section(SAVE_SECTION, &session.state) {
            error!("Randomizer save section: {failure:#}");
        }
    }
}

/// Shows the icon on the field and the world map while random battles are off.
pub(crate) fn show_encounter_icon(
    mut commands: Commands,
    session: Option<Res<RandomizerSession>>,
    scene: Res<State<Scene>>,
    mut ui: LifestreamUi,
    icons: Query<Entity, With<EncounterIcon>>,
) {
    let wanted = session.is_some_and(|session| session.state.encounters_off)
        && matches!(scene.get(), Scene::Field | Scene::World);
    if wanted != icons.is_empty() {
        return;
    }
    if !wanted {
        for icon in &icons {
            commands.entity(icon).despawn();
        }
        return;
    }
    let Some(buster_sword) = ItemId::new(BUSTER_SWORD) else {
        return;
    };
    let root = commands
        .spawn((
            EncounterIcon,
            EdgeAnchor::BottomLeft,
            Transform::default(),
            Visibility::Inherited,
        ))
        .id();
    let canvas = UiCanvas::new_child(
        RenderLayers::layer(UiPlane::Overlay.id()),
        SCREEN_HEIGHT,
        root,
    );
    let z = UiWindowId::Notification.z_position() + 4.0;
    let mut sword = ui.gui.shop_icons.item(&buster_sword).clone();
    sword.sprite.width *= SWORD_SCALE;
    sword.sprite.height *= SWORD_SCALE;
    let mut cross = ui.gui.cursor.refusal_cross.clone();
    cross.sprite.width *= CROSS_SCALE;
    cross.sprite.height *= CROSS_SCALE;
    let (x, y) = SWORD_POINT;
    let (cross_x, cross_y) = CROSS_OFFSET;
    ui.atlas_sprite(&mut commands, &canvas, &sword, UiPointHighRes::new(x, y), z);
    ui.atlas_sprite(
        &mut commands,
        &canvas,
        &cross,
        UiPointHighRes::new(x + cross_x, y + cross_y),
        z + 0.2,
    );
}
