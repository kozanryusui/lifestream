//! Lets other plugins read the running battle.
//!
//! [`BattleView`] returns copies of the values that the battle shows, so HP
//! and statuses change with the hits on the screen and not before them. It
//! gives no access to the live values of the mechanics.

use crate::mechanics::ai::spawn::AiFormation;
use crate::mechanics::combatant::enemy::EnemyMember;
use crate::mechanics::combatant::limit::LimitGauge;
use crate::mechanics::combatant::state::{ActorFlags, CombatStats};
use crate::mechanics::combatant::{ActorIdentity, ActorSource};
use crate::mechanics::outcome::state::BattleOutcome;
use crate::presentation::resources::DisplayedActor;
use crate::state::BattleSession;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use lifestream_formats::common::text::Character;
use lifestream_formats::{CharacterId, StatusEffect};

/// Reads the running battle.
///
/// Every function returns nothing before the actors exist and after the
/// battle scene is gone.
#[derive(SystemParam)]
pub struct BattleView<'w, 's> {
    /// Running session.
    session: Option<Res<'w, BattleSession>>,
    /// Scene root with the formation and the outcome.
    roots: Query<'w, 's, (&'static AiFormation, Option<&'static BattleOutcome>)>,
    /// Party members.
    party: Query<
        'w,
        's,
        (
            &'static ActorIdentity,
            &'static DisplayedActor,
            &'static LimitGauge,
        ),
    >,
    /// Enemies.
    enemies: Query<
        'w,
        's,
        (
            &'static ActorIdentity,
            &'static DisplayedActor,
            &'static EnemyMember,
            &'static CombatStats,
            &'static ActorFlags,
        ),
    >,
}

/// Holds the shown resources and statuses of an actor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActorCondition {
    /// Current HP in points.
    pub hp: u32,
    /// Maximum HP in points.
    pub hp_max: u32,
    /// Current MP in points.
    pub mp: u16,
    /// Maximum MP in points.
    pub mp_max: u16,
    /// Active statuses in [`StatusEffect::ALL`] order.
    pub statuses: Vec<StatusEffect>,
}

/// Holds the shown values of a party member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyActorView {
    /// Character in the party slot.
    pub character: CharacterId,
    /// Resources and statuses.
    pub condition: ActorCondition,
    /// Shown limit gauge in units from 0 through 255.
    pub limit_gauge: u8,
    /// Limits that the member used in this battle.
    pub limits_used: u16,
}

/// Holds the shown values and the combat stats of an enemy.
#[derive(Debug, Clone, PartialEq)]
pub struct EnemyActorView {
    /// Formation slot from 0 through 5; it does not change during the formation.
    pub slot: u8,
    /// Enemy id of the scene data.
    pub enemy: u16,
    /// Encoded name.
    pub name: Vec<Character>,
    /// Resources and statuses.
    pub condition: ActorCondition,
    /// Level.
    pub level: u8,
    /// Physical attack strength in points.
    pub attack: u16,
    /// Magical attack strength in points.
    pub magic: u16,
    /// Physical defense in points, twice the value of the scene data.
    pub defense: u16,
    /// Magical defense in points, twice the value of the scene data.
    pub magic_defense: u16,
    /// Dexterity in points.
    pub dexterity: u16,
    /// Luck in points.
    pub luck: u16,
    /// Physical evasion in percentage points.
    pub evasion: u16,
}

/// Copies the shown resources and statuses of an actor.
fn condition(actor: &DisplayedActor) -> ActorCondition {
    let vitals = &actor.snapshot.vitals;
    ActorCondition {
        hp: vitals.hp,
        hp_max: vitals.hp_max,
        mp: vitals.mp,
        mp_max: vitals.mp_max,
        statuses: StatusEffect::ALL
            .iter()
            .filter(|effect| actor.snapshot.statuses.contains(effect))
            .cloned()
            .collect(),
    }
}

impl BattleView<'_, '_> {
    /// Returns the id of the running formation; chained battles change it.
    pub fn formation(&self) -> Option<u16> {
        self.session.as_ref()?;
        self.roots
            .iter()
            .next()
            .map(|(formation, _)| formation.id.value)
    }

    /// Returns whether the combat runs: the battle has started and neither side has won or left.
    pub fn in_combat(&self) -> bool {
        self.session.is_some()
            && self
                .roots
                .iter()
                .any(|(_, outcome)| matches!(outcome, Some(BattleOutcome::Combat)))
    }

    /// Returns the party members without an order.
    pub fn party(&self) -> Vec<PartyActorView> {
        self.party
            .iter()
            .filter_map(|(identity, actor, limit)| match &identity.source {
                ActorSource::Party { character, .. } => Some(PartyActorView {
                    character: *character,
                    condition: condition(actor),
                    limit_gauge: limit.displayed,
                    limits_used: limit.uses,
                }),
                ActorSource::Enemy { .. } | ActorSource::Preview => None,
            })
            .collect()
    }

    /// Returns the enemies that can be attacked or that were defeated, in slot order.
    ///
    /// Enemies that wait for their entrance are not listed.
    pub fn enemies(&self) -> Vec<EnemyActorView> {
        let mut enemies: Vec<EnemyActorView> = self
            .enemies
            .iter()
            .filter(|(_, actor, _, _, flags)| {
                flags.targetable || actor.snapshot.statuses.contains(&StatusEffect::Death)
            })
            .filter_map(
                |(identity, actor, member, stats, _)| match &identity.source {
                    ActorSource::Enemy { slot, .. } => Some(EnemyActorView {
                        slot: *slot,
                        enemy: member.enemy,
                        name: member.name.clone(),
                        condition: condition(actor),
                        level: stats.level,
                        attack: stats.attack,
                        magic: stats.magic,
                        defense: stats.defense,
                        magic_defense: stats.magic_defense,
                        dexterity: stats.dexterity,
                        luck: stats.luck,
                        evasion: stats.evasion,
                    }),
                    ActorSource::Party { .. } | ActorSource::Preview => None,
                },
            )
            .collect();
        enemies.sort_by_key(|enemy| enemy.slot);
        enemies
    }
}
