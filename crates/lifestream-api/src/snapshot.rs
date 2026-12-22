//! Builds the values of the topics.
//!
//! Every function reads the game and changes nothing.

use crate::text;

use lifestream_api_protocol::state::{
    AreaProgress, BattleState, Character, Enemy, EnemyStats, Equipment, GameMode, GameState,
    GoalCondition, Materia, OwnedItem, PartyMember, PartyState, PartyStats, RandomizerState, Scene,
    Status,
};
use lifestream_app::scene;
use lifestream_battle::view::{BattleView, EnemyActorView, PartyActorView};
use lifestream_formats::{CharacterId, CharacterRow, StatusEffect};
use lifestream_randomizer::RandomizerProgress;
use lifestream_state::catalog::{EquipmentDefinition, ItemCatalog};
use lifestream_state::character_state::{CharacterState, EquippedMateria};
use lifestream_state::{ActivePartySlot, FF7Memory};
use lifestream_vfs::Language;

/// Active party slots in display order.
const PARTY_SLOTS: [ActivePartySlot; 3] = [
    ActivePartySlot::First,
    ActivePartySlot::Second,
    ActivePartySlot::Third,
];

/// Returns whether a game runs in the scene, so that the memory holds its state.
pub(crate) fn game_runs(scene: &scene::Scene) -> bool {
    !matches!(
        scene,
        scene::Scene::Boot | scene::Scene::Attract | scene::Scene::Title
    )
}

/// Returns the scene kind of the protocol.
fn scene_kind(scene: &scene::Scene) -> Scene {
    match scene {
        scene::Scene::Boot | scene::Scene::Attract | scene::Scene::Title => Scene::Title,
        scene::Scene::Field => Scene::Field,
        scene::Scene::World => Scene::WorldMap,
        scene::Scene::Battle => Scene::Battle,
        scene::Scene::Menu => Scene::Menu,
        scene::Scene::GameOver => Scene::GameOver,
        scene::Scene::Minigame(_) => Scene::Minigame,
        scene::Scene::Credits => Scene::Credits,
    }
}

/// Returns the value of the topic `game`.
pub(crate) fn game(
    memory: &FF7Memory,
    scene: &scene::Scene,
    randomizer: bool,
    actions_enabled: bool,
    language: &Language,
) -> GameState {
    if !game_runs(scene) {
        return GameState::default();
    }
    GameState {
        mode: if randomizer {
            GameMode::Randomizer
        } else {
            GameMode::Normal
        },
        scene: scene_kind(scene),
        location: text::saved(language, memory.current_location_name()),
        play_time_seconds: memory.total_seconds_played(),
        gil: memory.gil(),
        actions_enabled,
    }
}

/// Returns the character of the protocol; `None` for party slots without a character.
pub(crate) fn character(id: &CharacterId) -> Option<Character> {
    Some(match id {
        CharacterId::Cloud => Character::Cloud,
        CharacterId::Barret => Character::Barret,
        CharacterId::Tifa => Character::Tifa,
        CharacterId::Aeris => Character::Aerith,
        CharacterId::RedXIII => Character::RedXiii,
        CharacterId::Yuffie => Character::Yuffie,
        CharacterId::CaitSith => Character::CaitSith,
        CharacterId::Vincent => Character::Vincent,
        CharacterId::Cid => Character::Cid,
        CharacterId::YoungCloud => Character::YoungCloud,
        CharacterId::Sephiroth => Character::Sephiroth,
        CharacterId::Chocobo | CharacterId::None | CharacterId::Blocked => return None,
    })
}

