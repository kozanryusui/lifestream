//! Defines the topics and their values.

use crate::action::ActionName;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The parts of the game state that a client can subscribe to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// Scene, place, play time and gil.
    Game,
    /// Party members with stats, equipment and materia.
    Party,
    /// Enemies of the running battle.
    Battle,
    /// Goal and progress of the randomizer game.
    Randomizer,
    /// Timed effects and waiting actions.
    Effects,
    /// Counters of the run.
    Run,
}

impl Topic {
    /// Every topic.
    pub const ALL: [Self; 6] = [
        Self::Game,
        Self::Party,
        Self::Battle,
        Self::Randomizer,
        Self::Effects,
        Self::Run,
    ];
}

/// A topic with its full value. The `topic` field selects the type of `data`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "topic", content = "data", rename_all = "snake_case")]
pub enum TopicState {
    /// Scene, place, play time and gil.
    Game(GameState),
    /// Party members with stats, equipment and materia.
    Party(PartyState),
    /// Enemies of the running battle.
    Battle(BattleState),
    /// Goal and progress of the randomizer game.
    Randomizer(RandomizerState),
    /// Timed effects and waiting actions.
    Effects(EffectsState),
    /// Counters of the run.
    Run(RunState),
}

impl TopicState {
    /// Returns the topic of the value.
    pub fn topic(&self) -> Topic {
        match self {
            Self::Game(_) => Topic::Game,
            Self::Party(_) => Topic::Party,
            Self::Battle(_) => Topic::Battle,
            Self::Randomizer(_) => Topic::Randomizer,
            Self::Effects(_) => Topic::Effects,
            Self::Run(_) => Topic::Run,
        }
    }
}

/// Playable characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Character {
    /// Cloud.
    Cloud,
    /// Barret.
    Barret,
    /// Tifa.
    Tifa,
    /// Aerith.
    Aerith,
    /// Red XIII.
    RedXiii,
    /// Yuffie.
    Yuffie,
    /// Cait Sith.
    CaitSith,
    /// Vincent.
    Vincent,
    /// Cid.
    Cid,
    /// Young Cloud of the Nibelheim flashback.
    YoungCloud,
    /// Sephiroth, as the guest of the flashback or as a randomizer character.
    Sephiroth,
}

/// Kinds of scenes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scene {
    /// Title screen, loading screen or attract sequence; no game runs.
    #[default]
    Title,
    /// Field.
    Field,
    /// World map.
    WorldMap,
    /// Battle.
    Battle,
    /// Party menu, shop or save screen.
    Menu,
    /// Minigame.
    Minigame,
    /// Game over screen.
    GameOver,
    /// Ending movies and credits.
    Credits,
}

/// Kinds of games.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    /// No game runs.
    #[default]
    None,
    /// The original game.
    Normal,
    /// A randomizer game, solo or with Archipelago.
    Randomizer,
}

/// Value of the topic `game`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GameState {
    /// Kind of the game.
    pub mode: GameMode,
    /// Active scene.
    pub scene: Scene,
    /// Name of the place, as the menu shows it. Empty while no game runs.
    pub location: String,
    /// Play time in seconds.
    pub play_time_seconds: u32,
    /// Gil of the party.
    pub gil: u32,
    /// Whether actions run now. False when the player turned them off or
    /// when no game runs.
    pub actions_enabled: bool,
}

/// Value of the topic `party`. During a battle, HP, MP, limit gauge and
/// statuses follow the battle.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartyState {
    /// Party members in slot order, without empty slots.
    pub members: Vec<PartyMember>,
}

/// A party member.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartyMember {
    /// Party slot, from 0 to 2.
    pub slot: u8,
    /// Character identity; it does not change with the name.
    pub character: Character,
    /// Name that the player gave the character.
    pub name: String,
    /// Level.
    pub level: u8,
    /// Experience points.
    pub experience: u32,
    /// Experience points that the next level needs.
    pub experience_to_next: u32,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub hp_max: u32,
    /// Current MP.
    pub mp: u16,
    /// Maximum MP.
    pub mp_max: u16,
    /// Limit gauge, from 0 to 100 percent. 100 only when it is full.
    pub limit_percent: u8,
    /// Selected limit level, from 1 to 4.
    pub limit_level: u8,
    /// Whether the character stands in the back row.
    pub back_row: bool,
    /// Active statuses.
    pub statuses: Vec<Status>,
    /// Stats with equipment and materia.
    pub stats: PartyStats,
    /// Equipped weapon.
    pub weapon: Equipment,
    /// Equipped armor.
    pub armor: Equipment,
    /// Name of the equipped accessory; null when none is equipped.
    pub accessory: Option<String>,
}

/// Stats of a party member as the status menu shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartyStats {
    /// Strength.
    pub strength: u16,
    /// Dexterity.
    pub dexterity: u16,
    /// Vitality.
    pub vitality: u16,
    /// Magic.
    pub magic: u16,
    /// Spirit.
    pub spirit: u16,
    /// Luck.
    pub luck: u16,
    /// Attack.
    pub attack: u16,
    /// Attack hit chance in percent.
    pub attack_percent: u16,
    /// Defense.
    pub defense: u16,
    /// Physical evasion in percent.
    pub defense_percent: u16,
    /// Magic attack.
    pub magic_attack: u16,
    /// Magic defense.
    pub magic_defense: u16,
    /// Magic evasion in percent.
    pub magic_defense_percent: u16,
}

