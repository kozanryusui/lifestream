//! Projects selectable Magic, Summon and Item entries from live battle state.
//!
//! The scene retains encoded labels and cost availability for rendering. Entries
//! carry typed command identities; admission checks resources again on submission.
//! Magic preserves kernel cell placement and saved category order. Summons keep
//! their sixteen summon-table rows; Enemy Skills keep their 24 cells in two columns. Items preserve battle inventory slot order
//! without reserving stock during navigation.
//!
//! Every list cell holds an entry, so the cursor can rest on any cell. A cell
//! without an action holds a [`SelectedAction::Empty`] entry, which draws
//! nothing and rejects confirmation with the error sound.

use super::state::CommandChoice;
use crate::{
    combatant::{
        party::PartyMember,
        status::StatusSet,
        support::{EnemySkills, SpellSupport},
        ActorId,
    },
    inventory::{BattleInventory, InventoryEntry},
    presentation::resources::SettledDisplay,
    turn::command::{BattleCommand, Slash},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_formats::{
    battle::action::{ConditionDisplay, TargetDefinition, TargetScope},
    common::text::Character,
    ItemId, LimitLevel, MagicId, MateriaAbility, SummonId,
};
use lifestream_state::MagicOrder;

/// Identifies an action selected before recipient confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SelectedAction {
    /// Selects the acting character's weapon mechanics.
    Attack,
    /// Selects the Steal command's weapon targeting.
    Steal,
    /// Selects the Sense command's weapon targeting.
    Sense,
    /// Selects the Morph command's weapon mechanics.
    Morph,
    /// Selects the Deathblow command's weapon mechanics.
    Deathblow,
    /// Selects the Manipulate command's control attempt.
    Manipulate,
    /// Selects a Slash-All family command's weapon mechanics.
    Slash(
        /// Selected family member.
        Slash,
    ),
    /// Selects a Coin throwing a chosen gil amount.
    Coin {
        /// Gil chosen in the Gil Toss window.
        amount: u32,
    },
    /// Selects the Mug command's weapon mechanics.
    Mug,
    /// Selects Mime; the cursor rests on the acting character and cannot move.
    Mime,
    /// Selects a learned kernel spell.
    Magic {
        /// Loadout-owned spell identity rechecked at submission.
        ability: MagicId,
    },
    /// Selects a learned Limit attack of the selected level.
    Limit {
        /// Limit attack identity from `0x80` through `0xb7`, rechecked at submission.
        attack: u16,
    },
    /// Selects a learned Enemy Skill.
    EnemySkill {
        /// Zero-based skill index from 0 through 23, rechecked at submission.
        skill: u8,
    },
    /// Selects a learned summon.
    Summon {
        /// Loadout-owned summon identity rechecked at submission.
        summon: SummonId,
    },
    /// Selects a Manipulate-controlled enemy's attack.
    Control {
        /// Scene attack identity rechecked at submission.
        attack: u16,
    },
    /// Selects a throwable weapon from the inventory.
    Throw {
        /// Inventory-owned weapon identity rechecked at submission.
        item: ItemId,
    },
    /// Selects an available battle item.
    Item {
        /// Inventory-owned item identity rechecked at submission.
        item: ItemId,
        /// Inventory slot of the list cell; the first W-Item pick takes its unit from it.
        slot: usize,
    },
    /// Marks a list cell without an action, such as a hole between spells or an empty inventory slot.
    ///
    /// The cursor can rest on it; it never reaches recipient selection.
    Empty {
        /// List family that owns the cell.
        choice: CommandChoice,
        /// Zero-based cell index in the list.
        cell: usize,
    },
}

impl SelectedAction {
    /// Selects the command family restored when recipient selection is cancelled.
    pub(super) fn choice(&self) -> CommandChoice {
        match self {
            Self::Attack => CommandChoice::Attack,
            Self::Steal => CommandChoice::Steal,
            Self::Sense => CommandChoice::Sense,
            Self::Morph => CommandChoice::Morph,
            Self::Deathblow => CommandChoice::Deathblow,
            Self::Manipulate => CommandChoice::Manipulate,
            Self::Slash(slash) => CommandChoice::Slash(*slash),
            Self::Coin { .. } => CommandChoice::Coin,
            Self::Mug => CommandChoice::Mug,
            Self::Mime => CommandChoice::Mime,
            Self::Magic { .. } => CommandChoice::Magic,
            Self::Summon { .. } => CommandChoice::Summon,
            Self::EnemySkill { .. } => CommandChoice::EnemySkill,
            Self::Limit { .. } => CommandChoice::Limit,
            Self::Item { .. } => CommandChoice::Item,
            Self::Throw { .. } => CommandChoice::Throw,
            Self::Control { .. } => CommandChoice::Control,
            Self::Empty { choice, .. } => choice.clone(),
        }
    }

