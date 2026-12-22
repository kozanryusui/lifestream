//! Holds the requested actions and runs them when their moment comes.
//!
//! | Action | Runs in |
//! | --- | --- |
//! | `trap` | The randomizer plugin springs it, see [`ExternalTraps`] |
//! | `heal_party`, `fill_limit` | Field, world map, menus and minigames; in a battle while the combat runs |
//! | `give_gil`, `give_item`, `give_materia`, `rename_character` | Field and world map, where no battle or menu holds a copy of the memory |
//! | `show_message`, `play_sound` | Every scene of a game |
//!
//! A waiting action does not hold the others up. A load, a new game or the
//! title screen expires the waiting actions. While the player allows no
//! actions, the queue stands still. The actions of a client that
//! disconnects are dropped, because nobody could learn their result.
//!
//! No action touches the save extension, so a game without the randomizer
//! stays a plain save.

use crate::server::{ClientId, Request, Server};
use crate::{snapshot, text, StreamApi};

use lifestream_api_protocol::action::{
    self, Action, MAX_ITEM_COUNT, MAX_MESSAGE_LENGTH, MAX_NAME_LENGTH, MAX_VIEWER_LENGTH,
};
use lifestream_api_protocol::message::{ActionStatus, EntryKind, GameMessage, ListEntry, ListName};
use lifestream_api_protocol::state::{Character, QueuedAction};
use lifestream_app::game::save::encode_text;
use lifestream_app::game::GameMemory;
use lifestream_app::preferences::{Preferences, StreamApiAccess};
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::{Scene, SceneStack};
use lifestream_battle::checks::BattleStatusRequest;
use lifestream_battle::view::BattleView;
use lifestream_formats::{decode_packed_materia, CharacterId, ItemId, MateriaCategory, MateriaId};
use lifestream_localization::Localization;
use lifestream_media::audio::{SoundVoice, VoiceMode, VoiceSlot};
use lifestream_randomizer::{Announcement, ExternalTrap, ExternalTraps, RandomizerDefinition};
use lifestream_randomizer_logic::definition::{Category, Definition, Effect, Trap};
use lifestream_state::catalog::{ItemDefinition, ItemKind, MateriaDefinition};
use lifestream_state::rules::derived::rebuild_character;
use lifestream_state::{catalog, ConditionChange, FF7Memory};
use lifestream_types::SoundPan;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use log::info;
use std::ops::RangeInclusive;

/// Largest number of waiting actions of all clients.
const MAX_WAITING: usize = 32;

/// Sound ids that `play_sound` accepts.
const SOUNDS: RangeInclusive<u16> = 1..=750;

/// Holds a requested action until it runs.
#[derive(Debug)]
struct Waiting {
    /// Number of the request; the randomizer plugin returns it for traps.
    serial: u64,
    /// Client that asked.
    client: ClientId,
    /// Id that the client gave.
    id: String,
    /// Viewer who triggered the action.
    viewer: Option<String>,
    /// Action to run.
    action: Action,
}

/// Holds the waiting actions of all clients.
#[derive(Resource, Debug, Default)]
pub(crate) struct ActionQueue {
    /// Actions in arrival order.
    waiting: Vec<Waiting>,
    /// Number of the next request.
    next: u64,
    /// [`GameMemory::replacements`] of the game that the actions belong to.
    replacements: u32,
}

impl ActionQueue {
    /// Returns the waiting actions for the topic `effects`.
    pub(crate) fn list(&self) -> Vec<QueuedAction> {
        self.waiting
            .iter()
            .map(|waiting| QueuedAction {
                action: waiting.action.name(),
                viewer: waiting.viewer.clone(),
            })
            .collect()
    }
}

/// Holds what the check of a request reads.
struct Rules<'a> {
    /// Whether the player allows actions.
    allowed: bool,
    /// Whether a game runs.
    runs: bool,
    /// Game memory; absent until the game data loads.
    memory: Option<&'a FF7Memory>,
    /// Item catalog; absent until the game data loads.
    catalog: Option<&'a catalog::ItemCatalog>,
    /// Randomizer definition; absent when it did not load.
    definition: Option<&'a Definition>,
    /// Active language, for names.
    localization: &'a Localization,
}

