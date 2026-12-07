//! Retains battle command, list and recipient focus on the scene root.
//!
//! Live projections refresh readiness, list availability and targets before input.
//! Submission emits an intent and retains focus until admission consumes it.
//! Navigation owns no resources; admission owns command and item reservations.

mod input;
mod memory;
mod target;

pub(crate) use input::apply;
pub(crate) use memory::CursorMemory;
/// Supplies focused recipient groups and mode availability to input and rendering.
pub(crate) use target::{GroupKey, GroupMoves, TargetChoices, TargetDirection, TargetGroup};

use super::{
    catalog::{MenuEntry, MenuList, SelectedAction},
    reels::ReelSpin,
    slots::SlotSpin,
};
use crate::{
    combatant::ActorId,
    turn::command::{LimitReel, Slash},
};

use bevy::prelude::*;
use lifestream_formats::{battle::action::TargetScope, ItemId};

/// Selects an implemented ordinary battle command family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommandChoice {
    /// Command 0x01 selects the acting character's weapon attack and a recipient.
    Attack,
    /// Command 0x02 selects a learned spell before choosing its recipient.
    Magic,
    /// Command 0x03 selects a learned summon before choosing its recipients.
    Summon,
    /// Command 0x04 selects an available item before choosing its recipient.
    Item,
    /// Command 0x05 attempts to steal from a recipient without a list.
    Steal,
    /// Command 0x06 reports a recipient's level, HP, MP and weaknesses without a list.
    Sense,
    /// Command 0x07 throws a chosen gil amount at the enemy group.
    Coin,
    /// Command 0x08 selects a throwable weapon before choosing its recipient.
    Throw,
    /// Command 0x09 attacks with reduced damage and turns a killed enemy into an item.
    Morph,
    /// Command 0x0a attacks with reduced accuracy and a forced critical hit.
    Deathblow,
    /// Command 0x0b attempts to take control of a recipient enemy without a list.
    Manipulate,
    /// Commands 0x18 through 0x1b replace Attack with a Slash-All family command.
    Slash(
        /// Selected family member.
        Slash,
    ),
    /// Command 0x0c replays the party's last action without a target.
    Mime,
    /// Command 0x0d selects a learned Enemy Skill before choosing its recipient.
    EnemySkill,
    /// Command 0x14 replaces the first command while the Limit gauge is full and selects a learned Limit.
    Limit,
    /// Command 0x20 selects an attack of the enemy that the actor controls through Manipulate.
    Control,
    /// Command 0x15 chooses two spells in a turn.
    DoubleMagic,
    /// Command 0x16 chooses two summons in a turn.
    DoubleSummon,
    /// Command 0x17 chooses two items in a turn.
    DoubleItem,
    /// Command 0x11 attacks with the weapon and attempts to steal from the recipient.
    Mug,
    /// Command 0x12 switches the actor's row; Left from the grid's first column selects it.
    Change {
        /// Grid cell, `column * 4 + row`, that Left left; Change's window opens beside
        /// its row and Right or Cancel returns to it.
        cell: usize,
    },
    /// Command 0x13 enables physical damage reduction through admission; Right from the grid's last column selects it.
    Defend {
        /// Grid cell, `column * 4 + row`, that Right left; Defend's window opens beside
        /// its row and Left or Cancel returns to it.
        cell: usize,
    },
}

impl CommandChoice {
    /// Returns the double command whose list this single list command shares.
    pub(crate) fn doubled(&self) -> Self {
        match self {
            Self::Magic => Self::DoubleMagic,
            Self::Summon => Self::DoubleSummon,
            Self::Item => Self::DoubleItem,
            other => other.clone(),
        }
    }

    /// Returns the kernel command byte that names the choice and selects its mechanics.
    pub(crate) fn id(&self) -> u8 {
        match self {
            Self::Attack => 0x01,
            Self::Magic => 0x02,
            Self::Summon => 0x03,
            Self::Item => 0x04,
            Self::Steal => 0x05,
            Self::Sense => 0x06,
            Self::Coin => 0x07,
            Self::Throw => 0x08,
            Self::Morph => 0x09,
            Self::Deathblow => 0x0a,
            Self::Manipulate => 0x0b,
            Self::Slash(slash) => slash.command(),
            Self::Mime => 0x0c,
            Self::EnemySkill => 0x0d,
            Self::Limit => 0x14,
            Self::Control => 0x20,
            Self::DoubleMagic => 0x15,
            Self::DoubleSummon => 0x16,
            Self::DoubleItem => 0x17,
            Self::Mug => 0x11,
            Self::Change { .. } => 0x12,
            Self::Defend { .. } => 0x13,
        }
    }
}