/// Returns the status of the protocol; `None` for [`StatusEffect::None`].
fn status(effect: &StatusEffect) -> Option<Status> {
    Some(match effect {
        StatusEffect::Death => Status::Death,
        StatusEffect::NearDeath => Status::NearDeath,
        StatusEffect::Sleep => Status::Sleep,
        StatusEffect::Poison => Status::Poison,
        StatusEffect::Sadness => Status::Sadness,
        StatusEffect::Fury => Status::Fury,
        StatusEffect::Confusion => Status::Confusion,
        StatusEffect::Silence => Status::Silence,
        StatusEffect::Haste => Status::Haste,
        StatusEffect::Slow => Status::Slow,
        StatusEffect::Stop => Status::Stop,
        StatusEffect::Frog => Status::Frog,
        StatusEffect::Small => Status::Mini,
        StatusEffect::Numb => Status::SlowNumb,
        StatusEffect::Petrify => Status::Petrify,
        StatusEffect::Regenerate => Status::Regen,
        StatusEffect::Barrier => Status::Barrier,
        StatusEffect::MagicBarrier => Status::MagicBarrier,
        StatusEffect::Reflect => Status::Reflect,
        StatusEffect::Dual => Status::Dual,
        StatusEffect::Shield => Status::Shield,
        StatusEffect::DeathSentence => Status::DeathSentence,
        StatusEffect::Manipulate => Status::Manipulated,
        StatusEffect::Berserk => Status::Berserk,
        StatusEffect::Peerless => Status::Peerless,
        StatusEffect::Paralysis => Status::Paralysis,
        StatusEffect::Darkness => Status::Darkness,
        StatusEffect::DualDrain => Status::DualDrain,
        StatusEffect::DeathForce => Status::DeathForce,
        StatusEffect::Resist => Status::Resist,
        StatusEffect::LuckyGirl => Status::LuckyGirl,
        StatusEffect::Imprisoned => Status::Imprisoned,
        StatusEffect::None => return None,
    })
}

/// Returns a limit gauge fill in percent; only a full gauge of 255 units gives 100.
fn limit_percent(units: u8) -> u8 {
    // At most 255 * 100 / 255 = 100, so the value fits.
    u8::try_from(u16::from(units) * 100 / 255).unwrap_or(100)
}

/// Returns the value of the topic `party`.
///
/// `fighters` holds the party members of the running battle. Their HP, MP,
/// statuses and limit gauge replace the saved ones, which change only when
/// the battle ends.
pub(crate) fn party(
    memory: &FF7Memory,
    catalog: &ItemCatalog,
    fighters: &[PartyActorView],
    language: &Language,
) -> PartyState {
    let members = PARTY_SLOTS
        .iter()
        .filter_map(|slot| {
            // Empty slots have no record.
            let state = CharacterState::party(memory, catalog, slot).ok()?;
            let mut member = member(slot, &state, catalog, language)?;
            let fighter = fighters
                .iter()
                .find(|fighter| fighter.character == state.identity);
            if let Some(fighter) = fighter {
                let condition = &fighter.condition;
                member.hp = condition.hp;
                member.hp_max = condition.hp_max;
                member.mp = condition.mp;
                member.mp_max = condition.mp_max;
                member.statuses = condition.statuses.iter().filter_map(status).collect();
                member.limit_percent = limit_percent(fighter.limit_gauge);
            }
            Some(member)
        })
        .collect();
    PartyState { members }
}

/// Returns a party member; `None` when the slot holds no playable character.
fn member(
    slot: &ActivePartySlot,
    state: &CharacterState,
    catalog: &ItemCatalog,
    language: &Language,
) -> Option<PartyMember> {
    let mut statuses: Vec<Status> = StatusEffect::ALL
        .iter()
        .filter(|effect| state.status_effects.contains(effect))
        .filter_map(status)
        .collect();
    // The save keeps no Death; a character with 0 HP is dead.
    if state.hp_current == 0 && !statuses.contains(&Status::Death) {
        statuses.insert(0, Status::Death);
    }
    let stats = &state.stats;
    Some(PartyMember {
        slot: u8::try_from(slot.index()).ok()?,
        character: character(&state.identity)?,
        name: text::plain(language, &state.name),
        level: state.level,
        experience: state.exp_current,
        experience_to_next: state.exp_to_next,
        hp: u32::from(state.hp_current),
        hp_max: u32::from(state.hp_max),
        mp: state.mp_current,
        mp_max: state.mp_max,
        limit_percent: limit_percent(state.limit_bar_status),
        limit_level: state.limit_level,
        back_row: state.row == CharacterRow::Back,
        statuses,
        stats: PartyStats {
            strength: stats.strength,
            dexterity: stats.dexterity,
            vitality: stats.vitality,
            magic: stats.magic,
            spirit: stats.spirit,
            luck: stats.luck,
            attack: stats.attack,
            attack_percent: stats.attack_percent,
            defense: stats.defense,
            defense_percent: stats.defense_percent,
            magic_attack: stats.magic_attack,
            magic_defense: stats.magic_defense,
            magic_defense_percent: stats.magic_defense_percent,
        },
        weapon: equipment(&state.weapon, &state.materia_weapon, catalog, language),
        armor: equipment(&state.armor, &state.materia_armor, catalog, language),
        accessory: state
            .accessory
            .as_ref()
            .map(|accessory| text::plain(language, &accessory.name)),
    })
}