impl Rules<'_> {
    /// Checks an action; returns why the game does not run it.
    fn check(&self, action: &Action, viewer: Option<&str>) -> Result<(), String> {
        if !self.allowed {
            return Err("the player does not allow actions".to_string());
        }
        let (true, Some(memory), Some(catalog)) = (self.runs, self.memory, self.catalog) else {
            return Err("no game runs".to_string());
        };
        if let Some(viewer) = viewer {
            check_text(viewer, MAX_VIEWER_LENGTH).map_err(|reason| format!("viewer: {reason}"))?;
        }
        match action {
            Action::Trap { .. } | Action::HealParty | Action::FillLimit => Ok(()),
            Action::GiveGil { amount: 0 } => Err("the amount is 0".to_string()),
            Action::GiveGil { .. } => Ok(()),
            Action::GiveItem { item, count } => {
                if !(1..=MAX_ITEM_COUNT).contains(count) {
                    return Err(format!("the count is not from 1 to {MAX_ITEM_COUNT}"));
                }
                if named_item(catalog, *item).is_none() {
                    return Err(format!("item {item} does not exist"));
                }
                self.check_item(*item)
            }
            Action::GiveMateria { materia } => {
                if named_materia(catalog, *materia).is_none() {
                    return Err(format!("materia {materia} does not exist"));
                }
                self.check_materia(*materia)
            }
            Action::RenameCharacter {
                character,
                new_name,
            } => {
                let known = character_id(character)
                    .is_some_and(|character| memory.is_character_available(&character));
                if !known {
                    return Err("the character is not with the party".to_string());
                }
                encode_name(self.localization, new_name).map(|_| ())
            }
            Action::ShowMessage { text } => check_text(text, MAX_MESSAGE_LENGTH),
            Action::PlaySound { sound } if SOUNDS.contains(sound) => Ok(()),
            Action::PlaySound { sound } => Err(format!("sound {sound} does not exist")),
        }
    }

    /// Refuses a progression item.
    fn check_item(&self, item: u16) -> Result<(), String> {
        self.check_progression(|effect| match effect {
            Effect::Item(id) => *id == item,
            Effect::ItemPack(pack) => pack.item == item,
            _ => false,
        })
    }

    /// Refuses a progression materia.
    fn check_materia(&self, materia: u8) -> Result<(), String> {
        self.check_progression(|effect| matches!(effect, Effect::Materia(id) if *id == materia))
    }

    /// Returns the entries of a list; `None` until the game data loads.
    ///
    /// The list does not need a running game, so a client can prepare its
    /// settings at the title screen.
    fn list(&self, list: ListName) -> Option<Vec<ListEntry>> {
        let catalog = self.catalog?;
        let language = &self.localization.language;
        Some(match list {
            ListName::Items => (0..=u16::MAX)
                .map_while(|id| ItemId::new(id).map(|_| id))
                .filter_map(|id| {
                    let item = named_item(catalog, id)?;
                    Some(ListEntry {
                        id,
                        name: text::plain(language, &item.name),
                        kind: match item.kind {
                            ItemKind::Item(_) => EntryKind::Item,
                            ItemKind::Weapon(_) => EntryKind::Weapon,
                            ItemKind::Armor(_) => EntryKind::Armor,
                            ItemKind::Accessory(_) => EntryKind::Accessory,
                        },
                        allowed: self.check_item(id).is_ok(),
                    })
                })
                .collect(),
            ListName::Materia => (0..=u8::MAX)
                .map_while(|id| MateriaId::new(id).map(|_| id))
                .filter_map(|id| {
                    let materia = named_materia(catalog, id)?;
                    Some(ListEntry {
                        id: u16::from(id),
                        name: text::plain(language, &materia.name),
                        kind: match materia.category {
                            MateriaCategory::Magic => EntryKind::Magic,
                            MateriaCategory::Support => EntryKind::Support,
                            MateriaCategory::Command => EntryKind::Command,
                            MateriaCategory::Independent => EntryKind::Independent,
                            MateriaCategory::Summon => EntryKind::Summon,
                        },
                        allowed: self.check_materia(id).is_ok(),
                    })
                })
                .collect(),
        })
    }

    /// Refuses the items whose effect `matches` and that open locations of
    /// the randomizer; normal games follow the same list.
    ///
    /// Without a definition no item passes, because its rules are unknown.
    fn check_progression(&self, matches: impl Fn(&Effect) -> bool) -> Result<(), String> {
        let definition = self
            .definition
            .ok_or_else(|| "the randomizer item list is not available".to_string())?;
        if is_progression(definition, matches) {
            return Err("the item is a progression item".to_string());
        }
        Ok(())
    }
}

