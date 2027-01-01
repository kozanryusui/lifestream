//! Field shop menu integration lives here.
//!
//! The module loads embedded definitions, owns shop session state, renders the
//! five active pages and two quantity-modal modes, consumes semantic repeat
//! input, and applies typed transactions. The parent menu module retains fade,
//! pause, and VM completion ownership.

mod confirmation;
mod data;
mod input;
mod interaction;
mod layout;
mod navigation;
mod render;
mod state;
mod update;

use super::GameMenuState;
use lifestream_ui::color::UiColorMaterial;

use bevy::prelude::*;

pub(crate) use data::ActiveShop;
pub use data::{
    CheckOffer, ShopData, ShopExtensions, ShopOffer, ShopOfferBought, ShopOfferShown, ShopOpened,
};
pub(crate) use input::shop_handle_input;
pub(crate) use render::{spawn_shop_screen, ShopUiEntities};
pub(crate) use state::ShopState;
pub(crate) use update::shop_update_ui;

/// Registers shop data and fixed-frame portrait effects on the game-menu plugin.
pub(super) fn register(app: &mut App) {
    data::register_shop_data(app);
    app.add_message::<update::ShopUiUpdate>()
        .add_systems(OnExit(GameMenuState::Shop), cleanup_shop)
        .add_systems(
            FixedUpdate,
            shop_update_portrait_highlights.run_if(in_state(GameMenuState::Shop)),
        );
}

/// Removes shop resources after the lifecycle leaves its interactive state.
fn cleanup_shop(mut commands: Commands, ui_entities: Res<ShopUiEntities>) {
    render::remove_shop_screen(&mut commands, &ui_entities);
    commands.remove_resource::<ShopState>();
    commands.remove_resource::<ActiveShop>();
}

/// Updates active-party portrait backdrop brightness on the fixed menu cadence.
fn shop_update_portrait_highlights(
    mut state: ResMut<ShopState>,
    highlights: Query<&MeshMaterial2d<UiColorMaterial>, With<render::ShopPortraitHighlight>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
) {
    let brightness = state.portrait_brightness();
    state.portrait_frame = state.portrait_frame.wrapping_add(1);

    for material in &highlights {
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.color = Color::srgba(brightness, brightness, brightness, 160.0 / 255.0);
        }
    }
}
