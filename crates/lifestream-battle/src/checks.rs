//! Lets other plugins add drops to battles, scale their rewards and learn about won battles.
//!
//! | Item | Use |
//! | --- | --- |
//! | [`ExtraDrops`] | Victory rewards for formations, defeated enemies and enemy skills used on the party |
//! | [`EnemyItemRemovals`] | Items that enemy drops, steals and Morph do not give |
//! | [`GrowthParameters`] | Percentages of the EXP, AP and gil that battles give |
//! | [`EnemyStatParameters`] | Level scaling and percentage of the HP, MP and combat stats of enemies |
//! | [`FormationSwaps`] | Formations that start in place of requested ones, on the requested stage |
//! | [`LimitLearning`] | Whether battles teach Limits from kills and uses |
//! | [`BattleStatusRequest`] | Changes the condition of the party during a battle |
//! | [`EnemyChecks`] | Replaces steals and Morph rewards in random encounters |
//! | [`ExtItemCredited`] | Reports a check during combat or at the result screen |
//! | [`BattleWon`] | Reports a won battle with its formation |
//!
//! The randomizer uses them for boss and enemy checks, its boss and enemy shuffles and
//! its gain and enemy stat options. Vanilla play adds no drops, keeps the rewards and the
//! enemy stats at 100 percent and reads no messages, so its battles do not
//! change. The randomizer also removes items that it places itself, such as
//! the breeding nuts.

use lifestream_app::scene::Scene;
use lifestream_state::catalog::ExtItemId;
use lifestream_state::rules::reward::RewardItem;

use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use std::collections::{BTreeSet, HashMap};
use std::num::NonZeroU16;

/// Selects command rules for the active game.
///
/// The randomizer sets these rules for the session. Hit resolution reads
/// them during combat.
#[derive(Resource, Default, PartialEq, Eq, Clone, Copy)]
pub struct CommandRules {
    /// Allows Sense on targets with at least 30000 maximum HP.
    pub unrestricted_sense: bool,
    /// Disables learning Enemy Skills from hits when items grant the skills.
    pub skills_from_items: bool,
}

/// Lists guaranteed drops that won battles add to their spoils.
///
/// The owner of the drops fills it and keeps it current, for example when a
/// check is done. Reward assembly reads it once per won battle. The drops
/// do not roll and do not depend on the normal drops: a successful steal or
/// Morph, which cancels the normal drops of an enemy, does not cancel them.
/// Each drop shows once, also when several enemies give it. Empty in vanilla.
#[derive(Resource, Debug, Clone, Default)]
pub struct ExtraDrops {
    /// Drops of a won battle by formation id.
    pub formations: HashMap<u16, Vec<RewardItem>>,
    /// Drops of each defeated enemy by enemy id.
    pub enemies: HashMap<u16, Vec<RewardItem>>,
    /// Pending victory rewards by enemy attack ID, cleared when the owner credits the check.
    pub skills: HashMap<u16, RewardItem>,
}

/// Lists items that enemies do not give.
///
/// The owner fills it, for example with items that a randomizer game places
/// itself. Enemies read it when they enter a battle: their drop and steal
/// slots of these items are gone, and a Morph into one of them gives
/// nothing. Fewer slots roll fewer random numbers. Empty in vanilla.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct EnemyItemRemovals {
    /// Removed items.
    pub items: Vec<RewardItem>,
    /// Whether all weapons, armor and accessories are removed as well.
    pub equipment: bool,
}

/// Holds the percentages of the EXP, AP and gil that battles give.
///
/// The owner sets it, for example from the options of a randomizer game,
/// and resets it to the default for other games. Reward assembly reads it
/// once per battle and rounds the scaled totals down. AP scales before the
/// AP growth of the materia slots, gil after the gil bonus of accessories.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrowthParameters {
    /// EXP percentage; 100 keeps the original amount.
    pub experience_percent: u32,
    /// AP percentage; 100 keeps the original amount.
    pub ap_percent: u32,
    /// Gil percentage; 100 keeps the original amount.
    pub gil_percent: u32,
}

impl Default for GrowthParameters {
    fn default() -> Self {
        Self {
            experience_percent: 100,
            ap_percent: 100,
            gil_percent: 100,
        }
    }
}