    /// Reports whether the action comes from a Magic, Summon or Item list rather than a command cell.
    pub(super) fn listed(&self) -> bool {
        !matches!(
            self,
            Self::Attack
                | Self::Steal
                | Self::Sense
                | Self::Morph
                | Self::Deathblow
                | Self::Manipulate
                | Self::Slash(_)
                | Self::Coin { .. }
                | Self::Mug
                | Self::Mime
        )
    }

    /// Returns the party resource that the target-detail window lists while
    /// recipients are chosen for the action.
    ///
    /// Only Magic and Item entries open the window; their record selects HP, MP
    /// or statuses, or no window.
    pub(crate) fn condition(&self, catalog: &ItemCatalog) -> Option<ConditionDisplay> {
        let definition = match self {
            Self::Magic { ability } => catalog.kernel_action(u16::from(ability.raw()))?,
            Self::Item { item, .. } => catalog.item(item)?.battle_action.as_ref()?,
            _ => return None,
        };
        definition.presentation.condition
    }

    /// Builds an intent command from retained recipients and targeting mode.
    ///
    /// Returns `None` for an [`Self::Empty`] cell, which has no command.
    pub(super) fn command(
        &self,
        targets: Vec<ActorId>,
        scope: TargetScope,
    ) -> Option<BattleCommand> {
        Some(match self {
            Self::Attack => BattleCommand::Attack { targets },
            Self::Steal => BattleCommand::Steal { targets },
            Self::Sense => BattleCommand::Sense { targets },
            Self::Morph => BattleCommand::Morph { targets },
            Self::Deathblow => BattleCommand::Deathblow { targets },
            Self::Manipulate => BattleCommand::Manipulate { targets },
            Self::Coin { amount } => BattleCommand::Coin {
                amount: *amount,
                targets,
            },
            Self::Slash(slash) => BattleCommand::Slash {
                slash: *slash,
                targets,
                pass: 0,
            },
            Self::Mug => BattleCommand::Mug { targets },
            Self::Mime => BattleCommand::Mime,
            Self::Magic { ability } => BattleCommand::Magic {
                ability: *ability,
                scope,
                targets,
            },
            Self::Summon { summon } => BattleCommand::Summon {
                summon: *summon,
                targets,
            },
            Self::Limit { attack } => BattleCommand::Limit {
                attack: *attack,
                targets,
            },
            Self::EnemySkill { skill } => BattleCommand::EnemySkill {
                skill: *skill,
                targets,
            },
            Self::Control { attack } => BattleCommand::SceneAttack {
                attack: *attack,
                targets,
            },
            Self::Throw { item } => BattleCommand::Throw {
                item: item.clone(),
                targets,
            },
            Self::Item { item, .. } => BattleCommand::Item {
                item: item.clone(),
                targets,
                taken: false,
            },
            Self::Empty { .. } => return None,
        })
    }
}

/// Selects the resource preview displayed for a list entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EntryCost {
    /// Displays the loadout's effective casting cost in MP points.
    Mp {
        /// Loadout-owned cost in MP points.
        points: u16,
        /// Actor-owned remaining All uses sampled on the fixed projection tick.
        all: u8,
        /// Actor-owned remaining Quadra Magic uses sampled on the fixed projection tick.
        quadra: u8,
        /// Whether the list marks the spell as able to switch to group targeting.
        ///
        /// Set for Magic with remaining All uses, or with Quadra Magic uses
        /// and a toggleable target scope.
        group: bool,
    },
    /// Displays a summon's effective cost in MP points and its remaining battle uses.
    Summon {
        /// Loadout-owned cost in MP points.
        points: u16,
        /// Actor-owned remaining uses; [`UNLIMITED_USES`] shows the unlimited marker.
        uses: u8,
        /// Actor-owned remaining Quadra Magic uses sampled on the fixed projection tick.
        quadra: u8,
    },
    /// Displays inventory units available for submission, from zero through 99.
    Stock(
        /// Inventory-owned available item units, from zero through 99.
        u8,
    ),
    /// Displays no resource; a controlled enemy's attacks cost nothing to select.
    Free,
}

