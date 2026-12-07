//! Shop input dispatch lives here.
//!
//! The update system consumes semantic press-or-repeat edges, applies a shop
//! interaction, emits sound feedback, and requests visible UI updates. Screen
//! entity mutation belongs to the ordered UI update system.

use super::{
    confirmation::confirm,
    data::{ActiveShop, ShopOfferBought},
    interaction::{cancel, navigate, ShopInteraction},
    state::ShopState,
    update::ShopUiUpdate,
};
use crate::{
    fade::write_black_fade,
    state::{ActiveMenuTransition, ScriptedMenu, ScriptedPhase},
};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::resource::ItemCatalog;
use lifestream_media::audio::PlaySound;
use lifestream_ui::fade::{FadeLayer, FadeMessage};

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use lifestream_types::TimedFadeKind;

/// Handles shop navigation, confirmation, cancellation, and transactions.
pub(crate) fn shop_handle_input(
    input: Res<PlayerInput>,
    mut state: ResMut<ShopState>,
    mut active_shop: ResMut<ActiveShop>,
    catalog: Res<ItemCatalog>,
    mut memory: ResMut<GameMemory>,
    mut transition: ResMut<ActiveMenuTransition>,
    mut fades: MessageWriter<FadeMessage>,
    mut sounds: MessageWriter<PlaySound>,
    mut updates: MessageWriter<ShopUiUpdate>,
    mut bought: MessageWriter<ShopOfferBought>,
) {
    let ActiveMenuTransition::Scripted {
        menu: ScriptedMenu::Shop { .. },
        phase,
    } = &mut *transition
    else {
        return;
    };
    if *phase != ScriptedPhase::Interactive {
        return;
    }
    let previous = state.clone();
    let interaction = if input.was_pressed_or_repeated(InputButton::Cancel) {
        cancel(&mut state)
    } else if input.was_pressed_or_repeated(InputButton::Ok) {
        let active_shop = &mut *active_shop;
        confirm(
            &mut state,
            &mut active_shop.definition,
            &mut active_shop.bought,
            &catalog,
            &mut memory.memory,
        )
    } else if navigate(
        &input,
        &mut state,
        &active_shop.definition,
        &catalog,
        &memory.memory,
    ) {
        ShopInteraction::Moved
    } else {
        ShopInteraction::Unchanged
    };

    let shop = active_shop.shop_id;
    for offer in active_shop.bought.drain(..) {
        bought.write(ShopOfferBought { shop, offer });
    }
    if let Some(sound) = interaction.sound() {
        sounds.write(PlaySound::menu(sound));
    }
    if interaction == ShopInteraction::CloseRequested {
        close_shop(phase, &mut fades);
        return;
    }
    if interaction.changed() {
        updates.write(ShopUiUpdate {
            previous,
            inventory_changed: interaction.inventory_changed(),
        });
    }
}

/// Starts the parent menu fade-out for shop exit.
fn close_shop(phase: &mut ScriptedPhase, fades: &mut MessageWriter<FadeMessage>) {
    *phase = ScriptedPhase::MenuFadeOut;
    write_black_fade(
        fades,
        FadeLayer::MenuOverlay,
        TimedFadeKind::ColorOverlayFadeOut,
        0.0,
    );
}
