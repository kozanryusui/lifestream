//! Reports events to the clients that want them.
//!
//! The randomizer plugin and the battle report some events as messages. The
//! others are differences between two frames: [`EventState`] holds the
//! values of the last frame. It starts anew when no client wants events and
//! after a load or a new game, so old changes are not reported.

use crate::{snapshot, text, StreamApi};

use lifestream_api_protocol::event::Event;
use lifestream_app::game::GameMemory;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::checks::BattleWon;
use lifestream_battle::view::BattleView;
use lifestream_formats::{CharacterId, StatusEffect};
use lifestream_localization::Localization;
use lifestream_randomizer::{BossDefeated, GoalReached, ItemReceived, LocationChecked};
use lifestream_state::FF7Memory;
use lifestream_vfs::Language;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

/// Counts the game over screens since the program started.
#[derive(Resource, Debug, Default)]
pub(crate) struct GameOvers(pub u32);

/// Counts a game over screen.
pub(crate) fn count_game_over(mut count: ResMut<GameOvers>) {
    count.0 = count.0.saturating_add(1);
}

/// Holds the battle that [`report_events`] follows.
struct BattleProgress {
    /// Last formation of the battle.
    formation: u16,
    /// Whether the party won.
    won: bool,
    /// Dead party members.
    dead: Vec<CharacterId>,
    /// Used limits of the party members.
    limits: Vec<(CharacterId, u16)>,
}

/// Holds the values of the last frame.
#[derive(Default)]
pub(crate) struct EventState {
    /// Memory replacement count; `None` before the first frame.
    replacements: Option<u32>,
    /// Game over count.
    game_overs: u32,
    /// Levels of the available characters.
    levels: Vec<(CharacterId, u8)>,
    /// Running battle.
    battle: Option<BattleProgress>,
}

/// Holds the messages that become events.
#[derive(SystemParam)]
pub(crate) struct Reports<'w, 's> {
    won: MessageReader<'w, 's, BattleWon>,
    received: MessageReader<'w, 's, ItemReceived>,
    checked: MessageReader<'w, 's, LocationChecked>,
    bosses: MessageReader<'w, 's, BossDefeated>,
    goals: MessageReader<'w, 's, GoalReached>,
}

impl Reports<'_, '_> {
    /// Drops the waiting messages.
    fn clear(&mut self) {
        self.won.clear();
        self.received.clear();
        self.checked.clear();
        self.bosses.clear();
        self.goals.clear();
    }

    /// Returns the events of the randomizer messages.
    fn events(&mut self) -> Vec<Event> {
        let received = self.received.read().map(|report| Event::ItemReceived {
            item: report.name.clone(),
            sender: report.sender.clone(),
        });
        let checked = self.checked.read().map(|report| Event::LocationChecked {
            location: report.location.clone(),
            item: report.item.clone(),
        });
        let bosses = self.bosses.read().map(|report| Event::BossDefeated {
            location: report.location.clone(),
        });
        let goals = self.goals.read().map(|_| Event::GoalReached);
        received.chain(checked).chain(bosses).chain(goals).collect()
    }
}

/// Returns the levels of the available characters.
fn levels(memory: &FF7Memory) -> Vec<(CharacterId, u8)> {
    memory
        .available_characters()
        .filter_map(|character| Some((character, memory.character_record(&character)?.level)))
        .collect()
}

/// Sends the events of the frame.
///
/// Follows the game also while no client wants events, so a client that
/// connects during a battle gets no event for its past.
pub(crate) fn report_events(
    mut api: ResMut<StreamApi>,
    stack: Res<State<SceneStack>>,
    view: BattleView,
    memory: Option<Res<GameMemory>>,
    localization: Res<Localization>,
    game_overs: Res<GameOvers>,
    mut reports: Reports,
    mut state: Local<EventState>,
) {
    let (Some((server, _)), Some(memory)) = (&mut api.server, memory) else {
        reports.clear();
        *state = EventState::default();
        return;
    };
    let scene = &stack.get().active;
    let language = &localization.language;
    let mut events = Vec::new();

    let current = EventState {
        replacements: Some(memory.replacements),
        game_overs: game_overs.0,
        levels: levels(&memory.memory),
        battle: None,
    };
    if state.replacements != current.replacements {
        if state.replacements.is_some() {
            events.push(Event::GameLoaded);
        }
        *state = current;
    } else {
        // Characters also change their level when they join, outside battles.
        if *scene == Scene::Battle {
            for (character, level) in &current.levels {
                let raised = state
                    .levels
                    .iter()
                    .any(|(known, before)| known == character && before < level);
                if let (true, Some(id)) = (raised, snapshot::character(character)) {
                    events.push(Event::LevelUp {
                        character: id,
                        character_name: character_name(&memory.memory, language, character),
                        level: *level,
                    });
                }
            }
        }
        state.levels = current.levels;
        if state.game_overs != current.game_overs {
            state.game_overs = current.game_overs;
            events.push(Event::GameOver);
        }
    }

    let name = |character: &CharacterId| character_name(&memory.memory, language, character);
    if let Some(formation) = view.formation() {
        let party = view.party();
        let dead: Vec<CharacterId> = party
            .iter()
            .filter(|member| member.condition.statuses.contains(&StatusEffect::Death))
            .map(|member| member.character)
            .collect();
        let limits: Vec<(CharacterId, u16)> = party
            .iter()
            .map(|member| (member.character, member.limits_used))
            .collect();
        match &mut state.battle {
            Some(battle) => {
                for character in dead
                    .iter()
                    .filter(|character| !battle.dead.contains(character))
                {
                    if let Some(id) = snapshot::character(character) {
                        events.push(Event::CharacterDied {
                            character: id,
                            character_name: name(character),
                        });
                    }
                }
                for (character, used) in &limits {
                    let more = battle
                        .limits
                        .iter()
                        .any(|(known, before)| known == character && before < used);
                    if let (true, Some(id)) = (more, snapshot::character(character)) {
                        events.push(Event::LimitUsed {
                            character: id,
                            character_name: name(character),
                        });
                    }
                }
                battle.formation = formation;
                battle.dead = dead;
                battle.limits = limits;
            }
            // The actors exist once the combat runs.
            None if view.in_combat() => {
                events.push(Event::BattleStarted {
                    formation,
                    enemies: view
                        .enemies()
                        .iter()
                        .map(|enemy| text::plain(language, &enemy.name))
                        .collect(),
                });
                state.battle = Some(BattleProgress {
                    formation,
                    won: false,
                    dead,
                    limits,
                });
            }
            None => {}
        }
    }
    for won in reports.won.read() {
        events.push(Event::BattleWon {
            formation: won.formation,
        });
        if let Some(battle) = &mut state.battle {
            battle.won = true;
        }
    }
    if *scene != Scene::Battle && view.formation().is_none() {
        if let Some(battle) = state.battle.take() {
            // A game over has its own event, and a load ends the battle without a result.
            let left = !battle.won
                && matches!(scene, Scene::Field | Scene::World | Scene::Minigame(_))
                && !events.contains(&Event::GameLoaded);
            if left {
                events.push(Event::BattleLeft {
                    formation: battle.formation,
                });
            }
        }
    }
    events.extend(reports.events());
    for event in &events {
        server.report(event);
    }
}

/// Returns the name that the player gave a character.
fn character_name(memory: &FF7Memory, language: &Language, character: &CharacterId) -> String {
    memory
        .character_name(character)
        .map(|name| text::saved(language, &name))
        .unwrap_or_default()
}
