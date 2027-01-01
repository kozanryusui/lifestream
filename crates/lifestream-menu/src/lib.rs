//! Runs party menus, scripted menu screens and tutorial playback.
//!
//! Menu owns screen entities, semantic input and modal transitions. Application
//! adapters suspend exploration; save requests delegate scene activation and
//! persistent capture to application services. Drawing uses the renderer crate.
//!
//! Typed lifecycle state separates field and world party handoffs from scripted overlays.
//! Fixed systems own scene fades; each screen consumes input during Update.

mod abort;
pub mod actions;
mod art;
mod close;
mod fade;
mod feedback;
mod game_over;
pub mod host;
pub mod input;
mod mount;
mod name_entry;
pub mod option_list;
mod options;
mod party;
mod party_select;
mod request;
pub mod save_browser;
mod save_host;
mod shop;
pub mod socket;
mod state;
mod text_entry;
pub mod title;
mod transition;
pub(crate) mod tutorial;
mod widgets;

pub use shop::{
    CheckOffer, ShopData, ShopExtensions, ShopOffer, ShopOfferBought, ShopOfferShown, ShopOpened,
};

use self::{
    close::menu_handle_party_closed,
    request::{menu_handle_party_request, menu_handle_requests},
    transition::menu_advance_transition,
};
use bevy::prelude::*;
use host::PartyHost;
use host::{
    ContinueRevealed, MenuAbort, MenuCompleted, MenuHostSystems, MenuRequest, PartyMenuRequest,
    TutorialRequest,
};
use lifestream_app::language::{log_reload_failure, LanguageReload};
use lifestream_app::scene::SceneStack;
use lifestream_app::scene::{MenuScene, Scene};
use lifestream_app::state::{AppLoadSystems, AppState};
use lifestream_ui::fade::FadeSystems;
use state::{ActiveMenuTransition, PartyPhase};

/// Plugin that owns game-menu requests and transition state.
///
/// Handles [`MenuRequest`] and registers party lifecycle handlers, fixed-frame
/// transition systems, the menu overlay fade, the game over screen and
/// variable-frame menu input.
pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        game_over::configure(app);
        app.add_sub_state::<GameMenuState>()
            .add_message::<PartyMenuRequest>()
            .add_message::<MenuCompleted>()
            .add_message::<ContinueRevealed>()
            .add_message::<MenuRequest>()
            .add_message::<MenuAbort>()
            .add_message::<TutorialRequest>()
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                art::menu_art_load.in_set(AppLoadSystems::DerivedResources),
            )
            .add_systems(
                LanguageReload,
                art::menu_art_load
                    .pipe(log_reload_failure)
                    .in_set(AppLoadSystems::DerivedResources),
            );
        app.add_systems(
            Update,
            // Abort requests arrive only after GUI resources load; the gate keeps
            // the system from validating UI resources during startup.
            abort::abort
                .run_if(on_message::<MenuAbort>)
                .before(MenuHostSystems::Close)
                .before(save_browser::SaveBrowserSystems),
        );
        tutorial::register(app);
        app.init_resource::<input::MenuInput>().add_systems(
            Update,
            input::sample
                .before(party::PartyMenuSystems::Update)
                .before(save_browser::SaveBrowserSystems),
        );
        name_entry::register(app);
        party::register(app);
        party_select::register(app);
        shop::register(app);
        save_browser::register(app);
        options::register(app);
        text_entry::register(app);
        option_list::register(app);
        app.add_systems(
            Update,
            save_host::update
                .after(save_browser::SaveBrowserSystems)
                .run_if(in_state(GameMenuState::Save)),
        )
        .add_systems(OnExit(GameMenuState::Save), save_host::cleanup);
        // The menu overlay advances in every fixed frame, also while the menu
        // scene suspends the field frame. A tick completes the running fade,
        // advances the transition and then applies the transition's requests.
        app.add_systems(
            FixedUpdate,
            (
                fade::apply_messages
                    .in_set(FadeSystems::ApplyRequests)
                    .after(MenuHostSystems::Advance),
                fade::finalize_completions.in_set(FadeSystems::FinalizeCompletion),
            ),
        )
        .add_systems(
            FixedUpdate,
            menu_handle_party_request
                .in_set(MenuHostSystems::PartyRequests)
                .run_if(on_message::<PartyMenuRequest>),
        )
        .add_systems(
            FixedUpdate,
            menu_handle_requests
                .in_set(MenuHostSystems::ScriptRequests)
                .before(FadeSystems::ApplyRequests)
                .run_if(in_state(Scene::Field)),
        )
        .add_systems(
            FixedUpdate,
            menu_advance_transition
                .in_set(MenuHostSystems::Advance)
                .after(FadeSystems::FinalizeCompletion)
                .run_if(resource_exists::<ActiveMenuTransition>),
        )
        .add_systems(
            Update,
            name_entry::name_entry_handle_input
                .in_set(MenuHostSystems::Input)
                .before(party::PartyMenuSystems::Update)
                .run_if(name_entry_accepts_input),
        )
        .add_systems(
            Update,
            (shop::shop_handle_input, shop::shop_update_ui)
                .chain()
                .in_set(MenuHostSystems::Input)
                .run_if(host::field_suspended)
                .run_if(in_state(GameMenuState::Shop)),
        )
        .add_systems(
            Update,
            menu_handle_party_closed
                .in_set(MenuHostSystems::Close)
                .after(party::PartyMenuSystems::Update)
                .run_if(on_message::<party::PartyMenuClosed>),
        );
    }
}

/// Identifies the phase of the menu scene.
///
/// It exists while a menu is on the scene stack and starts at
/// [`GameMenuState::Transition`]. The field fade-out before the menu scene and
/// the field fade-in after it belong to the menu transition, not to this state;
/// [`party_menu_request_allowed`] reports whether the field may request the
/// party menu during a transition.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Hash, SubStates)]
#[source(MenuScene = MenuScene)]
pub enum GameMenuState {
    /// A game menu is entering, leaving, or cleaning up.
    #[default]
    Transition,
    /// The name-entry menu accepts player input.
    NameEntry,
    /// The shop menu accepts player input and animates its content.
    Shop,
    /// The player-opened party top menu accepts uncapped player input.
    Party,
    /// Scripted party selection accepts uncapped player input.
    PartySelect,
    /// Scripted native Save owns input while the field remains paused.
    Save,
}

/// Returns whether a field Menu press may request the party menu.
///
/// The press counts while no menu transition runs and during the field
/// fade-in after the party menu closes. A request in that fade-in opens the
/// menu again without the field fade-out.
pub fn party_menu_request_allowed(world: &World) -> bool {
    match world.get_resource::<ActiveMenuTransition>() {
        None => true,
        Some(ActiveMenuTransition::Party {
            host: PartyHost::Field,
            phase: PartyPhase::FieldFadeIn,
            ..
        }) => true,
        Some(_) => false,
    }
}

/// Reports whether name entry owns input: as a scripted menu or as a rename above Status.
///
/// Input needs a [`name_entry::NameEntryState`]; a rename that ended leaves
/// only the [`name_entry::StatusRename`] marker until Status removes it.
fn name_entry_accepts_input(
    rename: Option<Res<name_entry::StatusRename>>,
    state: Option<Res<name_entry::NameEntryState>>,
    scenes: Res<State<SceneStack>>,
    menu: Option<Res<State<GameMenuState>>>,
) -> bool {
    state.is_some()
        && (rename.is_some()
            || (host::field_suspended(scenes)
                && menu.is_some_and(|menu| *menu.get() == GameMenuState::NameEntry)))
}