/// Retains a list entry for fixed selection and render-time presentation.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MenuEntry {
    /// Catalog-owned action identity retained until the next projection.
    pub action: SelectedAction,
    /// Catalog-owned encoded name consumed by the UI text renderer; empty for a [`SelectedAction::Empty`] cell.
    pub label: Vec<Character>,
    /// Live cost or available stock sampled on the fixed clock.
    pub cost: EntryCost,
    /// Live resource and status eligibility, rechecked before target confirmation.
    pub enabled: bool,
}

/// Retains list geometry and entry cells until the next fixed projection.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct MenuList {
    /// Projection-owned column count: three for Magic, two for Enemy Skill and one for Summon or Item; zero when absent.
    pub columns: usize,
    /// Projection-owned row-major cells.
    ///
    /// A cell without an action holds a [`SelectedAction::Empty`] entry; only a
    /// controlled enemy's attack list keeps `None` for an absent attack.
    pub cells: Vec<Option<MenuEntry>>,
}

/// Projects learned Magic cells using the action-end MP and settled statuses.
pub(super) fn magic(
    catalog: &ItemCatalog,
    member: &PartyMember,
    settled: &SettledDisplay,
    statuses: &StatusSet,
    order: &MagicOrder,
    support: Option<&SpellSupport>,
) -> MenuList {
    let learned = member
        .initial
        .abilities
        .iter()
        .filter_map(|entry| match &entry.id {
            MateriaAbility::Magic(id) => Some(*id),
            _ => None,
        })
        .collect::<Vec<_>>();
    let entry = |ability: MagicId| -> Option<MenuEntry> {
        let learned = member
            .initial
            .abilities
            .iter()
            .find(|entry| entry.id == MateriaAbility::Magic(ability))?;
        let label = catalog.magic_name(usize::from(ability.raw()))?;
        let definition = catalog.kernel_action(u16::from(ability.raw()))?;
        let enabled = settled.castable(statuses, learned.mp_cost, u16::from(ability.raw()));
        let spell = support
            .and_then(|support| support.spells.iter().find(|spell| spell.ability == ability));
        let all = spell.map_or(0, |spell| spell.all);
        let quadra = spell.map_or(0, |spell| spell.quadra);
        let toggles = matches!(
            &definition.targets,
            TargetDefinition::Selection(selection) if selection.toggle_scope
        );
        Some(MenuEntry {
            action: SelectedAction::Magic { ability },
            label: label.to_vec(),
            cost: EntryCost::Mp {
                points: learned.mp_cost,
                all,
                quadra,
                group: all > 0 || (toggles && quadra > 0),
            },
            enabled,
        })
    };
    let cells = catalog
        .magic_menu_cells(order, &learned)
        .into_iter()
        .enumerate()
        .map(|(cell, ability)| {
            Some(
                ability
                    .and_then(entry)
                    .unwrap_or_else(|| empty(CommandChoice::Magic, cell)),
            )
        })
        .collect();
    MenuList { columns: 3, cells }
}

/// Projects the sixteen summon rows; rows without a learned summon are [`SelectedAction::Empty`].
///
/// A summon without remaining uses is disabled.
pub(super) fn summons(
    catalog: &ItemCatalog,
    member: &PartyMember,
    settled: &SettledDisplay,
    statuses: &StatusSet,
    support: Option<&SpellSupport>,
) -> MenuList {
    let entry = |raw: u8| -> Option<MenuEntry> {
        let summon = SummonId::new(raw)?;
        let ability = MateriaAbility::Summon(summon);
        let learned = member
            .initial
            .abilities
            .iter()
            .find(|entry| entry.id == ability)?;
        // Battle text resolves summon names at offset 0x38 of the magic-name family.
        let label = catalog.magic_name(0x38 + usize::from(raw))?;
        catalog.kernel_action(0x38 + u16::from(raw))?;
        let summon_uses =
            support.and_then(|support| support.summons.iter().find(|uses| uses.summon == summon));
        let uses = summon_uses.map_or(0, |uses| uses.remaining);
        let quadra = summon_uses.map_or(0, |uses| uses.quadra);
        let enabled =
            uses > 0 && settled.castable(statuses, learned.mp_cost, 0x38 + u16::from(raw));
        Some(MenuEntry {
            action: SelectedAction::Summon { summon },
            label: label.to_vec(),
            cost: EntryCost::Summon {
                points: learned.mp_cost,
                uses,
                quadra,
            },
            enabled,
        })
    };
    let cells = (0..16u8)
        .map(|raw| {
            Some(entry(raw).unwrap_or_else(|| empty(CommandChoice::Summon, usize::from(raw))))
        })
        .collect();
    MenuList { columns: 1, cells }
}

