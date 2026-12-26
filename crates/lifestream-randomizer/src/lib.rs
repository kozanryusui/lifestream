//! Runs randomizer games.
//!
//! The plugin fills the seams of the engine and has no effect on vanilla
//! games:
//!
//! | Seam | Use |
//! | --- | --- |
//! | `NewGameVariants`, `StartNewGame` | The `RANDOMIZER` variant of the `NEW GAME` row and its start profile |
//! | `OpenOptionList`, `OptionListEvent` | The options window |
//! | `FieldDataTransforms` | Field patches and reward texts, only for memories with the randomizer save section |
//! | `FieldScriptSignal` | Location checks and item grants |
//! | `ExtraDrops`, `ExtItemCredited`, `BattleWon` | Boss and enemy checks, won boss battles |
//! | `EnemyItemRemovals`, `ItemCatalog` | Placed vanilla progression items, such as the breeding nuts, and all equipment out of enemy drops, steals and Morph; the progression items cannot be used or sold |
//! | `GrowthParameters` | EXP, AP and gil percentages of the gain options |
//! | `LimitLearning` | Battles teach no limits while limits are items |
//! | `BattleStatusRequest` | Traps during battles |
//! | `ForcedEncounter`, `ForcedEncounterStarted` | Encounter and Tonberry traps |
//! | `EncounterRate`, `EncounterToggle` | Encounter rate option and the button that turns random battles off and on |
//! | `MovementReversal` | Reverse Controls trap |
//! | `CreditsSkip`, `CreditsFinished` | Credits skip and statistics |
//! | `PartyMenuActions` | Assist opens the tracker |
//! | `OptionsExtraRow` | Options opens the connection window during an Archipelago game |
//! | `ShopExtensions`, `ShopOfferBought` | Shuffled stock and shop checks |
//! | Listed key items | Keys, goal items and vehicles in the key item menu |
//! | `WorldEntranceLocks` | World map entrances locked until their area key arrives |
//! | `WorldDestinationOverrides` | The desert entrance of the Corel Prison leads into the prison; Rocket Town is the town before the launch |
//! | `WorldChocoboCatch` | Caught chocobos stay on the map instead of going to the farm; a stable chocobo out on the map removes them |
//! | `FieldScriptAnswers` | Goal state for `QUERY` |
//! | Save extension | Randomizer state and game moment lock |
//! | Game moment | Earlier game moments in the fields of [`start`] that need them |
//!
//! | Module | Content |
//! | --- | --- |
//! | [`start`] | Main screen variant and start profile |
//! | [`archipelago`] | Archipelago connection, checks and received items |
//! | [`death_link`] | Death Link: game overs sent to and received from other players |
//! | [`status`] | Connection status materia |
//! | [`encounters`] | Button that turns random battles off and on, and its icon |
//! | [`tracker`] | Tracker screen on the party menu |
//! | [`traps`] | Trap effects |
//! | [`options`] | Options window, presets, generation and spoiler log |
//! | [`connection`] | Archipelago connection window |
//! | [`ending`] | Holy goal, credits skip and statistics |
//! | [`patches`] | Embedded field patches and reward texts |
//! | [`music`] | Early game music in Kalm and on the world map |
//! | [`audio_shuffle`] | Shuffled music and sounds |
//! | [`diamond`] | Diamond WEAPON spawn after the Huge Materia |
//! | [`shinra`] | Shinra Building key cards of the progressive key card item |
//! | [`session`] | Session resource, checks and item grants |
//! | [`reception`] | Overlay of items from outside the game |
//! | [`progress`] | Goal, area and item progress for the tracker and other plugins; reports of new checks |
//! | [`battle`] | Boss and enemy check items, extra battle drops and boss wins |
//! | [`goal`] | Goal query answers |
//! | [`hints`] | Hint texts and shown hints |
//! | [`join`] | Party options when characters join; limit and materia grants |
//! | [`key_items`] | Randomizer items in the key item menu |
//! | [`keys`] | World map entrances of missing area keys |
//! | [`entrances`] | Redirected world map entrances |
//! | [`shops`] | Shuffled shop stock and shop checks |
//! | [`stables`] | Progressive chocobos placed in the stables |

mod archipelago;
mod audio_shuffle;
mod battle;
mod connection;
mod death_link;
mod diamond;
mod encounters;
mod ending;
mod entrances;
mod goal;
mod hints;
mod join;
mod key_items;
mod keys;
mod music;
mod options;
mod patches;
mod progress;
mod reception;
mod session;
mod shinra;
mod shops;
mod stables;
mod start;
mod status;
mod tracker;
mod traps;