/// Returns an item of the game data; `None` for the unused ids without a name.
fn named_item(catalog: &catalog::ItemCatalog, id: u16) -> Option<&ItemDefinition> {
    catalog
        .item(&ItemId::new(id)?)
        .filter(|item| !item.name.is_empty())
}

/// Returns a materia of the game data; `None` for the unused ids without a name.
fn named_materia(catalog: &catalog::ItemCatalog, id: u8) -> Option<&MateriaDefinition> {
    catalog
        .materia(&MateriaId::new(id)?)
        .filter(|materia| !materia.name.is_empty())
}

/// Returns whether a progression item of the definition has a matching effect.
fn is_progression(definition: &Definition, matches: impl Fn(&Effect) -> bool) -> bool {
    definition
        .items
        .iter()
        .any(|item| item.categories.contains(&Category::Progression) && matches(&item.effect))
}

/// Checks a text that the game shows.
fn check_text(text: &str, limit: usize) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("the text is empty".to_string());
    }
    if text.chars().count() > limit {
        return Err(format!("the text has more than {limit} characters"));
    }
    if text.chars().any(char::is_control) {
        return Err("the text has control characters".to_string());
    }
    Ok(())
}

/// Encodes a character name with the limits of the naming screen.
///
/// The name has 1 to 9 letters of the game font. The result has the 12 bytes
/// of a saved name, padded with the terminator `0xFF`.
fn encode_name(localization: &Localization, name: &str) -> Result<[u8; 12], String> {
    let name = name.trim();
    check_text(name, MAX_NAME_LENGTH)?;
    let encoded = encode_text(localization, name);
    // A letter that the font lacks encodes as another one, and a Japanese
    // letter can take two bytes.
    if text::saved(&localization.language, &encoded) != name {
        return Err("the game font lacks a letter of the name".to_string());
    }
    if encoded.len() > MAX_NAME_LENGTH {
        return Err("the name is too long".to_string());
    }
    let mut bytes = [0xFF; 12];
    for (target, byte) in bytes.iter_mut().zip(encoded) {
        *target = byte;
    }
    Ok(bytes)
}

/// Returns the character record id of a character.
///
/// The Young Cloud of the flashback shares his record with other uses, so
/// actions do not change him.
fn character_id(character: &Character) -> Option<CharacterId> {
    Some(match character {
        Character::Cloud => CharacterId::Cloud,
        Character::Barret => CharacterId::Barret,
        Character::Tifa => CharacterId::Tifa,
        Character::Aerith => CharacterId::Aeris,
        Character::RedXiii => CharacterId::RedXIII,
        Character::Yuffie => CharacterId::Yuffie,
        Character::CaitSith => CharacterId::CaitSith,
        Character::Vincent => CharacterId::Vincent,
        Character::Cid => CharacterId::Cid,
        Character::Sephiroth => CharacterId::Sephiroth,
        Character::YoungCloud => return None,
    })
}

/// Returns the trap of the randomizer.
fn trap(trap: &action::Trap) -> Trap {
    match trap {
        action::Trap::Sound => Trap::Sound,
        action::Trap::Depression => Trap::Depression,
        action::Trap::Aggression => Trap::Aggression,
        action::Trap::Damage => Trap::Damage,
        action::Trap::LimitReset => Trap::LimitReset,
        action::Trap::Frog => Trap::Frog,
        action::Trap::Mini => Trap::Mini,
        action::Trap::Poison => Trap::Poison,
        action::Trap::Slow => Trap::Slow,
        action::Trap::Confusion => Trap::Confusion,
        action::Trap::GilTax => Trap::GilTax,
        action::Trap::ApDrain => Trap::ApDrain,
        action::Trap::ReverseControls => Trap::ReverseControls,
        action::Trap::Encounter => Trap::Encounter,
        action::Trap::Tonberry => Trap::Tonberry,
    }
}