/// Projects the learned Limit attacks of the selected level in their position order.
pub(super) fn limits(catalog: &ItemCatalog, member: &PartyMember, level: &LimitLevel) -> MenuList {
    MenuList {
        columns: 1,
        cells: catalog
            .learned_limit_attacks(&member.initial, level)
            .map(|(_, attack)| {
                Some(MenuEntry {
                    action: SelectedAction::Limit { attack: attack.id },
                    label: attack.name.clone(),
                    cost: EntryCost::Free,
                    enabled: true,
                })
            })
            .collect(),
    }
}

/// Projects the 24 Enemy Skill cells in two columns.
///
/// An unlearned skill's cell is [`SelectedAction::Empty`].
pub(super) fn enemy_skills(
    catalog: &ItemCatalog,
    skills: &EnemySkills,
    settled: &SettledDisplay,
    statuses: &StatusSet,
) -> MenuList {
    let cells = (0..24u8)
        .map(|skill| {
            if skills.listed & (1 << skill) == 0 {
                return Some(empty(CommandChoice::EnemySkill, usize::from(skill)));
            }
            // Enemy Skills use kernel attacks and names from 0x48.
            let attack = 0x48 + u16::from(skill);
            let label = catalog.magic_name(usize::from(attack))?;
            let definition = catalog.kernel_action(attack)?;
            let enabled = settled.castable(statuses, definition.mp_cost, attack);
            Some(MenuEntry {
                action: SelectedAction::EnemySkill { skill },
                label: label.to_vec(),
                cost: EntryCost::Mp {
                    points: definition.mp_cost,
                    all: 0,
                    quadra: 0,
                    group: false,
                },
                enabled,
            })
        })
        .collect();
    MenuList { columns: 2, cells }
}

/// Projects the battle inventory slots with their available quantities.
///
/// Items that cannot be used in battle draw gray and reject confirmation.
pub(super) fn items(catalog: &ItemCatalog, inventory: &BattleInventory) -> MenuList {
    inventory_list(inventory, CommandChoice::Item, |index, slot| {
        let item = slot.item.as_ref()?;
        let definition = catalog.item(item)?;
        Some(MenuEntry {
            action: SelectedAction::Item {
                item: item.clone(),
                slot: index,
            },
            label: definition.name.clone(),
            cost: EntryCost::Stock(slot.available),
            enabled: slot.available != 0
                && definition.usable_battle
                && definition.battle_action.is_some(),
        })
    })
}

/// Projects the battle inventory slots for Throw.
///
/// Items that cannot be thrown draw gray and reject confirmation. Throw
/// effects exist for weapons only, from identity `0x80`.
pub(super) fn throws(catalog: &ItemCatalog, inventory: &BattleInventory) -> MenuList {
    inventory_list(inventory, CommandChoice::Throw, |_, slot| {
        let item = slot.item.as_ref()?;
        let definition = catalog.item(item)?;
        Some(MenuEntry {
            action: SelectedAction::Throw { item: item.clone() },
            label: definition.name.clone(),
            cost: EntryCost::Stock(slot.available),
            enabled: slot.available != 0 && definition.throwable && item.raw() >= 0x80,
        })
    })
}

/// Projects inventory slots in slot order through `entry`.
///
/// The list ends at the last occupied slot, rounded up to an even row count of
/// at least six: `2 * max(3, (count + 1) / 2)` rows for `count` slots up to the
/// last occupied one. Empty slots, and slots `entry` rejects, are
/// [`SelectedAction::Empty`].
fn inventory_list(
    inventory: &BattleInventory,
    choice: CommandChoice,
    entry: impl Fn(usize, &InventoryEntry) -> Option<MenuEntry>,
) -> MenuList {
    let count = inventory
        .slots
        .iter()
        .rposition(|slot| slot.item.is_some())
        .map_or(0, |last| last + 1);
    let rows = 2 * count.div_ceil(2).max(3);
    MenuList {
        columns: 1,
        cells: (0..rows)
            .map(|cell| {
                Some(
                    inventory
                        .slots
                        .get(cell)
                        .and_then(|slot| entry(cell, slot))
                        .unwrap_or_else(|| empty(choice.clone(), cell)),
                )
            })
            .collect(),
    }
}

/// Builds the disabled, unlabeled entry of a list cell without an action.
fn empty(choice: CommandChoice, cell: usize) -> MenuEntry {
    MenuEntry {
        action: SelectedAction::Empty { choice, cell },
        label: Vec::new(),
        cost: EntryCost::Free,
        enabled: false,
    }
}