use archipelago::ChangeArchipelagoLogin;
pub use archipelago::{
    ArchipelagoGoalTest, ArchipelagoLogin, ArchipelagoStatus, ConnectArchipelago, GoalReached,
    LinkState,
};
pub use connection::ArchipelagoLoginText;
pub use options::{RandomizerOptionOverrides, RandomizerSeedText};
pub use progress::{
    BossDefeated, LocationChecked, ProgressCount, ProgressView, RandomizerProgress,
};
pub use reception::Announcement;
pub use session::{
    ExternalItem, ItemReceived, RandomizerBattleTestItems, RandomizerSession, RandomizerTestItems,
    ReceivedIndex,
};
pub use start::RandomizerStartOverride;
pub use traps::{ExternalTrap, ExternalTrapSystems, ExternalTraps, ReverseControls};

use bevy::prelude::*;
use bevy_clipboard::Clipboard;
use lifestream_app::game::encounter::{EncounterToggle, ForcedEncounter, ForcedEncounterStarted};
use lifestream_app::game::GameMemory;
use lifestream_app::player_input::MovementReversal;
use lifestream_app::scene::Scene;
use lifestream_field::data::FieldDataTransforms;
use lifestream_field::{FieldDataLoadedSystems, FieldPhase};
use lifestream_menu::option_list::OptionListSystems;
use lifestream_menu::title::{NewGameVariant, NewGameVariants};
use lifestream_randomizer_logic::definition::Definition;
use lifestream_randomizer_logic::validate::validate;
use lifestream_worldmap::{WorldAcceptSystems, WorldArrival, WorldInitSystems, WorldPhase};
use log::error;
use std::sync::Arc;

/// Name of the save extension section that holds the randomizer state.
pub const SAVE_SECTION: &str = lifestream_randomizer_logic::save::SAVE_SECTION;

/// Holds the randomizer definition, parsed and validated at startup.
#[derive(Resource, Clone)]
pub struct RandomizerDefinition(pub Arc<Definition>);

/// Plugin that adds randomizer games.
///
/// At startup it parses the definition and the patches, adds the main screen
/// variant and the field data transform, and registers the session systems.
/// A definition or patch that does not parse logs an error and leaves the
/// randomizer out; vanilla play is not affected.
pub struct RandomizerPlugin;

