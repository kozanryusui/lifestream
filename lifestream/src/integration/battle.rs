//! Starts battles over the field or the world map and returns to the source.
//!
//! Acceptance and return run in Last so fixed catch-up ticks observe a stable
//! owner. The battle scene on the scene stack stops the source: field and world
//! systems run only while their scene is active, and scene suspension turns off
//! the source cameras and pauses its animations.
//!
//! Field and world battles enter as encounter requests after the battle swirl.
//! A waiting field script resumes, and the world restores its music, after the
//! battle returns or when the battle cannot start.
//!
//! A world countdown battle writes its countdown to the shared field countdown
//! and runs as a timed battle. When it returns with the countdown at zero and
//! without an escape, the game ends (Emerald Weapon without the underwater bit).

use lifestream_app::game::{GameClockHold, GameMemory};
use lifestream_app::player_input::ClearInputEdges;
use lifestream_battle::{
    swirl, BattleDuration, BattleLifecycleSystems, BattleRequest, BattleReturn, BattleSession,
    BattleSessionId, BattleSessions, EncounterFailed, EncounterRequest, PartySwitchBattle,
};
#[cfg(feature = "dev-tools")]
use lifestream_battle::{BattleHandoffPreview, BattleViewerReady};
use lifestream_field::{
    encounter::{start_encounter, FieldBattleFinished, FieldBattleSource},
    field_running,
};
use lifestream_media::audio::{
    AudioCommandMessage, AudioUpdateSystems, SelectSoundBank, SoundBank,
};
use lifestream_worldmap::{WorldBattleFinished, WorldBattleSource};

use super::game_over::GameOverRequest;
use crate::ui::{
    color::UiColorMaterial,
    fade::{
        FadeCompletionMessage, FadeLayer, FadeMessage, FadeOverlay, FadeOwner, FadeRequestMessage,
    },
};

use bevy::prelude::*;
use lifestream_app::game::encounter::{EncounterRules, StartEncounter};
use lifestream_app::scene::{Scene, SceneReentry, SceneRequest, SceneStack};
use lifestream_app::state::AppState;
use lifestream_state::BattleResult;
use lifestream_state::CountdownTimer;
use lifestream_types::FrameDuration;
use log::{info, warn};

/// Frame count of the field fade-in from black after a battle returns to the field.
const FIELD_RETURN_FADE_IN_FRAMES: u16 = 32;

/// Starts a development request in Last after startup field preparation succeeds.
#[cfg(feature = "dev-tools")]
fn request_preview(
    mut commands: Commands,
    preview: Option<Res<BattleHandoffPreview>>,
    field: FieldBattleSource,
    scene: Res<State<Scene>>,
    mut requests: MessageWriter<BattleRequest>,
) {
    let Some(preview) = preview else {
        return;
    };
    if !field.ready() || *scene.get() != Scene::Field {
        return;
    }
    commands.remove_resource::<BattleHandoffPreview>();
    requests.write(BattleRequest {
        source: Scene::Field,
        duration: BattleDuration::Ticks {
            remaining: preview.ticks,
        },
    });
}

/// Requests battles through the production encounter path for development runs.
///
/// The executable inserts it from repeated `--encounter <formation>` options.
/// Each battle starts once the field or the world map runs again, as if a script
/// or the random roll had requested it; the resource is removed after the last.
#[derive(Resource)]
pub struct StartupEncounter {
    /// Scene battle formation IDs from 0 through 1023, in start order.
    pub formations: Vec<u16>,
}

/// Starts the command-line encounter in Last once a source scene runs.
fn request_startup_encounter(
    mut commands: Commands,
    startup: Option<ResMut<StartupEncounter>>,
    field: FieldBattleSource,
    world: WorldBattleSource,
    scene: Res<State<Scene>>,
    mut encounters: MessageWriter<StartEncounter>,
) {
    let Some(mut startup) = startup else {
        return;
    };
    let Some(formation) = startup.formations.first().cloned() else {
        commands.remove_resource::<StartupEncounter>();
        return;
    };
    match scene.get() {
        Scene::Field if field.ready() => {
            encounters.write(start_encounter(formation, &default()));
        }
        Scene::World if world.ready() => {
            encounters.write(StartEncounter {
                source: Scene::World,
                formation,
                rules: EncounterRules::default(),
                defeat_ends_game: true,
                countdown: None,
            });
        }
        _ => return,
    }
    startup.formations.remove(0);
}

