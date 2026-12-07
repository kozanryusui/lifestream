//! Projects ready actors, command families and recipients from live battle state.
//!
//! Fixed selection borrows actor components and root-owned readiness and targeting
//! policy. It produces menu choices without changing resources or consuming
//! gameplay randomness. Admission checks confirmed intents afterward.

use super::{
    catalog::{self, EntryCost, MenuEntry, MenuList, SelectedAction},
    state::{
        CommandChoice, GroupKey, GroupMoves, MenuChoices, MenuState, TargetChoices, TargetGroup,
    },
};
use crate::{
    action::{
        coin,
        manipulate::{self, Manipulation},
        prepare,
        target::{self, TargetActor, TargetRelations, TargetingPolicy},
        throw,
    },
    ai::catalog::SceneActions,
    combatant::{
        enemy::EnemyMember,
        limit::LimitGauge,
        party::PartyMember,
        state::{ActorFlags, AiActor, ControlOwner, TargetProperties},
        status::StatusState,
        support::{EnemySkills, SpellSupport},
        ActorIdentity,
    },
    inventory::BattleInventory,
    mode::BattleMode,
    presentation::resources::{DisplayedActor, RemovalSettled},
    turn::{
        command::{LimitReel, Slash},
        ready::ReadyActors,
    },
};
use lifestream_app::resource::ItemCatalog;

use bevy::prelude::*;
use lifestream_formats::battle::action::{TargetDefinition, TargetScope};
use lifestream_formats::{BattleLayout, CharacterId, Command, LimitLevel, StatusEffect};
use lifestream_state::MagicOrder;

/// Borrows actor values used by fixed menu projection.
///
/// The query's world lifetime owns component references; its state lifetime owns
/// iteration access. List availability reads [`DisplayedActor::settled`].
pub(crate) type MenuActors<'world, 'state> = Query<
    'world,
    'state,
    (
        &'static ActorIdentity,
        &'static AiActor,
        &'static ActorFlags,
        &'static StatusState,
        &'static TargetProperties,
        &'static TargetRelations,
        &'static ControlOwner,
        Option<&'static PartyMember>,
        &'static DisplayedActor,
        Option<&'static SpellSupport>,
        Option<&'static EnemySkills>,
        Option<&'static LimitGauge>,
        Option<&'static Manipulation>,
        Option<&'static EnemyMember>,
        Has<RemovalSettled>,
    ),
>;