/// A weapon or armor with its materia.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Equipment {
    /// Name of the equipment.
    pub name: String,
    /// Equipped materia in slot order, without empty slots.
    pub materia: Vec<Materia>,
}

/// An equipped materia.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Materia {
    /// Slot of the equipment, from 0 to 7.
    pub slot: u8,
    /// Materia id of the original game.
    pub id: u8,
    /// Name of the materia.
    pub name: String,
    /// Level, from 1.
    pub level: u8,
    /// Highest level.
    pub level_max: u8,
}

/// Value of the topic `battle`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BattleState {
    /// Whether a battle runs.
    pub active: bool,
    /// Formation id of the original game; null while no battle runs.
    pub formation: Option<u16>,
    /// Enemies that can be attacked or that were defeated.
    pub enemies: Vec<Enemy>,
}

/// An enemy in the running battle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Enemy {
    /// Number of the enemy. It does not change during the battle.
    pub number: u16,
    /// Enemy id of the original game.
    pub enemy: u16,
    /// Name of the enemy.
    pub name: String,
    /// Level.
    pub level: u8,
    /// Whether the enemy is defeated.
    pub defeated: bool,
    /// Current HP.
    pub hp: u32,
    /// Maximum HP.
    pub hp_max: u32,
    /// Current MP.
    pub mp: u16,
    /// Maximum MP.
    pub mp_max: u16,
    /// Active statuses.
    pub statuses: Vec<Status>,
    /// Combat stats.
    pub stats: EnemyStats,
}

/// Combat stats of an enemy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EnemyStats {
    /// Attack.
    pub attack: u16,
    /// Magic attack.
    pub magic: u16,
    /// Defense.
    pub defense: u16,
    /// Magic defense.
    pub magic_defense: u16,
    /// Dexterity.
    pub dexterity: u16,
    /// Luck.
    pub luck: u16,
    /// Evasion in percent.
    pub evasion: u16,
}

/// Value of the topic `randomizer`. It never names the item of a location
/// that the player did not check.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RandomizerState {
    /// Whether a randomizer game runs. The other fields are empty when not.
    pub active: bool,
    /// Whether the game is part of an Archipelago multiworld.
    pub archipelago: bool,
    /// Name of the goal.
    pub goal: String,
    /// Whether the player reached the goal.
    pub goal_reached: bool,
    /// Conditions of the goal.
    pub conditions: Vec<GoalCondition>,
    /// Number of checked locations.
    pub checked: u32,
    /// Number of locations.
    pub locations: u32,
    /// Progress of each area.
    pub areas: Vec<AreaProgress>,
    /// Progression items that the player owns, such as keys and vehicles.
    pub items: Vec<OwnedItem>,
}

/// A condition of the goal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GoalCondition {
    /// Name of the condition.
    pub name: String,
    /// Reached count.
    pub current: u32,
    /// Needed count.
    pub needed: u32,
}

/// Checked locations of an area.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AreaProgress {
    /// Name of the area.
    pub name: String,
    /// Number of checked locations.
    pub checked: u32,
    /// Number of locations.
    pub locations: u32,
}

/// An owned progression item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnedItem {
    /// Name of the item.
    pub name: String,
    /// Number of copies.
    pub count: u32,
}

/// Value of the topic `effects`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EffectsState {
    /// Seconds until Reverse Controls ends, rounded up; 0 while it is off.
    /// The time stops during battles and menus.
    pub reverse_controls_seconds: u32,
    /// Waiting actions of all clients in the order of their arrival.
    pub queue: Vec<QueuedAction>,
}

/// A waiting action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueuedAction {
    /// Name of the action.
    pub action: ActionName,
    /// Viewer who triggered the action; null when the client named none.
    pub viewer: Option<String>,
}

/// Value of the topic `run`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunState {
    /// Battles of the saved game.
    pub battles: u16,
    /// Escapes of the saved game.
    pub escapes: u16,
    /// Game overs since the program started.
    pub game_overs: u32,
    /// Defeated randomizer bosses; 0 in normal games.
    pub bosses_defeated: u32,
}

/// Statuses of party members and enemies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Death.
    Death,
    /// Near Death.
    NearDeath,
    /// Sleep.
    Sleep,
    /// Poison.
    Poison,
    /// Sadness.
    Sadness,
    /// Fury.
    Fury,
    /// Confusion.
    Confusion,
    /// Silence.
    Silence,
    /// Haste.
    Haste,
    /// Slow.
    Slow,
    /// Stop.
    Stop,
    /// Frog.
    Frog,
    /// Mini.
    Mini,
    /// Slow Numb.
    SlowNumb,
    /// Petrify.
    Petrify,
    /// Regen.
    Regen,
    /// Barrier.
    Barrier,
    /// Magic Barrier.
    MagicBarrier,
    /// Reflect.
    Reflect,
    /// Dual.
    Dual,
    /// Shield.
    Shield,
    /// Death Sentence.
    DeathSentence,
    /// Manipulated.
    Manipulated,
    /// Berserk.
    Berserk,
    /// Peerless.
    Peerless,
    /// Paralysis.
    Paralysis,
    /// Darkness.
    Darkness,
    /// Dual Drain.
    DualDrain,
    /// Death Force.
    DeathForce,
    /// Resist.
    Resist,
    /// Lucky Girl.
    LuckyGirl,
    /// Imprisoned.
    Imprisoned,
}