/// Selects which results of the latest forwarded encounter end the game.
///
/// Encounter forwarding writes it; battle return reads it.
#[derive(Resource, Default)]
struct GameOverRules {
    /// Whether a defeat ends the game. Field scripts can return a defeated party
    /// to the field; world battles always end the game.
    defeat: bool,
    /// Whether an expired countdown ends the game unless the party escaped. Only
    /// world countdown battles set it; the check reads the countdown after the
    /// battle, so a victory in the second the countdown expires also ends the game.
    countdown: bool,
}

/// Starts the battle swirl for field and world battles in Last.
///
/// Requests apply in write order. The swirl counts the battle;
/// a field battle starts the battle music. The swirl start pushes the battle
/// scene, which stops the source. A request that arrives while the battle
/// scene is on the stack, or a field request while the field is not ready
/// (such as in the frame of a map jump), goes to battle preparation directly,
/// where acceptance rejects it and a waiting field script resumes. The field
/// battle after an accepted party switch ([`PartySwitchBattle`]) also goes to
/// battle preparation directly, so it starts without the swirl. A battle
/// that suspended a field with a pending map jump would leave the jump
/// waiting for its fade forever.
#[allow(clippy::too_many_arguments)]
fn forward_encounters(
    mut commands: Commands,
    mut requests: MessageReader<StartEncounter>,
    mut encounters: MessageWriter<EncounterRequest>,
    mut game_over: ResMut<GameOverRules>,
    stack: Res<State<SceneStack>>,
    mut scenes: MessageWriter<SceneRequest>,
    mut music: MessageWriter<AudioCommandMessage>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut memory: ResMut<GameMemory>,
    (field, switch): (FieldBattleSource, Option<Res<PartySwitchBattle>>),
) {
    let mut busy = stack.active == Scene::Battle;
    let mut switch = switch.is_some();
    for request in requests.read() {
        let source = request.source.clone();
        if !matches!(source, Scene::Field | Scene::World) {
            warn!("Ignored battle request from {source:?}");
            continue;
        }
        // The battle of the next party after a party switch starts without the
        // swirl and its sound; the battle music of the previous party plays on.
        if switch && source == Scene::Field && !busy && field.ready() {
            switch = false;
            commands.remove_resource::<PartySwitchBattle>();
            *game_over = GameOverRules {
                defeat: request.defeat_ends_game,
                countdown: request.countdown.is_some(),
            };
            if let Some(seconds) = request.countdown {
                CountdownTimer::from_total_seconds(seconds).write_to_memory(&mut memory.memory);
            }
            memory.memory.count_battle();
            encounters.write(EncounterRequest {
                source,
                formation: request.formation,
                rules: request.rules.clone(),
            });
            busy = true;
            continue;
        }
        if busy || (source == Scene::Field && !field.ready()) {
            encounters.write(EncounterRequest {
                source,
                formation: request.formation,
                rules: request.rules.clone(),
            });
            continue;
        }
        *game_over = GameOverRules {
            defeat: request.defeat_ends_game,
            countdown: request.countdown.is_some(),
        };
        // The battle and its countdown display read the shared countdown.
        if let Some(seconds) = request.countdown {
            CountdownTimer::from_total_seconds(seconds).write_to_memory(&mut memory.memory);
        }
        let started = swirl::start(
            &mut commands,
            &mut meshes,
            &mut materials,
            source.clone(),
            request.formation,
            request.rules.clone(),
        );
        commands.insert_resource(started);
        scenes.write(SceneRequest::Push(Scene::Battle));
        memory.memory.count_battle();
        if source == Scene::Field {
            music.write(AudioCommandMessage::StartBattleMusic);
        }
        busy = true;
    }
}

/// Releases sources whose battle could not start, in Last after acceptance.
///
/// A field script continues with the previous battle result; the world restores
/// its music and encounter grace. The swirl pops the battle scene.
fn release_failed_encounters(
    mut failures: MessageReader<EncounterFailed>,
    mut fields: MessageWriter<FieldBattleFinished>,
    mut worlds: MessageWriter<WorldBattleFinished>,
) {
    for failure in failures.read() {
        match &failure.source {
            Scene::Field => {
                fields.write(FieldBattleFinished);
            }
            Scene::World => {
                worlds.write(WorldBattleFinished {
                    returned: false,
                    escaped: false,
                });
            }
            _ => {}
        }
    }
}