/// Builds menu choices from current focus and live actor values.
///
/// Immobilized actors leave menu focus while their readiness remains latched.
/// Status removal makes them eligible for focus again. The final duel `mode`
/// keeps only the first command row, and the Battle Square Item seal disables
/// Item and W-Item. `layout` is the formation layout, [`BattleLayout::None`]
/// without a formation arrangement; it selects row changes and group movement.
pub(super) fn project(
    state: &MenuState,
    ready: &ReadyActors,
    policy: &TargetingPolicy,
    inventory: &BattleInventory,
    actors: &MenuActors,
    catalog: Option<&ItemCatalog>,
    order: &MagicOrder,
    gil: u32,
    seconds: u32,
    scene: Option<&SceneActions>,
    mode: Option<&BattleMode>,
    layout: BattleLayout,
) -> MenuChoices {
    let duel = mode.is_some_and(|mode| mode.duel().is_some());
    let ready = ready
        .player
        .iter()
        .filter(|id| {
            actors.iter().any(
                |(identity, _, _, statuses, _, _, control, member, .., removed)| {
                    // A cleared targetable flag, such as a capture's, does not close the
                    // menu; only a removal from the battle does, once the removing
                    // action ends.
                    identity.id == **id
                        && !removed
                        // The menu stays open until a Death entry takes effect; immobilizing
                        // statuses close it once they settle at the action boundary.
                        && !statuses.settled.contains(&StatusEffect::Death)
                        && ![
                            StatusEffect::Confusion,
                            StatusEffect::Berserk,
                            StatusEffect::Sleep,
                            StatusEffect::Stop,
                            StatusEffect::Petrify,
                            StatusEffect::Paralysis,
                        ]
                        .iter()
                        .any(|effect| statuses.settled.contains(effect))
                        && !(policy.captivity_mode != 2
                            && statuses.settled.contains(&StatusEffect::Imprisoned))
                        && matches!(control, ControlOwner::Player)
                        && member.is_some()
                },
            )
        })
        .cloned()
        .collect::<Vec<_>>();
    let selected = match state {
        MenuState::Commands { actor, .. }
        | MenuState::List { actor, .. }
        | MenuState::Gil { actor, .. }
        | MenuState::Targets { actor, .. }
        | MenuState::Reels { actor, .. }
        | MenuState::Slots { actor, .. }
        | MenuState::Submitted { actor, .. }
            if ready.contains(actor) =>
        {
            Some(actor)
        }
        _ => ready.first(),
    };
    let actor = selected.and_then(|selected| {
        actors
            .iter()
            .find(|(identity, ..)| identity.id == *selected)
    });
    // A manipulator's turn lists the controlled enemy's attacks instead of its commands.
    let link = actor.and_then(|(.., link, _, _)| link);
    let commands = actor
        .as_ref()
        .filter(|_| link.is_none())
        .and_then(|(_, _, _, _, _, _, _, member, ..)| *member)
        .map_or_else(Vec::new, |member| {
            // Command cells keep the loadout's grid positions; unsupported commands leave
            // their cell empty. The final duel empties every cell after the first.
            let mut commands: Vec<Option<CommandChoice>> = Vec::new();
            let cells = if duel {
                1
            } else {
                member.initial.commands.len()
            };
            for command in member.initial.commands.iter().take(cells) {
                let Some(command) = command else {
                    commands.push(None);
                    continue;
                };
                let choice = match command {
                    Command::Attack => CommandChoice::Attack,
                    Command::Magic => CommandChoice::Magic,
                    Command::Summon => CommandChoice::Summon,
                    Command::Item => CommandChoice::Item,
                    Command::Steal => CommandChoice::Steal,
                    Command::Sense => CommandChoice::Sense,
                    Command::Morph => CommandChoice::Morph,
                    Command::Deathblow => CommandChoice::Deathblow,
                    Command::Manipulate => CommandChoice::Manipulate,
                    Command::Mime => CommandChoice::Mime,
                    Command::EnemySkill => CommandChoice::EnemySkill,
                    Command::DoubleMagic => CommandChoice::DoubleMagic,
                    Command::DoubleSummon => CommandChoice::DoubleSummon,
                    Command::DoubleItem => CommandChoice::DoubleItem,
                    Command::Coin => CommandChoice::Coin,
                    Command::Throw => CommandChoice::Throw,
                    Command::SlashAll => CommandChoice::Slash(Slash::All),
                    Command::X2Cut => CommandChoice::Slash(Slash::Double),
                    Command::Flash => CommandChoice::Slash(Slash::Flash),
                    Command::X4Cut => CommandChoice::Slash(Slash::Quadruple),
                    Command::Mug => CommandChoice::Mug,
                };
                let duplicate = commands.iter().flatten().any(|entry| *entry == choice);
                commands.push((!duplicate).then_some(choice));
            }
            // A full displayed gauge replaces the first command with Limit while the selected
            // level has a learned attack. A frog keeps its first command.
            let limit = actor
                .as_ref()
                .filter(|(_, _, _, statuses, ..)| !statuses.settled.contains(&StatusEffect::Frog))
                .and_then(|(_, _, _, _, _, _, _, _, _, _, _, gauge, ..)| *gauge);
            if let (Some(catalog), Some(gauge)) = (catalog, limit) {
                if gauge.displayed == u8::MAX
                    && catalog
                        .learned_limit_attacks(&member.initial, &gauge.level)
                        .next()
                        .is_some()
                {
                    if let Some(first) = commands.first_mut() {
                        *first = Some(CommandChoice::Limit);
                    }
                }
            }
            commands
        });
    let (choice, action) = match state {
        MenuState::Commands { choice, .. } | MenuState::Submitted { choice, .. } => {
            (choice.clone(), SelectedAction::Attack)
        }
        MenuState::List { action, .. } | MenuState::Targets { action, .. } => {
            (action.choice(), action.clone())
        }
        MenuState::Gil { amount, .. } => (
            CommandChoice::Coin,
            SelectedAction::Coin { amount: *amount },
        ),
        _ => (CommandChoice::Attack, SelectedAction::Attack),
    };
    let list = match (catalog, actor.as_ref(), &choice) {
        (
            Some(catalog),
            Some((_, _, _, statuses, _, _, _, Some(member), displayed, support, ..)),
            CommandChoice::Magic | CommandChoice::DoubleMagic,
        ) => catalog::magic(
            catalog,
            member,
            &displayed.settled,
            &statuses.settled,
            order,
            support.as_ref().cloned(),
        ),
        (
            Some(catalog),
            Some((_, _, _, statuses, _, _, _, Some(member), displayed, support, ..)),
            CommandChoice::Summon | CommandChoice::DoubleSummon,
        ) => catalog::summons(
            catalog,
            member,
            &displayed.settled,
            &statuses.settled,
            support.as_ref().cloned(),
        ),
        (Some(catalog), Some(_), CommandChoice::Item | CommandChoice::DoubleItem) => {
            catalog::items(catalog, inventory)
        }
        // Coin opens the Throw list during its Throw phase.
        (Some(catalog), Some(_), CommandChoice::Throw | CommandChoice::Coin) => {
            catalog::throws(catalog, inventory)
        }
        (
            Some(catalog),
            Some((_, _, _, statuses, _, _, _, _, displayed, _, Some(skills), ..)),
            CommandChoice::EnemySkill,
        ) => catalog::enemy_skills(catalog, skills, &displayed.settled, &statuses.settled),
        (
            Some(catalog),
            Some((_, _, _, _, _, _, _, Some(member), _, _, _, Some(gauge), ..)),
            CommandChoice::Limit,
        ) => catalog::limits(catalog, member, &gauge.level),
        _ => Default::default(),
    };
    let list = match link {
        Some(link) => {
            let group = actors
                .iter()
                .find(|(identity, ..)| identity.id == link.target)
                .and_then(|(.., member, _)| member)
                .map(|member| usize::from(member.group));
            let attacks = scene
                .zip(group)
                .and_then(|(scene, group)| scene.turn_policies.get(group))
                .map_or([u16::MAX; 3], |policy| policy.manipulated);
            MenuList {
                columns: 1,
                cells: attacks
                    .iter()
                    .map(|attack| {
                        let action = scene?.attacks.iter().find(|action| action.id == *attack)?;
                        Some(MenuEntry {
                            action: SelectedAction::Control { attack: *attack },
                            label: action.name.clone(),
                            cost: EntryCost::Free,
                            enabled: true,
                        })
                    })
                    .collect(),
            }
        }
        None => list,
    };
    let targets = (|| {
        let selected = selected?;
        let (_, _, _, _, _, _, _, member, _, support, ..) = actor.as_ref()?;
        // Mime offers only the acting character as a fixed recipient.
        if matches!(action, SelectedAction::Mime) {
            return Some(TargetChoices {
                actors: vec![*selected],
                groups: Vec::new(),
                default_scope: TargetScope::Individual,
                toggle_scope: false,
                moves: GroupMoves::Fixed,
            });
        }
        let definition = match &action {
            SelectedAction::Attack
            | SelectedAction::Steal
            | SelectedAction::Sense
            | SelectedAction::Morph
            | SelectedAction::Deathblow
            | SelectedAction::Slash(_)
            | SelectedAction::Mug => prepare::command_attack(
                &member
                    .as_ref()?
                    .initial
                    .weapon
                    .weapon_attack
                    .as_ref()?
                    .action,
                catalog.and_then(|catalog| catalog.command_mechanics(action.choice().id())),
            ),
            SelectedAction::Magic { ability } => {
                catalog?.kernel_action(u16::from(ability.raw()))?.clone()
            }
            SelectedAction::Limit { attack } => catalog?.limit_action(*attack)?.clone(),
            SelectedAction::EnemySkill { skill } => {
                catalog?.kernel_action(0x48 + u16::from(*skill))?.clone()
            }
            SelectedAction::Summon { summon } => catalog?
                .kernel_action(0x38 + u16::from(summon.raw()))?
                .clone(),
            SelectedAction::Item { item, .. } => {
                catalog?.item(item)?.battle_action.as_ref()?.clone()
            }
            SelectedAction::Manipulate => prepare::command_attack(
                &manipulate::definition(),
                catalog.and_then(|catalog| catalog.command_mechanics(0x0b)),
            ),
            SelectedAction::Throw { .. } => prepare::command_attack(
                &throw::definition(0, None),
                catalog.and_then(|catalog| catalog.command_mechanics(0x08)),
            ),
            SelectedAction::Coin { .. } => prepare::command_attack(
                &coin::definition(),
                catalog.and_then(|catalog| catalog.command_mechanics(0x07)),
            ),
            SelectedAction::Control { attack } => scene?
                .attacks
                .iter()
                .find(|action| action.id == *attack)?
                .definition
                .clone(),
            SelectedAction::Mime | SelectedAction::Empty { .. } => return None,
        };
        let definition = &definition;
        let records: Vec<_> = actors
            .iter()
            .map(
                |(identity, ai, _, statuses, _, relations, ..)| TargetActor {
                    id: &identity.id,
                    lane: usize::from(&ai.slot),
                    confused: statuses.settled.contains(&StatusEffect::Confusion),
                    manipulated: statuses.settled.contains(&StatusEffect::Manipulate),
                    relations,
                },
            )
            .collect();
        // The controlled enemy chooses recipients from its own side's perspective.
        let owner_id = link.map_or(selected, |link| &link.target);
        let owner = records.iter().find(|actor| actor.id == owner_id)?;
        let actors = target::choices(owner, definition, &records, policy);
        let spell = match &action {
            SelectedAction::Magic { ability } => support.and_then(|support| {
                support
                    .spells
                    .iter()
                    .find(|spell| spell.ability == *ability)
            }),
            _ => None,
        };
        let all = spell.map_or(0, |spell| spell.all);
        // Mega All lets these commands target a group while their uses last.
        let command = match &action {
            SelectedAction::Steal => Some(Command::Steal),
            SelectedAction::Sense => Some(Command::Sense),
            SelectedAction::Morph => Some(Command::Morph),
            SelectedAction::Deathblow => Some(Command::Deathblow),
            SelectedAction::Manipulate => Some(Command::Manipulate),
            SelectedAction::Mug => Some(Command::Mug),
            _ => None,
        };
        let command_all = command
            .and_then(|command| {
                support
                    .as_ref()?
                    .commands
                    .iter()
                    .find(|uses| uses.command == command)
            })
            .map_or(0, |uses| uses.all);
        // Quadra Magic selects the group by default; only All permits switching to one recipient.
        let quadra = spell.is_some_and(|spell| spell.quadra > 0);
        let (default_scope, toggle_scope) = match &definition.targets {
            TargetDefinition::Selection(_) if command_all > 0 => (TargetScope::Group, true),
            TargetDefinition::Selection(selection) if selection.toggle_scope => {
                if matches!(action, SelectedAction::EnemySkill { .. }) {
                    // Enemy Skills have no All uses and start on a single recipient.
                    (TargetScope::Individual, false)
                } else if matches!(action, SelectedAction::Magic { .. }) {
                    if all > 0 {
                        (TargetScope::Group, true)
                    } else if quadra {
                        (TargetScope::Group, false)
                    } else {
                        (TargetScope::Individual, false)
                    }
                } else {
                    (selection.scope, true)
                }
            }
            TargetDefinition::Selection(selection) => (selection.scope, false),
            TargetDefinition::AllLiving { .. } => (TargetScope::Group, false),
            TargetDefinition::SelfOnly => (TargetScope::Individual, false),
        };
        let groups = if toggle_scope || matches!(default_scope, TargetScope::Group) {
            actors
                .iter()
                .filter_map(|focus| {
                    let record = records.iter().find(|record| record.id == focus)?;
                    Some(TargetGroup {
                        focus: *focus,
                        actors: target::group_choices(owner, focus, definition, &records, policy),
                        key: GroupKey {
                            party: record.lane < 4,
                            formation: record.relations.group,
                        },
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        // Group movement needs recipient selection; a side-restricted action
        // moves only between the outer groups of its side.
        let moves = match &definition.targets {
            TargetDefinition::Selection(selection) if selection.player_selection => {
                match (layout, selection.forced_side) {
                    (
                        BattleLayout::SideAttack
                        | BattleLayout::PincerAttack2
                        | BattleLayout::SideAttack2
                        | BattleLayout::SideAttack3,
                        false,
                    ) => GroupMoves::SideAttack,
                    (BattleLayout::PincerAttack, false) => GroupMoves::Pincer,
                    (
                        BattleLayout::SideAttack
                        | BattleLayout::PincerAttack
                        | BattleLayout::PincerAttack2
                        | BattleLayout::SideAttack2
                        | BattleLayout::SideAttack3,
                        true,
                    ) => GroupMoves::Outer,
                    (_, false) => GroupMoves::Sides,
                    (_, true) => GroupMoves::Fixed,
                }
            }
            TargetDefinition::Selection(_) | TargetDefinition::SelfOnly => GroupMoves::Fixed,
            TargetDefinition::AllLiving { .. } => GroupMoves::All,
        };
        Some(TargetChoices {
            actors,
            groups,
            default_scope,
            toggle_scope,
            moves,
        })
    })()
    .unwrap_or_else(TargetChoices::default);
    // Tifa's Limit spins reels for the learned attacks up to the selected level.
    let reels = match (catalog, actor.as_ref()) {
        (Some(catalog), Some((_, _, _, _, _, _, _, Some(member), _, _, _, Some(gauge), ..)))
            if member.initial.character_id == CharacterId::Tifa =>
        {
            LimitReel::list(catalog, &member.initial, &gauge.level)
        }
        _ => Vec::new(),
    };
    // Cait Sith's second-level Limit opens the Slots instead of the Limit list.
    let slots = match (catalog, actor.as_ref()) {
        (Some(catalog), Some((_, _, _, _, _, _, _, Some(member), _, _, _, Some(gauge), ..)))
            if member.initial.character_id == CharacterId::CaitSith
                && gauge.level == LimitLevel::Second =>
        {
            catalog
                .learned_limit_attacks(&member.initial, &gauge.level)
                .next()
                .map(|(_, attack)| attack.id)
        }
        _ => None,
    };
    let sealed = mode
        .and_then(BattleMode::square)
        .is_some_and(|square| square.item_seal);
    // Rows after the first gray out when their list has no castable entry, when the
    // Battle Square Item seal applies, or, for a frog, unless they cast Magic or use Items.
    let frog = actor
        .as_ref()
        .is_some_and(|(_, _, _, statuses, ..)| statuses.settled.contains(&StatusEffect::Frog));
    let unusable = |list: MenuList| list.cells.iter().flatten().all(|entry| !entry.enabled);
    let disabled_commands = commands
        .iter()
        .skip(1)
        .flatten()
        .filter(|choice| match (choice, catalog, actor.as_ref()) {
            (CommandChoice::Item | CommandChoice::DoubleItem, ..) => sealed,
            (CommandChoice::Magic | CommandChoice::DoubleMagic, Some(catalog), Some(actor)) => {
                let (_, _, _, statuses, _, _, _, member, displayed, support, ..) = actor;
                member.is_some_and(|member| {
                    unusable(catalog::magic(
                        catalog,
                        member,
                        &displayed.settled,
                        &statuses.settled,
                        order,
                        *support,
                    ))
                })
            }
            (_, _, _) if frog => true,
            (CommandChoice::Summon | CommandChoice::DoubleSummon, Some(catalog), Some(actor)) => {
                let (_, _, _, statuses, _, _, _, member, displayed, support, ..) = actor;
                member.is_some_and(|member| {
                    unusable(catalog::summons(
                        catalog,
                        member,
                        &displayed.settled,
                        &statuses.settled,
                        *support,
                    ))
                })
            }
            (CommandChoice::EnemySkill, Some(catalog), Some(actor)) => {
                let (_, _, _, statuses, _, _, _, _, displayed, _, skills, ..) = actor;
                skills.is_some_and(|skills| {
                    unusable(catalog::enemy_skills(
                        catalog,
                        skills,
                        &displayed.settled,
                        &statuses.settled,
                    ))
                })
            }
            _ => false,
        })
        .cloned()
        .collect();
    MenuChoices {
        ready,
        commands,
        disabled_commands,
        list,
        targets,
        gil,
        reels,
        slots,
        seconds,
        row_change: layout.allows_row_change(),
    }
}