/// Holds the level scaling and the percentage of the enemy stats of new battles.
///
/// The owner sets it, for example from the options of a randomizer game,
/// and resets it to the default for other games. Formation loading reads it
/// for each enemy, also of chained formations: first the [`LevelScaling`],
/// then the percentage. The percentage scales HP, MP, Strength, Magic,
/// Defense, Magic Defense, Dexterity and Luck, rounding down. A value above
/// 0 stays at least 1; HP and MP stop at the largest value of their type, the
/// other stats at 255, their byte range in the scene data. Magic stops at the
/// largest value of its type too, because the level scaling can exceed a byte.
/// The scripts of the enemies still see the HP and stats in the range of the
/// scene data. Evade keeps its value; EXP, AP and gil change only with
/// [`LevelScaling::rewards`].
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct EnemyStatParameters {
    /// Kernel MP costs by attack ID for pending Enemy Skill checks.
    pub skill_costs: HashMap<u16, u16>,
    /// Stat percentage of the enemies outside [`Self::bosses`]; 100 keeps the
    /// original values.
    pub percent: u32,
    /// Stat percentage of the enemies in [`Self::bosses`]; 100 keeps the
    /// original values.
    pub boss_percent: u32,
    /// Formations of the boss fights; ids from 0 through 1023.
    pub bosses: BTreeSet<u16>,
    /// Moves enemies toward a level; `None` keeps their levels.
    pub level: Option<LevelScaling>,
    /// Formations whose enemies keep their level in some directions of the
    /// [`LevelScaling`]; the percentage still applies.
    pub exemptions: Vec<ScalingExemption>,
}

impl Default for EnemyStatParameters {
    fn default() -> Self {
        Self {
            percent: 100,
            boss_percent: 100,
            skill_costs: HashMap::new(),
            bosses: BTreeSet::new(),
            level: None,
            exemptions: Vec::new(),
        }
    }
}

/// Keeps the enemies of a formation out of some directions of the [`LevelScaling`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalingExemption {
    /// Started formation, after [`FormationSwaps`]; ids from 0 through 1023.
    pub formation: u16,
    /// Whether enemies above the anchor keep their level.
    pub weaken: bool,
    /// Whether enemies below the anchor keep their level.
    pub strengthen: bool,
}

/// Moves enemies toward an anchor level, such as the highest level of the
/// party roster.
///
/// An enemy of level `L` from 1 through 99 gets the target level
/// `T = L + share * (anchor - L) / 100`, rounded to the nearest level, with
/// the share of its direction: [`Self::weaken_percent`] for `L` above the
/// anchor, [`Self::strengthen_percent`] for `L` below it. It takes level `T`,
/// and its stats follow the growth of the enemies of the scene data:
///
/// | Stat | Weaken (`T < L`) | Strengthen (`T > L`) |
/// | --- | --- | --- |
/// | HP | `c(T) / c(L)` with `c(x) = 35 + 0.1 * x^2.85` | the same |
/// | MP | `c(T) / c(L)` with `c(x) = 40 + 0.16 * x^1.95` | the same |
/// | Dexterity | `(T / L)^0.25` | the same |
/// | Strength, Magic, Defense, Magic Defense | `(T / L)^b` with `b` 1.0, 1.3, 1.0, 0.9 | plus `(T - L)` times 2.13, 1.79, 1.07, 1.49 |
///
/// Magic then becomes `(Magic + T) * p(T) / p(L) - T` with
/// `p(x) = 1 + 0.05 * x`. Magic damage grows with the sum of level and Magic,
/// slower than physical damage; the later enemies of the scene data have
/// stronger spells instead, for which `p` stands. Bosses have the Strength and
/// Magic of the other enemies of their level but stronger attacks and more HP,
/// so they keep that distance.
///
/// The curves `c` give the typical HP and MP of the enemies of a level. Their
/// offsets keep the factors of levels 1 to 4 small, so early enemies get the
/// HP and MP of the enemies of the target level. The growth per level when
/// strengthening keeps early enemies with high Strength or Defense, such as
/// Rocket Launcher and Blugu, within the range of the enemies of the target
/// level. A stat of 0 stays 0, except Magic. Luck and Evade keep their values.
/// The caps are those of [`EnemyStatParameters::percent`]. Enemies of level 0
/// do not change. Ruby Weapon, its tentacles and the Eyes of Emerald Weapon
/// count as level 99, because their own levels are far below their strength. The HP of Safer Sephiroth
/// count as level 61, the level of Jenova SYNTHESIS and Bizarro Sephiroth.
///
/// With [`Self::rewards`], EXP, AP and gil follow the typical rewards of the
/// two levels by the ratio of target to source. Through level 50, EXP uses
/// `12 + 0.048 * x^2.72` and AP uses `1.5 + 0.009 * x^2.48`. Above 50, AP
/// grows quadratically and EXP blends into growth with exponent 2.2 by
/// level 65. Gil uses `9 + 0.49 * x^2.06`. A reward of 0 stays 0, a reward above 0
/// stays at least 1, and AP stops at 65535.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelScaling {
    /// Anchor level, from 1 through 99.
    pub anchor: u8,
    /// Share of the level gap that enemies above the anchor close, in percent
    /// from 0 through 100; 0 keeps them.
    pub weaken_percent: u8,
    /// Share of the level gap that enemies below the anchor close, in percent
    /// from 0 through 100; 0 keeps them.
    pub strengthen_percent: u8,
    /// Whether EXP, AP and gil follow the new level.
    pub rewards: bool,
}