/// Accepts a battle request in Last and starts the battle session.
///
/// Duplicate requests and source transitions leave ownership unchanged. A
/// request without a swirl needs its source scene active and pushes the battle
/// scene. A session that starts over the field also turns the field's engine
/// overlay opaque black. The swirl or the session covers the window by then,
/// and the black overlay hides the field when its cameras turn on at the battle
/// return, until the field fade-in starts from black. A running fade of another
/// owner than the field load ends with a [`FadeCompletionMessage`].
fn accept(
    mut commands: Commands,
    mut requests: MessageReader<BattleRequest>,
    session: Option<Res<BattleSession>>,
    mut sessions: ResMut<BattleSessions>,
    field: FieldBattleSource,
    world: WorldBattleSource,
    stack: Res<State<SceneStack>>,
    mut scenes: MessageWriter<SceneRequest>,
    mut clear: MessageWriter<ClearInputEdges>,
    mut music: MessageWriter<AudioCommandMessage>,
    mut failures: MessageWriter<EncounterFailed>,
    mut completions: MessageWriter<FadeCompletionMessage>,
    mut overlays: Query<&mut FadeOverlay>,
) {
    let mut occupied = session.is_some();
    for request in requests.read() {
        // The swirl pushed the battle scene over its source, which counts as ready.
        let frozen =
            stack.active == Scene::Battle && stack.suspended.last() == Some(&request.source);
        let source_ready = match &request.source {
            Scene::Field => (field.ready() && stack.active == Scene::Field) || frozen,
            Scene::World => {
                (world.ready() && stack.active == Scene::World) || (world.loaded() && frozen)
            }
            _ => false,
        };
        if occupied
            || !source_ready
            || world.arriving()
            || matches!(request.duration, BattleDuration::Ticks { remaining: 0 })
        {
            warn!("Rejected battle request at an unavailable source boundary");
            if matches!(request.duration, BattleDuration::UntilResult) {
                failures.write(EncounterFailed {
                    source: request.source.clone(),
                });
            }
            continue;
        }
        let Some(next) = sessions.allocated.checked_add(1) else {
            warn!("Battle session identity capacity exhausted");
            continue;
        };
        sessions.allocated = next;
        let id = BattleSessionId { value: next };
        // The swirl already started the battle music.
        if request.source == Scene::Field
            && matches!(request.duration, BattleDuration::UntilResult)
            && !frozen
        {
            music.write(AudioCommandMessage::StartBattleMusic);
        }
        if !frozen {
            scenes.write(SceneRequest::Push(Scene::Battle));
        }
        if request.source == Scene::Field {
            for mut overlay in &mut overlays {
                if overlay.layer != FadeLayer::FieldOverlay {
                    continue;
                }
                // The battle return fade-in has the field-load owner and takes
                // over the wait of a field-load fade-in, so that fade reports
                // no completion. Another owner, such as the menu fade-in that
                // the player can walk into an encounter during, must see its
                // fade end.
                match overlay.state.reset_for_field_load() {
                    Some(FadeOwner::FieldLoad) | None => {}
                    Some(owner) => {
                        completions.write(FadeCompletionMessage {
                            layer: FadeLayer::FieldOverlay,
                            owner,
                        });
                    }
                }
            }
        }
        commands.insert_resource(BattleSession {
            id,
            source: request.source.clone(),
            duration: request.duration,
        });
        clear.write(ClearInputEdges);
        occupied = true;
        info!("Accepted battle session {next}");
    }
}