impl Plugin for RandomizerPlugin {
    fn build(&self, app: &mut App) {
        let definition = match Definition::load().and_then(|definition| {
            validate(&definition)?;
            Ok(definition)
        }) {
            Ok(definition) => RandomizerDefinition(Arc::new(definition)),
            Err(failure) => {
                error!("Randomizer definition: {failure:#}");
                return;
            }
        };
        let patches = match patches::parse_patches() {
            Ok(patches) => patches,
            Err(failure) => {
                error!("Randomizer patches: {failure:#}");
                return;
            }
        };
        let menus = patches::LoadedMenus::default();
        let world = app.world_mut();
        world
            .get_resource_or_insert_with(FieldDataTransforms::default)
            .0
            .push(patches::transform(
                patches,
                definition.clone(),
                menus.clone(),
            ));
        world
            .get_resource_or_insert_with(NewGameVariants::default)
            .0
            .extend([
                NewGameVariant {
                    label: "RANDOMIZER".to_string(),
                    id: start::RANDOMIZER_VARIANT,
                },
                NewGameVariant {
                    label: "ARCHIPELAGO".to_string(),
                    id: connection::ARCHIPELAGO_VARIANT,
                },
            ]);
        app.insert_resource(definition)
            .insert_resource(menus)
            .add_systems(
                OnEnter(FieldPhase::Load),
                start::set_field_game_moment
                    .before(FieldDataLoadedSystems::VmInit)
                    .run_if(resource_exists::<GameMemory>),
            )
            .add_systems(
                OnEnter(WorldPhase::Load),
                start::set_world_game_moment
                    .before(WorldInitSystems::Create)
                    .run_if(resource_exists::<GameMemory>),
            )
            .add_message::<ExternalItem>()
            .add_message::<ItemReceived>()
            .add_message::<LocationChecked>()
            .add_message::<BossDefeated>()
            .add_message::<ConnectArchipelago>()
            .add_message::<ChangeArchipelagoLogin>()
            .add_message::<GoalReached>()
            .add_message::<hints::HintShown>()
            .add_message::<death_link::DeathLinkReceived>()
            .add_message::<death_link::PartyDied>()
            .init_resource::<death_link::DeathLinkState>()
            .add_systems(OnEnter(Scene::GameOver), death_link::report_game_over)
            .add_systems(
                Update,
                (
                    death_link::apply_death_link
                        .after(archipelago::poll_archipelago)
                        .run_if(resource_exists::<RandomizerSession>),
                    death_link::clear_caused_death,
                ),
            )
            .init_resource::<ArchipelagoStatus>()
            // Share codes go through the system clipboard.
            .init_resource::<Clipboard>()
            .init_non_send::<archipelago::ArchipelagoClient>()
            .init_resource::<reception::ReceptionOverlay>()
            .init_resource::<traps::TrapSiren>()
            .init_resource::<traps::ReverseControls>()
            .init_resource::<traps::ExternalTraps>()
            .add_message::<reception::Announcement>()
            .init_resource::<ForcedEncounter>()
            .init_resource::<EncounterToggle>()
            .init_resource::<MovementReversal>()
            .add_message::<ForcedEncounterStarted>()
            .add_systems(
                Update,
                (
                    traps::spring_external_traps,
                    traps::release_waiting_traps,
                    traps::run_reverse_controls,
                    traps::stop_trap_sounds,
                )
                    .in_set(ExternalTrapSystems)
                    .after(session::deliver_items),
            )
            .add_systems(
                Update,
                (
                    options::handle_options,
                    connection::handle_connection_window,
                )
                    .after(OptionListSystems),
            )
            .add_systems(
                Update,
                status::show_status_materia
                    .after(archipelago::poll_archipelago)
                    .run_if(resource_exists::<GameMemory>),
            )
            .add_systems(
                Update,
                (
                    encounters::toggle_encounters
                        .after(session::sync_session)
                        .before(battle::sync_growth),
                    encounters::show_encounter_icon,
                )
                    .chain()
                    .run_if(resource_exists::<GameMemory>),
            )
            // A save that loads onto the world map installs its memory and
            // its arrival in the same frame, and the world map starts before
            // the next Update. The session and the settings that the world
            // map reads only at its start therefore follow the memory here.
            .add_systems(
                Last,
                (
                    session::sync_session.run_if(resource_exists::<GameMemory>),
                    audio_shuffle::sync_audio_shuffle,
                    music::sync_world_music,
                    stables::sync_chocobo_catch,
                    diamond::sync_ultimate_weapon.run_if(resource_exists::<GameMemory>),
                    battle::sync_weapon_flags.run_if(resource_exists::<GameMemory>),
                    (
                        session::repair_vehicles,
                        diamond::repair_diamond_weapon,
                        diamond::prepare_ultimate_weapon,
                    )
                        .chain()
                        .run_if(resource_exists::<RandomizerSession>)
                        .run_if(resource_exists::<WorldArrival>),
                )
                    .chain()
                    .before(WorldAcceptSystems),
            )
            .add_systems(
                Update,
                (
                    diamond::sync_diamond_weapon,
                    shinra::sync_keycards,
                    battle::sync_formation_swaps,
                    battle::sync_level_scaling,
                )
                    .run_if(resource_exists::<GameMemory>),
            )
            .add_systems(
                Update,
                reception::show_receptions
                    .after(session::deliver_items)
                    .run_if(resource_exists::<GameMemory>),
            )
            .add_systems(
                Update,
                (
                    options::open_options,
                    (
                        connection::sync_options_row,
                        connection::open_connection_window,
                    )
                        .chain(),
                    session::sync_session,
                    battle::sync_battle_checks,
                    battle::sync_withheld_items,
                    battle::sync_growth,
                    battle::sync_yuffie_fight,
                    join::sync_limit_learning,
                    key_items::sync_key_items,
                    keys::sync_entrance_locks,
                    entrances::sync_world_entrances,
                    tracker::sync_tracker_action,
                    ending::sync_credits_skip,
                    ending::show_statistics,
                    shops::sync_shops,
                    tracker::open_tracker,
                    (archipelago::change_login, archipelago::poll_archipelago).chain(),
                    (
                        join::join_start_roster,
                        shops::draw_shop_stock,
                        shops::handle_bought_offers,
                        shops::record_opened_shops,
                        entrances::record_found_entrances,
                        ending::finish_field_goal,
                        ending::finish_sephiroth_goal,
                        session::handle_signals,
                        hints::handle_hint_signals,
                        stables::handle_stable_signals,
                        battle::handle_credited_checks,
                        battle::record_boss_wins,
                        session::send_test_items,
                        session::send_battle_test_items,
                        session::queue_external_items,
                        session::deliver_items,
                        progress::report_progress,
                        start::sync_phs_visibility,
                        patches::refresh_menus,
                    )
                        .chain()
                        .run_if(resource_exists::<RandomizerSession>),
                    goal::update_goal_answers,
                )
                    .chain()
                    .run_if(resource_exists::<GameMemory>),
            );
    }
}