/// Changes battle item stock that a menu input makes before any command exists.
///
/// The menu step applies them to [`BattleInventory`](crate::inventory::BattleInventory)
/// after the input, before the next projection.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StockChange {
    /// The first W-Item pick takes a unit out of its slot.
    Take {
        /// Inventory slot of the picked list cell.
        slot: usize,
    },
    /// Cancelling the second W-Item pick's recipient selection gives a unit to the first pick's slot.
    Gift {
        /// Inventory slot of the first pick.
        slot: usize,
        /// Item of the first pick, placed in the slot when it is empty.
        item: ItemId,
    },
}

/// Tracks the two selections of a double command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Double {
    /// Selects the first action.
    First,
    /// Selects the second action; confirmation submits both in order.
    Second {
        /// First confirmed action.
        action: SelectedAction,
        /// First confirmed recipients in selection order.
        targets: Vec<ActorId>,
        /// First confirmed targeting mode.
        scope: TargetScope,
    },
}

/// Describes semantic navigation consumed by battle selection.
#[derive(Clone, Debug)]
pub(crate) enum MenuAction {
    /// Moves toward the previous command, list row or target.
    Previous,
    /// Moves toward the next command, list row or target.
    Next,
    /// Moves toward the previous list column or target.
    Left,
    /// Moves toward the next list column or target.
    Right,
    /// Confirms the current command, list entry or target.
    Confirm,
    /// Returns to the preceding selection stage; the command window ignores it.
    Cancel,
    /// Selects the next ready player-controlled actor.
    Switch,
    /// Toggles the saved battle context-help preference.
    Help,
    /// Toggles the saved display of target labels above targetable enemies.
    TargetLabels,
    /// Switches between individual and group targeting when the action permits it.
    ToggleScope,
    /// Moves a paged list view three rows up.
    PagePrevious,
    /// Moves a paged list view three rows down.
    PageNext,
    /// Moves the recipient during recipient selection; the direction is absent
    /// when opposite directions are pressed together.
    Aim(Option<TargetDirection>),
}

/// Owns command selection until submission or battle teardown.
///
/// Fixed menu execution updates focus from semantic input. Admission owns costs,
/// readiness and queue ownership. Rendering consumes focus between fixed ticks.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuState {
    /// Waits for an eligible player actor to become ready.
    #[default]
    Idle,
    /// Selects a command for a ready actor.
    Commands {
        /// Scene-owned actor identity retained while readiness permits selection.
        actor: ActorId,
        /// Input-selected command retained until navigation or actor replacement.
        choice: CommandChoice,
    },
    /// Selects a Magic or Item entry before recipient selection.
    List {
        /// Scene-owned ready actor supplying ability and resource availability.
        actor: ActorId,
        /// Input-selected action retained while its projected list entry exists.
        action: SelectedAction,
        /// Double-command stage; absent for single actions.
        double: Option<Double>,
    },
    /// Chooses the gil amount a Coin throws before recipient selection.
    Gil {
        /// Scene-owned ready actor throwing the gil.
        actor: ActorId,
        /// Input-selected gil, kept within zero and the smaller of 600000 and the party's gil.
        amount: u32,
    },
    /// Selects a recipient using the chosen action's targeting rules.
    Targets {
        /// Scene-owned ready actor supplying the selected action's mechanics.
        actor: ActorId,
        /// Input-selected action retained until cancellation or submission.
        action: SelectedAction,
        /// Input-selected recipient checked against each live projection.
        target: ActorId,
        /// Input-selected individual or group mode, refreshed when availability changes.
        scope: TargetScope,
        /// Double-command stage; absent for single actions.
        double: Option<Double>,
    },
    /// Spins Tifa's Limit reels until every reel stops and confirmation submits them.
    Reels {
        /// Scene-owned ready actor using the Limit.
        actor: ActorId,
        /// Menu-owned counters and stops, paired in order with [`MenuChoices::reels`].
        spin: ReelSpin,
    },
    /// Spins Cait Sith's Slots until every reel stops and confirmation submits them.
    Slots {
        /// Scene-owned ready actor using the Limit.
        actor: ActorId,
        /// Menu-owned counters, stops and assist.
        spin: SlotSpin,
    },
    /// Waits for fixed admission to consume the submitted intent.
    Submitted {
        /// Scene-owned selecting actor retained until admission consumes its intent.
        actor: ActorId,
        /// Input-selected command restored if readiness remains after rejection.
        choice: CommandChoice,
    },
}