/// Lists formations that start in place of the formations that sources request.
///
/// The owner fills it, for example with the boss and enemy shuffles of a
/// randomizer game, and keeps it current for the scene that requests
/// battles. Encounter preparation reads it once per request: a listed
/// request starts its swap on the battle stage of the requested formation.
/// [`FormationSwaps::formations`] applies first, to every request;
/// [`FormationSwaps::random`] applies only to random encounters. The swap
/// keeps its enemies, cameras, layout, flags and chained formations, and
/// [`BattleWon`] reports it. The rules of the source, such as the escape
/// rule, still apply, and a swap of [`FormationSwaps::formations`] can only be
/// escaped when the requested formation can. Empty in vanilla.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct FormationSwaps {
    /// Started formation by requested formation for every request; ids from
    /// 0 through 1023.
    pub formations: HashMap<u16, u16>,
    /// Started formation by requested formation for random encounters of
    /// the fields and the world map; ids from 0 through 1023.
    pub random: HashMap<u16, u16>,
}

/// Requests a condition change of the living party members during a battle.
///
/// Other plugins write it, for example for randomizer traps and the stream API. The battle
/// applies it at the next settled action boundary, so no resolving action
/// overwrites it, and saves the result at the end as usual. Sadness and Fury
/// cancel each other as an action's would.
#[derive(Message, Debug, Clone, Default, PartialEq, Eq)]
pub struct BattleStatusRequest {
    /// Status to add.
    pub add_status: Option<StatusEffect>,
    /// Divides the current HP, keeping at least 1 HP; `None` keeps it.
    pub hp_divisor: Option<NonZeroU16>,
    /// Whether the limit gauges empty.
    pub empty_limit_gauge: bool,
    /// Whether HP and MP rise to their maxima.
    pub restore: bool,
    /// Whether the limit gauges fill; a gauge that a transformation blocks stays.
    pub fill_limit_gauge: bool,
}

/// Decides whether battles teach Limits from kills and uses.
///
/// The owner sets it, for example from the limit option of a randomizer game,
/// and resets it for other games. The battle writeback reads it when the
/// battle ends. With `from_progress` off the kill and use totals still count,
/// but no Limit is learned. Limit manuals and the final battle still teach
/// their Limits.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitLearning {
    /// Whether kills and uses teach Limits; `true` in vanilla.
    pub from_progress: bool,
}

impl Default for LimitLearning {
    fn default() -> Self {
        Self {
            from_progress: true,
        }
    }
}

/// Selects steal and Morph rewards for random encounters in the active session.
///
/// The randomizer fills the maps before encounter preparation. A taken check
/// has no item. Scripted battles and enemies outside each map keep their rewards.
#[derive(Resource, Default)]
pub struct EnemyChecks {
    /// Maps enemy IDs to steal checks.
    pub steals: HashMap<u16, Option<ExtItemId>>,
    /// Maps enemy IDs to Morph checks.
    pub morphs: HashMap<u16, Option<ExtItemId>>,
    /// Makes every replacement steal succeed regardless of slot rates.
    pub guaranteed: bool,
}

/// Reports an extension item credited during combat or from confirmed spoils.
///
/// The owner records successful steals and Morph kills even if the party
/// later escapes. The result screen reports victory rewards on confirmation.
#[derive(Message, Debug, Clone)]
pub struct ExtItemCredited {
    /// Extension item identity.
    pub item: ExtItemId,
}

/// Reports a won battle.
///
/// The battle writes it when the victory settles, before the spoils show.
#[derive(Message, Debug, Clone)]
pub struct BattleWon {
    /// Formation id, the last one of chained battles.
    pub formation: u16,
    /// Scene that started the battle: [`Scene::Field`] or [`Scene::World`].
    pub source: Scene,
}