/// Returns a weapon or armor with its materia.
fn equipment(
    definition: &EquipmentDefinition,
    slots: &[Option<EquippedMateria>; 8],
    catalog: &ItemCatalog,
    language: &Language,
) -> Equipment {
    let materia = (0..)
        .zip(slots)
        .filter_map(|(slot, equipped)| {
            let equipped = equipped.as_ref()?;
            let id = equipped.instance.id();
            let definition = catalog.materia(id)?;
            Some(Materia {
                slot,
                id: id.raw(),
                name: text::plain(language, &definition.name),
                level: u8::try_from(equipped.level).ok()?,
                level_max: u8::try_from(definition.maximum_level()).ok()?,
            })
        })
        .collect();
    Equipment {
        name: text::plain(language, &definition.name),
        materia,
    }
}

/// Returns the value of the topic `battle`.
pub(crate) fn battle(view: &BattleView, language: &Language) -> BattleState {
    let Some(formation) = view.formation() else {
        return BattleState::default();
    };
    BattleState {
        active: true,
        formation: Some(formation),
        enemies: view
            .enemies()
            .iter()
            .map(|enemy| self::enemy(enemy, language))
            .collect(),
    }
}

/// Returns an enemy of the running battle.
fn enemy(enemy: &EnemyActorView, language: &Language) -> Enemy {
    let condition = &enemy.condition;
    Enemy {
        number: u16::from(enemy.slot),
        enemy: enemy.enemy,
        name: text::plain(language, &enemy.name),
        level: enemy.level,
        defeated: condition.statuses.contains(&StatusEffect::Death),
        hp: condition.hp,
        hp_max: condition.hp_max,
        mp: condition.mp,
        mp_max: condition.mp_max,
        statuses: condition.statuses.iter().filter_map(status).collect(),
        stats: EnemyStats {
            attack: enemy.attack,
            magic: enemy.magic,
            defense: enemy.defense,
            magic_defense: enemy.magic_defense,
            dexterity: enemy.dexterity,
            luck: enemy.luck,
            evasion: enemy.evasion,
        },
    }
}

/// Returns the value of the topic `randomizer`.
pub(crate) fn randomizer(progress: Option<RandomizerProgress>) -> RandomizerState {
    let Some(progress) = progress else {
        return RandomizerState::default();
    };
    RandomizerState {
        active: true,
        archipelago: progress.archipelago,
        goal: progress.goal,
        goal_reached: progress.goal_reached,
        conditions: progress
            .conditions
            .into_iter()
            .map(|condition| GoalCondition {
                name: condition.name,
                current: condition.current,
                needed: condition.needed,
            })
            .collect(),
        checked: progress.areas.iter().map(|area| area.current).sum(),
        locations: progress.areas.iter().map(|area| area.needed).sum(),
        areas: progress
            .areas
            .into_iter()
            .map(|area| AreaProgress {
                name: area.name,
                checked: area.current,
                locations: area.needed,
            })
            .collect(),
        items: progress
            .items
            .into_iter()
            .map(|(name, count)| OwnedItem { name, count })
            .collect(),
    }
}