/// Retains live menu choices for selection and presentation until the next fixed projection.
#[derive(Component)]
pub(crate) struct MenuChoices {
    /// Projection-owned ready player identities in readiness order.
    pub ready: Vec<ActorId>,
    /// Loadout-owned command cells in grid order: four rows per column, then the next column.
    ///
    /// Empty cells and unimplemented commands are `None`; Item always sits in the
    /// fourth row of the first column. Defend is not a grid cell; Right from the
    /// last column selects it.
    pub commands: Vec<Option<CommandChoice>>,
    /// Projection-owned commands of [`Self::commands`] that draw gray and reject confirmation.
    ///
    /// Rows after the first are disabled when:
    /// - Magic, Summon, Enemy Skill and their W- variants have no castable list entry;
    /// - Battle Square's Item seal applies to Item and W-Item for the rest of the battle;
    /// - the actor is a frog, for every row except Magic, W-Magic, Item and W-Item.
    pub disabled_commands: Vec<CommandChoice>,
    /// Catalog-owned cells with live resource availability for the focused family.
    pub list: MenuList,
    /// Projection-owned recipients, preferred side first then AI lane order.
    pub targets: TargetChoices,
    /// Party gil read from persistent memory during projection.
    pub gil: u32,
    /// Projection-owned reels of the focused actor's Limit; empty unless the actor is Tifa.
    pub reels: Vec<LimitReel>,
    /// Projection-owned Limit attack that opens Cait Sith's Slots at the selected level.
    pub slots: Option<u16>,
    /// Play time in whole seconds read from persistent memory during projection.
    pub seconds: u32,
    /// Formation layout lets Change switch rows; otherwise Change draws gray and rejects confirmation.
    pub row_change: bool,
}

/// Stores the first visible row of the open battle list.
///
/// [`spawn`](crate::menu::spawn) installs it on the scene root beside
/// [`MenuState`]. Menu selection sets it to the initial or remembered row when a
/// list opens, list navigation moves it, and [`ListScroll::reveal`] keeps the
/// focused row in the three visible rows. Recipient selection keeps it, so a
/// list shows the same rows when focus returns to it. List presentation reads it.
#[derive(Component, Default)]
pub(crate) struct ListScroll {
    /// First visible row, counted from the list's first row.
    pub first: usize,
}

impl ListScroll {
    /// Moves the view so that the focused list row is visible and the view stays within the list.
    ///
    /// `choices` must be projected for `state`. Other states leave the view unchanged.
    pub(crate) fn reveal(&mut self, state: &MenuState, choices: &MenuChoices) {
        let (MenuState::List { action, .. } | MenuState::Targets { action, .. }) = state else {
            return;
        };
        let columns = choices.list.columns.max(1);
        let Some(index) = choices
            .list
            .cells
            .iter()
            .position(|cell| cell.as_ref().is_some_and(|entry| entry.action == *action))
        else {
            return;
        };
        let row = index / columns;
        let last_first = (choices.list.cells.len() / columns).saturating_sub(3);
        self.first = self.first.clamp(row.saturating_sub(2), row).min(last_first);
    }
}