/// Resumes the matching source in Last and retires its session resources.
///
/// Pops the battle scene, and scene suspension restores the source cameras and
/// animations. A field return
/// starts the field fade-in from the black overlay that the battle start set.
/// Input edges are cleared at the next fixed latch. A world battle that runs
/// until its result marks the world with [`SceneReentry`], so its cameras stay
/// off, and answers with [`WorldBattleFinished`]; the world re-enters or
/// removes the marker. A result that ends the game under [`GameOverRules`] requests the
/// game over screen instead of restoring the source.
fn finish(
    mut commands: Commands,
    mut returns: MessageReader<BattleReturn>,
    session: Option<Res<BattleSession>>,
    world: WorldBattleSource,
    mut scenes: MessageWriter<SceneRequest>,
    mut fades: MessageWriter<FadeMessage>,
    mut clear: MessageWriter<ClearInputEdges>,
    mut music: MessageWriter<AudioCommandMessage>,
    mut fields: MessageWriter<FieldBattleFinished>,
    mut worlds: MessageWriter<WorldBattleFinished>,
    memory: Res<GameMemory>,
    rules: Res<GameOverRules>,
    mut game_overs: MessageWriter<GameOverRequest>,
) {
    let Some(session) = session else {
        returns.clear();
        return;
    };
    let mut finished = false;
    for request in returns.read() {
        if finished || request.session != session.id {
            continue;
        }
        let result = memory.memory.last_battle_result();
        let expired = rules.countdown
            && !matches!(result, BattleResult::Escape)
            && CountdownTimer::from_memory(&memory.memory).total_seconds() == 0;
        let game_over = matches!(session.duration, BattleDuration::UntilResult)
            && ((rules.defeat && matches!(result, BattleResult::Defeat)) || expired);
        // The old world cameras stay off after the pop. A world that re-enters
        // shows only its new cameras behind the covered entry fade; a world
        // that keeps its session removes the marker.
        let world_answer = !game_over
            && session.source == Scene::World
            && matches!(session.duration, BattleDuration::UntilResult)
            && world.in_session();
        if world_answer {
            commands.insert_resource(SceneReentry(Scene::World));
        }
        // The pop precedes the game over request, so the director applies it first.
        scenes.write(SceneRequest::Pop);
        if game_over {
            // The game over screen releases the suspended source instead.
            game_overs.write(GameOverRequest);
        } else if session.source == Scene::Field {
            fades.write(FadeMessage {
                layer: FadeLayer::FieldOverlay,
                owner: FadeOwner::FieldLoad,
                request: FadeRequestMessage::FieldLoadFadeIn {
                    duration: FrameDuration(FIELD_RETURN_FADE_IN_FRAMES),
                },
            });
            music.write(AudioCommandMessage::EndBattleMusic);
            // Battle wrote its result to game memory before the result completed,
            // so the waiting script reads the new result when it resumes.
            if matches!(session.duration, BattleDuration::UntilResult) {
                fields.write(FieldBattleFinished);
            }
        } else if world.in_session() && matches!(session.duration, BattleDuration::UntilResult) {
            worlds.write(WorldBattleFinished {
                returned: true,
                escaped: matches!(memory.memory.last_battle_result(), BattleResult::Escape),
            });
        }
        clear.write(ClearInputEdges);
        commands.remove_resource::<BattleSession>();
        finished = true;
        info!(
            "Returned from battle session {} with {:?}",
            session.id.value,
            memory.memory.last_battle_result()
        );
    }
}

/// Registers source readiness, request acceptance and restoration in Last.
pub(crate) fn configure(app: &mut App) {
    app.init_resource::<GameOverRules>()
        .add_systems(
            Last,
            (
                #[cfg(feature = "dev-tools")]
                publish_viewer_readiness,
                #[cfg(feature = "dev-tools")]
                request_preview,
                request_startup_encounter,
                forward_encounters,
            )
                .chain()
                .in_set(BattleLifecycleSystems::Request),
        )
        .add_systems(
            Last,
            (accept, ApplyDeferred)
                .chain()
                .in_set(BattleLifecycleSystems::Accept),
        )
        .add_systems(
            Last,
            (release_failed_encounters, finish, ApplyDeferred)
                .chain()
                .in_set(BattleLifecycleSystems::Finish),
        )
        .add_systems(
            FixedUpdate,
            tick_countdown
                .run_if(in_state(AppState::Running))
                .run_if(not(field_running)),
        )
        .add_systems(
            Update,
            select_sound_bank
                .run_if(state_changed::<SceneStack>)
                .before(AudioUpdateSystems),
        );
}

/// Advances the shared countdown in FixedUpdate while the field does not run.
///
/// The countdown runs in every module, menus included; the field VM advances
/// it only while the field runs, so this system covers the menus, the swirl
/// and the battle at the same 30 Hz rate. It stops while [`GameClockHold`]
/// reports a paused battle.
fn tick_countdown(hold: Res<GameClockHold>, mut memory: ResMut<GameMemory>) {
    if hold.battle_paused {
        return;
    }
    let mut timer = CountdownTimer::from_memory(&memory.memory);
    if timer.total_seconds() == 0 && timer.latch_frames == 0 {
        return;
    }
    timer.tick();
    timer.write_to_memory(&mut memory.memory);
}

/// Selects the battle or menu sound bank while that scene is active.
///
/// Runs in [`Update`] when the scene stack changes, before the audio systems,
/// so sound stops of the same frame address the new bank. The field sounds
/// pause while the battle or menu bank is active and resume when the field
/// bank returns.
fn select_sound_bank(
    stack: Res<State<SceneStack>>,
    mut selections: MessageWriter<SelectSoundBank>,
) {
    selections.write(SelectSoundBank {
        bank: match stack.active {
            Scene::Battle => SoundBank::Battle,
            Scene::Menu => SoundBank::Menu,
            _ => SoundBank::Field,
        },
    });
}

/// Publishes whether startup field preparation permits viewer asset loading.
#[cfg(feature = "dev-tools")]
fn publish_viewer_readiness(
    field: FieldBattleSource,
    scene: Res<State<Scene>>,
    mut ready: ResMut<BattleViewerReady>,
) {
    ready.ready = field.ready() && *scene.get() == Scene::Field;
}