/// Holds the parts of the game that actions change.
#[derive(SystemParam)]
pub(crate) struct Game<'w, 's> {
    commands: Commands<'w, 's>,
    stack: Res<'w, State<SceneStack>>,
    battle: BattleView<'w, 's>,
    memory: Option<ResMut<'w, GameMemory>>,
    catalog: Option<Res<'w, ItemCatalog>>,
    definition: Option<Res<'w, RandomizerDefinition>>,
    localization: Res<'w, Localization>,
    traps: ResMut<'w, ExternalTraps>,
    battle_requests: MessageWriter<'w, BattleStatusRequest>,
    announcements: MessageWriter<'w, Announcement>,
}

impl Game<'_, '_> {
    /// Returns what the check of a request reads.
    fn rules(&self, allowed: bool) -> Rules<'_> {
        Rules {
            allowed,
            runs: accepts_actions(&self.stack.get().active),
            memory: self.memory.as_ref().map(|memory| &memory.memory),
            catalog: self.catalog.as_ref().map(|catalog| &catalog.0),
            definition: self.definition.as_ref().map(|definition| &*definition.0),
            localization: &self.localization,
        }
    }

    /// Runs an action when its moment came.
    ///
    /// Returns `None` while it must wait, else the text that names it, or
    /// why it cannot run.
    fn run(&mut self, action: &Action) -> Option<Result<String, String>> {
        let scene = &self.stack.get().active;
        let walking = matches!(scene, Scene::Field | Scene::World);
        match action {
            // The randomizer plugin springs the traps.
            Action::Trap { .. } => None,
            Action::HealParty => {
                let change = ConditionChange {
                    restore: true,
                    ..ConditionChange::default()
                };
                self.change_party(change)?;
                Some(Ok("Party heal".to_string()))
            }
            Action::FillLimit => {
                let change = ConditionChange {
                    fill_limit_gauge: true,
                    ..ConditionChange::default()
                };
                self.change_party(change)?;
                Some(Ok("Limit gauge fill".to_string()))
            }
            Action::ShowMessage { text } => Some(Ok(text.clone())),
            Action::PlaySound { sound } => {
                // The voice plays a looping sound once and leaves the sounds
                // of the scene alone.
                self.commands.spawn(SoundVoice {
                    sound: *sound,
                    pan: SoundPan::center(),
                    mode: VoiceMode::Once,
                    slot: VoiceSlot::Preloaded,
                });
                Some(Ok("Sound".to_string()))
            }
            Action::GiveGil { .. }
            | Action::GiveItem { .. }
            | Action::GiveMateria { .. }
            | Action::RenameCharacter { .. } => walking.then(|| self.change_memory(action)),
        }
    }

    /// Changes the condition of the party; returns `None` while it must wait.
    fn change_party(&mut self, change: ConditionChange) -> Option<()> {
        match self.stack.get().active {
            Scene::Battle if self.battle.in_combat() => {
                self.battle_requests.write(BattleStatusRequest {
                    restore: change.restore,
                    fill_limit_gauge: change.fill_limit_gauge,
                    ..BattleStatusRequest::default()
                });
            }
            Scene::Field | Scene::World | Scene::Menu | Scene::Minigame(_) => {
                let memory = &mut self.memory.as_mut()?.memory;
                let catalog = &self.catalog.as_ref()?.0;
                for character in memory.party_members() {
                    // The stored maxima must follow the equipment.
                    rebuild_character(memory, catalog, &character);
                    memory.change_character_condition(&character, &change);
                }
            }
            _ => return None,
        }
        Some(())
    }

    /// Runs an action that changes the memory in the field or on the world map.
    fn change_memory(&mut self, action: &Action) -> Result<String, String> {
        let missing = || "no game runs".to_string();
        let language = &self.localization.language;
        let memory = &mut self.memory.as_mut().ok_or_else(missing)?.memory;
        let catalog = &self.catalog.as_ref().ok_or_else(missing)?.0;
        match action {
            Action::GiveGil { amount } => {
                memory.add_gil(*amount);
                Ok(format!("{amount} gil"))
            }
            Action::GiveItem { item, count } => {
                let id = ItemId::new(*item).ok_or_else(missing)?;
                let name = &catalog.item(&id).ok_or_else(missing)?.name;
                if !memory.try_add_item_stack(&id, *count) {
                    return Err("the inventory has no room for the items".to_string());
                }
                let name = text::plain(language, name);
                Ok(if *count > 1 {
                    format!("{count} {name}")
                } else {
                    name
                })
            }
            Action::GiveMateria { materia } => {
                let id = MateriaId::new(*materia).ok_or_else(missing)?;
                let name = &catalog.materia(&id).ok_or_else(missing)?.name;
                // The packed value of a materia without AP is its id.
                let instance = decode_packed_materia(u32::from(*materia))
                    .ok()
                    .flatten()
                    .ok_or_else(missing)?;
                if !memory.add_materia(instance) {
                    return Err("the materia stock is full".to_string());
                }
                Ok(text::plain(language, name))
            }
            Action::RenameCharacter {
                character,
                new_name,
            } => {
                let character = character_id(character).ok_or_else(missing)?;
                let name = encode_name(&self.localization, new_name)?;
                memory.set_character_name(&character, name);
                // Dialogs of the flashback read Cloud's name from the record
                // that Cait Sith gets when he joins.
                if character == CharacterId::Cloud
                    && !memory.is_character_available(&CharacterId::CaitSith)
                {
                    memory.copy_cloud_name_to_name_entry_alias();
                }
                Ok(format!("The name {}", new_name.trim()))
            }
            Action::Trap { .. }
            | Action::HealParty
            | Action::FillLimit
            | Action::ShowMessage { .. }
            | Action::PlaySound { .. } => Err(missing()),
        }
    }

    /// Returns the display name of a trap.
    fn trap_name(&self, wanted: &action::Trap) -> String {
        let wanted = trap(wanted);
        self.definition
            .as_ref()
            .and_then(|definition| {
                definition
                    .0
                    .items
                    .iter()
                    .find(|item| matches!(&item.effect, Effect::Trap(trap) if *trap == wanted))
            })
            .map_or_else(|| "Trap".to_string(), |item| item.name.clone())
    }
}