/// Refreshes focus from live choices and permits input after submission is consumed.
pub(crate) fn reconcile(state: &mut MenuState, choices: &MenuChoices, pending: bool) -> bool {
    match state {
        MenuState::Submitted { .. } if pending => return false,
        MenuState::Submitted { actor, choice } if choices.ready.contains(actor) => {
            *state = MenuState::Commands {
                actor: *actor,
                choice: choice.clone(),
            };
        }
        MenuState::Submitted { .. } => *state = MenuState::Idle,
        MenuState::Commands { actor, .. }
        | MenuState::List { actor, .. }
        | MenuState::Gil { actor, .. }
        | MenuState::Targets { actor, .. }
        | MenuState::Reels { actor, .. }
        | MenuState::Slots { actor, .. }
            if !choices.ready.contains(actor) =>
        {
            *state = MenuState::Idle
        }
        _ => {}
    }
    match state {
        MenuState::Commands { actor, choice }
            if !matches!(
                choice,
                CommandChoice::Change { .. } | CommandChoice::Defend { .. }
            ) && !choices
                .commands
                .iter()
                .flatten()
                .any(|entry| entry == choice) =>
        {
            // The Throw list opened from Coin's Throw phase returns to the Coin cell.
            if matches!(choice, CommandChoice::Throw)
                && choices
                    .commands
                    .iter()
                    .flatten()
                    .any(|entry| *entry == CommandChoice::Coin)
            {
                *choice = CommandChoice::Coin;
            } else if let Some(first) = choices.commands.iter().flatten().next() {
                *choice = first.clone();
            } else if let Some(entry) = control_entry(choices) {
                // Switching to a manipulator opens the controlled enemy's attacks.
                *state = MenuState::List {
                    actor: *actor,
                    action: entry.action.clone(),
                    double: None,
                };
            } else {
                *state = MenuState::Idle;
            }
        }
        MenuState::List {
            actor,
            action,
            double,
        }
        | MenuState::Targets {
            actor,
            action,
            double,
            ..
        } if action.listed()
            && !choices
                .list
                .cells
                .iter()
                .flatten()
                .any(|entry| entry.action == *action) =>
        {
            *state = if let Some(entry) = choices.list.cells.iter().flatten().next() {
                MenuState::List {
                    actor: *actor,
                    action: entry.action.clone(),
                    double: double.clone(),
                }
            } else {
                MenuState::Commands {
                    actor: *actor,
                    choice: action.choice(),
                }
            };
        }
        MenuState::Targets {
            actor,
            action,
            double,
            ..
        } if action.listed()
            && !choices
                .list
                .cells
                .iter()
                .flatten()
                .any(|entry| entry.action == *action && entry.enabled) =>
        {
            *state = MenuState::List {
                actor: *actor,
                action: action.clone(),
                double: double.clone(),
            };
        }
        MenuState::Targets {
            actor,
            action,
            target,
            scope,
            double,
        } if !choices.targets.actors.contains(target) => {
            *state = if let Some(target) = choices.targets.actors.first() {
                MenuState::Targets {
                    actor: *actor,
                    action: action.clone(),
                    target: *target,
                    scope: *scope,
                    double: double.clone(),
                }
            } else if !action.listed() {
                MenuState::Commands {
                    actor: *actor,
                    choice: action.choice(),
                }
            } else {
                MenuState::List {
                    actor: *actor,
                    action: action.clone(),
                    double: double.clone(),
                }
            };
        }
        _ => {}
    }
    if let MenuState::Targets { scope, .. } = state {
        if !choices.targets.toggle_scope {
            *scope = choices.targets.default_scope;
        }
    }
    if matches!(state, MenuState::Idle) {
        if let (Some(actor), Some(choice)) = (
            choices.ready.first(),
            choices.commands.iter().flatten().next(),
        ) {
            *state = MenuState::Commands {
                actor: *actor,
                choice: choice.clone(),
            };
        } else if let (Some(actor), Some(entry)) = (choices.ready.first(), control_entry(choices)) {
            // A manipulator's turn opens the controlled enemy's attacks without a command window.
            *state = MenuState::List {
                actor: *actor,
                action: entry.action.clone(),
                double: None,
            };
        }
    }
    true
}

/// Returns the first controlled-enemy attack of a manipulator's projected list.
fn control_entry(choices: &MenuChoices) -> Option<&MenuEntry> {
    choices
        .list
        .cells
        .iter()
        .flatten()
        .find(|entry| matches!(entry.action, SelectedAction::Control { .. }))
}