/// Returns whether actions can run or wait in a scene.
pub(crate) fn accepts_actions(scene: &Scene) -> bool {
    snapshot::game_runs(scene) && !matches!(scene, Scene::GameOver | Scene::Credits)
}

/// Returns the line that the screen shows for an action that ran; `None` for
/// an action without a viewer that shows itself.
fn announcement(action: &Action, name: &str, viewer: Option<&str>) -> Option<String> {
    match (action, viewer) {
        (Action::ShowMessage { .. }, Some(viewer)) => Some(format!("{viewer}: {name}")),
        (Action::ShowMessage { .. }, None) => Some(name.to_string()),
        (_, Some(viewer)) => Some(format!("{name} from {viewer}")),
        (_, None) => None,
    }
}

/// Reports the progress of an action to its client.
fn answer(server: &mut Server, waiting: &Waiting, status: ActionStatus, reason: Option<String>) {
    info!(
        "Stream API action {:?} {:?} is {status:?}{}",
        waiting.id,
        waiting.action.name(),
        reason
            .as_ref()
            .map_or(String::new(), |reason| format!(": {reason}"))
    );
    server.send(
        waiting.client,
        &GameMessage::ActionStatus {
            id: waiting.id.clone(),
            status,
            reason,
        },
    );
}

/// Queues new requests, answers list requests, runs the actions whose moment came and passes the
/// waiting traps to the randomizer plugin.
///
/// Runs before the plugin springs traps, so a trap that waited for another
/// game never reaches the loaded one.
pub(crate) fn run_actions(
    mut api: ResMut<StreamApi>,
    mut queue: ResMut<ActionQueue>,
    preferences: Res<Preferences>,
    mut game: Game,
) {
    let requests = std::mem::take(&mut api.requests);
    let sprung = std::mem::take(&mut game.traps.sprung);
    let Some((server, _)) = &mut api.server else {
        // The clients are gone with the server.
        queue.waiting.clear();
        if !game.traps.waiting.is_empty() {
            game.traps.waiting.clear();
        }
        return;
    };
    let queue = &mut *queue;
    let allowed = preferences.stream_api.access == StreamApiAccess::Actions;

    // A trap that sprang is over, whatever happens to the queue.
    for serial in sprung {
        let Some(position) = queue
            .waiting
            .iter()
            .position(|waiting| waiting.serial == serial)
        else {
            continue;
        };
        let waiting = queue.waiting.remove(position);
        if let Action::Trap { trap } = &waiting.action {
            let name = game.trap_name(trap);
            let line = announcement(&waiting.action, &name, waiting.viewer.as_deref());
            game.announcements
                .write_batch(line.map(|text| Announcement { text }));
        }
        answer(server, &waiting, ActionStatus::Applied, None);
    }

    let replacements = game.memory.as_ref().map_or(0, |memory| memory.replacements);
    if queue.replacements != replacements || !accepts_actions(&game.stack.get().active) {
        queue.replacements = replacements;
        for waiting in queue.waiting.drain(..) {
            answer(server, &waiting, ActionStatus::Expired, None);
        }
    }

    for request in requests {
        match request {
            Request::Action {
                client,
                id,
                viewer,
                action,
            } => {
                let used = queue
                    .waiting
                    .iter()
                    .any(|waiting| waiting.client == client && waiting.id == id);
                if used {
                    let reason = format!("the action id {id:?} still waits");
                    server.send(client, &GameMessage::Error { reason });
                    continue;
                }
                let checked = game
                    .rules(allowed)
                    .check(&action, viewer.as_deref())
                    .and_then(|()| {
                        if queue.waiting.len() < MAX_WAITING {
                            Ok(())
                        } else {
                            Err("too many actions wait".to_string())
                        }
                    });
                let waiting = Waiting {
                    serial: queue.next,
                    client,
                    id,
                    viewer,
                    action,
                };
                queue.next += 1;
                match checked {
                    Ok(()) => {
                        answer(server, &waiting, ActionStatus::Queued, None);
                        queue.waiting.push(waiting);
                    }
                    Err(reason) => {
                        answer(server, &waiting, ActionStatus::Rejected, Some(reason));
                    }
                }
            }
            Request::List { client, list } => {
                let message = match game.rules(allowed).list(list) {
                    Some(entries) => GameMessage::ListEntries { list, entries },
                    None => GameMessage::Error {
                        reason: "the game data is not loaded yet".to_string(),
                    },
                };
                server.send(client, &message);
            }
            Request::Cancel { client, id } => {
                let position = queue
                    .waiting
                    .iter()
                    .position(|waiting| waiting.client == client && waiting.id == id);
                match position {
                    Some(position) => {
                        let waiting = queue.waiting.remove(position);
                        answer(server, &waiting, ActionStatus::Cancelled, None);
                    }
                    None => {
                        let reason = format!("no action {id:?} waits");
                        server.send(client, &GameMessage::Error { reason });
                    }
                }
            }
        }
    }
    queue
        .waiting
        .retain(|waiting| server.is_connected(waiting.client));

    if allowed {
        queue.waiting.retain(|waiting| {
            let Some(result) = game.run(&waiting.action) else {
                return true;
            };
            match result {
                Ok(name) => {
                    let line = announcement(&waiting.action, &name, waiting.viewer.as_deref());
                    game.announcements
                        .write_batch(line.map(|text| Announcement { text }));
                    answer(server, waiting, ActionStatus::Applied, None);
                }
                Err(reason) => answer(server, waiting, ActionStatus::Rejected, Some(reason)),
            }
            false
        });
    }

    let traps: Vec<ExternalTrap> = queue
        .waiting
        .iter()
        .filter(|_| allowed)
        .filter_map(|waiting| match &waiting.action {
            Action::Trap { trap: wanted } => Some(ExternalTrap {
                id: waiting.serial,
                trap: trap(wanted),
            }),
            _ => None,
        })
        .collect();
    if game.traps.waiting != traps {
        game.traps.waiting = traps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::tests::{connect, greeting, receive};

    use anyhow::Result;
    use bevy::ecs::system::RunSystemOnce;
    use lifestream_app::preferences::StreamApiPreferences;

    #[test]
    fn progression_items_are_refused() -> Result<()> {
        let definition = Definition::load()?;
        let mut progression = 0;
        for item in &definition.items {
            if !item.categories.contains(&Category::Progression) {
                continue;
            }
            if let Effect::Item(id) = &item.effect {
                progression += 1;
                assert!(is_progression(
                    &definition,
                    |effect| matches!(effect, Effect::Item(other) if other == id)
                ));
            }
        }
        assert!(progression > 0);
        // Item 0 is the Potion.
        assert!(!is_progression(&definition, |effect| matches!(
            effect,
            Effect::Item(0)
        )));
        Ok(())
    }

    #[test]
    fn names_follow_the_naming_screen() {
        let localization = Localization::default();
        // The font codes of letters are 0x20 below ASCII.
        assert_eq!(
            encode_name(&localization, " Bob ").map(|name| name[..4].to_vec()),
            Ok(vec![0x22, 0x4F, 0x42, 0xFF])
        );
        assert!(encode_name(&localization, "Sephiroth").is_ok());
        for name in ["", "  ", "TenLetters", "\n", "名前", "😀"] {
            assert!(encode_name(&localization, name).is_err(), "{name:?}");
        }
    }

    /// Makes a scene the active one.
    fn enter(world: &mut World, active: Scene) {
        world.insert_resource(State::new(SceneStack {
            active,
            suspended: Vec::new(),
        }));
    }

    /// Returns a world in the field with a connected client.
    fn world(api: StreamApi) -> World {
        let mut world = World::new();
        world.insert_resource(api);
        world.init_resource::<ActionQueue>();
        world.init_resource::<ExternalTraps>();
        world.init_resource::<Localization>();
        world.init_resource::<Messages<BattleStatusRequest>>();
        world.init_resource::<Messages<Announcement>>();
        enter(&mut world, Scene::Field);
        world.insert_resource(Preferences {
            stream_api: StreamApiPreferences {
                access: StreamApiAccess::Actions,
                port: 0,
            },
            ..Preferences::default()
        });
        world
    }

    #[test]
    fn traps_wait_and_expire_with_the_game() -> Result<()> {
        let (server, mut socket) = connect(&greeting().token)?;
        receive(&mut socket)?;
        let client = anyhow::Context::context(server.first_client(), "no client")?;
        let mut world = world(StreamApi {
            server: Some((server, String::new())),
            ..StreamApi::default()
        });
        for (serial, id) in [(0, "first"), (1, "second")] {
            world.resource_mut::<ActionQueue>().waiting.push(Waiting {
                serial,
                client,
                id: id.to_string(),
                viewer: Some("Alice".to_string()),
                action: Action::Trap {
                    trap: action::Trap::Frog,
                },
            });
        }
        let run = |world: &mut World| {
            world
                .run_system_once(run_actions)
                .map_err(|error| anyhow::anyhow!("{error}"))
        };
        run(&mut world)?;
        assert_eq!(world.resource::<ExternalTraps>().waiting.len(), 2);

        // The player turns actions off: the traps stay in the queue only.
        world.resource_mut::<Preferences>().stream_api.access = StreamApiAccess::ReadOnly;
        run(&mut world)?;
        assert!(world.resource::<ExternalTraps>().waiting.is_empty());
        assert_eq!(world.resource::<ActionQueue>().waiting.len(), 2);

        // The first trap springs; the title screen then expires the second one.
        world.resource_mut::<ExternalTraps>().sprung.push(0);
        enter(&mut world, Scene::Title);
        run(&mut world)?;
        assert!(world.resource::<ActionQueue>().waiting.is_empty());
        for (expected, wanted) in [
            ("first", ActionStatus::Applied),
            ("second", ActionStatus::Expired),
        ] {
            assert_eq!(
                receive(&mut socket)?,
                GameMessage::ActionStatus {
                    id: expected.to_string(),
                    status: wanted,
                    reason: None,
                }
            );
        }
        Ok(())
    }
}
