//! Applies menu navigation and emits commands after recipient confirmation.
//!
//! Lists retain unavailable entries for presentation while confirmation checks
//! their current eligibility. Item selection reserves no stock, except the first
//! W-Item pick, which takes its unit at once; cancelling the second pick's
//! recipient selection gives a unit back to that slot (see
//! [`StockChange`]). Submission waits for ordinary admission. The
//! battle lock refuses recipient confirmation and leaves the recipient focus
//! unchanged; other menu input stays available.
//!
//! # Sounds
//!
//! Each input selects its sound here; the menu system plays it.
//!
//! | Event | Sound |
//! | --- | --- |
//! | Cursor move, accepted confirmation, actor switch, target scope toggle | 1 |
//! | Rejected confirmation, recipient confirmation under the battle lock | 3 |
//! | Cancellation | 4 (none for the controlled enemy's list) |
//! | Reel or Slots window opens | `0x1d3` loop on channel 4 |
//! | Last reel stops | `0x1e3` on channel 4, which ends the loop |
//! | Reel or Slots cancellation | 4 on channel 4, which ends the loop |
//!
//! Gil amount changes and its confirmation are silent, and so is the first
//! confirmation of a double command.

use super::{
    target::{self, GroupMoves, TargetDirection},
    CommandChoice, Double, MenuAction, MenuChoices, MenuState, StockChange,
};
use crate::{
    action::coin,
    combatant::ActorId,
    menu::{catalog::SelectedAction, hud::command_columns, reels::ReelSpin, slots::SlotSpin},
    turn::command::{BattleCommand, PlayerIntent, ReelStrike},
};
use lifestream_media::audio::{PlaySound, SoundEffect};

use bevy::math::IVec2;
use lifestream_formats::battle::action::TargetScope;
use lifestream_types::{SoundChannel, SoundPan};

/// Builds a centered channel-4 request for reel sound `sound`.
///
/// The reel spin loop, its stop and the reel cancellation share channel 4, so each
/// new request ends the sound before it.
fn reel(sound: u16) -> PlaySound {
    PlaySound {
        sound_id: SoundEffect::Id(sound),
        channel: SoundChannel::Channel4,
        pan: SoundPan::center(),
    }
}

/// Wraps an index through a nonempty list with checked signed arithmetic.
fn navigate(length: usize, index: usize, step: isize) -> Option<usize> {
    let length = isize::try_from(length).ok()?;
    if length == 0 {
        return None;
    }
    let index = isize::try_from(index)
        .ok()?
        .checked_add(step)?
        .rem_euclid(length);
    usize::try_from(index).ok()
}

/// Moves the cursor of a paged list and returns the new cell index and whether the move sounds.
///
/// `cells` is the cell count and `columns` the column count of the row-major
/// grid; `index` is the focused cell
/// and `first` the first visible row, which the move updates. Three rows are
/// visible:
///
/// | Input | Effect |
/// | --- | --- |
/// | Up, Down | Moves the row; at the top or bottom visible row the view scrolls one row. No sound at either end of the list. |
/// | Left, Right | Moves the column; Left from the first column goes to the last column of the previous row, Right from the last column to the first column of the next row, scrolling at the view edge. No move or sound on the first or last cell. |
/// | Page Up, Page Down | Moves the view three rows and keeps the cursor's visible row and column. A move that the list end clamps is silent. |
fn select_cell(
    columns: usize,
    cells: usize,
    index: usize,
    first: &mut usize,
    input: &MenuAction,
) -> (usize, bool) {
    let columns = columns.max(1);
    let rows = cells / columns;
    let visible = rows.min(3);
    let last_first = rows - visible;
    let mut column = index % columns;
    let mut row = (index / columns)
        .saturating_sub(*first)
        .min(visible.saturating_sub(1));
    let sound = match input {
        MenuAction::Previous if row > 0 => {
            row -= 1;
            true
        }
        MenuAction::Previous if *first > 0 => {
            *first -= 1;
            true
        }
        MenuAction::Next if row + 1 < visible => {
            row += 1;
            true
        }
        MenuAction::Next if *first < last_first => {
            *first += 1;
            true
        }
        MenuAction::Left if column > 0 => {
            column -= 1;
            true
        }
        MenuAction::Left if row > 0 || *first > 0 => {
            column = columns - 1;
            if row > 0 {
                row -= 1;
            } else {
                *first -= 1;
            }
            true
        }
        MenuAction::Right if column + 1 < columns => {
            column += 1;
            true
        }
        MenuAction::Right if row + 1 < visible || *first < last_first => {
            column = 0;
            if row + 1 < visible {
                row += 1;
            } else {
                *first += 1;
            }
            true
        }
        MenuAction::PageNext if *first + 3 <= last_first => {
            *first += 3;
            true
        }
        MenuAction::PageNext => {
            *first = last_first;
            false
        }
        MenuAction::PagePrevious if *first >= 3 => {
            *first -= 3;
            true
        }
        MenuAction::PagePrevious => {
            *first = 0;
            false
        }
        _ => false,
    };
    ((*first + row) * columns + column, sound)
}

/// Applies navigation and transfers focus before returning confirmed intents.
///
/// A double command returns both intents together after its second confirmation;
/// the second intent follows the first under the same readiness. `locked` is
/// [`TimerHolds::battle_locked`](crate::turn::clock::TimerHolds::battle_locked)
/// at the input; it refuses recipient confirmation. `positions` holds the
/// latched actor screen positions that directional recipient selection reads.
/// The input's sounds are appended to `sounds` and its item stock changes to `stock`.
/// `coin_throws` reports the Throw phase of the Coin command, in which Coin opens
/// the Throw list instead of the Gil Toss window. `first` is the first visible
/// row of the open list ([`ListScroll`](super::ListScroll)), which list
/// navigation moves.
pub(crate) fn apply(
    state: &mut MenuState,
    choices: &MenuChoices,
    input: &MenuAction,
    locked: bool,
    coin_throws: bool,
    first: &mut usize,
    positions: &[(ActorId, IVec2)],
    sounds: &mut Vec<PlaySound>,
    stock: &mut Vec<StockChange>,
) -> Vec<PlayerIntent> {
    let actor = match state {
        MenuState::Commands { actor, .. }
        | MenuState::List { actor, .. }
        | MenuState::Gil { actor, .. }
        | MenuState::Targets { actor, .. }
        | MenuState::Reels { actor, .. }
        | MenuState::Slots { actor, .. } => *actor,
        _ => return Vec::new(),
    };
    if let MenuState::Commands { choice, .. } = state {
        // Defend's window to the right of the grid returns to the cell it left on Left or Cancel.
        if let CommandChoice::Defend { cell } = *choice {
            if matches!(input, MenuAction::Left | MenuAction::Cancel) {
                if let Some(Some(command)) = choices.commands.get(cell) {
                    *choice = command.clone();
                }
                sounds.push(PlaySound::menu(SoundEffect::Back));
                return Vec::new();
            }
        }
        // Change's window to the left of the grid returns to the cell it left on Right or Cancel.
        if let CommandChoice::Change { cell } = *choice {
            match input {
                MenuAction::Right | MenuAction::Cancel => {
                    if let Some(Some(command)) = choices.commands.get(cell) {
                        *choice = command.clone();
                    }
                    sounds.push(PlaySound::menu(SoundEffect::Back));
                }
                // Layouts that keep rows refuse the command.
                MenuAction::Confirm if !choices.row_change => {
                    sounds.push(PlaySound::menu(SoundEffect::Error));
                }
                MenuAction::Confirm => {
                    *state = MenuState::Submitted {
                        actor,
                        choice: CommandChoice::Change { cell },
                    };
                    sounds.push(PlaySound::menu(SoundEffect::Cursor));
                    return vec![PlayerIntent {
                        actor,
                        command: BattleCommand::Change,
                        follow: false,
                    }];
                }
                _ => {}
            }
            return Vec::new();
        }
    }
    // Tifa's reels and Cait Sith's Slots ignore the switch until they finish.
    if matches!(input, MenuAction::Switch)
        && matches!(state, MenuState::Reels { .. } | MenuState::Slots { .. })
    {
        return Vec::new();
    }
    // The command window ignores Cancel and plays no sound.
    if matches!(input, MenuAction::Cancel) && matches!(state, MenuState::Commands { .. }) {
        return Vec::new();
    }
    if matches!(input, MenuAction::Switch) {
        // The switch sounds from the command window and the controlled enemy's list.
        if matches!(
            state,
            MenuState::Commands { .. }
                | MenuState::List {
                    action: SelectedAction::Control { .. },
                    ..
                }
        ) {
            sounds.push(PlaySound::menu(SoundEffect::Cursor));
        }
        if let Some(next) = choices
            .ready
            .iter()
            .position(|value| *value == actor)
            .and_then(|index| navigate(choices.ready.len(), index, 1))
            .and_then(|index| choices.ready.get(index))
        {
            // Without another ready actor the same actor goes to the back of
            // the queue: its command window closes and opens again.
            *state = if *next == actor {
                MenuState::Idle
            } else {
                MenuState::Commands {
                    actor: *next,
                    choice: CommandChoice::Attack,
                }
            };
        }
        return Vec::new();
    }
    let direction = match input {
        MenuAction::Previous | MenuAction::Left => -1,
        _ => 1,
    };
    let commands_confirm =
        matches!(input, MenuAction::Confirm) && matches!(state, MenuState::Commands { .. });
    match state {
        MenuState::Commands { choice, .. } => match input {
            MenuAction::Previous | MenuAction::Next | MenuAction::Left | MenuAction::Right
                if !matches!(
                    choice,
                    CommandChoice::Change { .. } | CommandChoice::Defend { .. }
                ) =>
            {
                let Some(index) = choices
                    .commands
                    .iter()
                    .position(|value| value.as_ref() == Some(choice))
                else {
                    return Vec::new();
                };
                let columns = command_columns(&choices.commands);
                let (start_column, mut row) = (index / 4, index % 4);
                let mut column = start_column;
                let (rows_step, columns_step) = match input {
                    MenuAction::Previous => (3, 0),
                    MenuAction::Next => (1, 0),
                    MenuAction::Left => (0, columns - 1),
                    _ => (0, 1),
                };
                // Rows wrap; columns clamp at the grid edges.
                match input {
                    MenuAction::Previous | MenuAction::Next => row = (row + rows_step) % 4,
                    MenuAction::Left => column = column.saturating_sub(1),
                    _ => column = (column + 1).min(columns - 1),
                }
                // An empty cell repeats the move, wrapping rows and columns, until a
                // command is found; the original gives up after 20 repeats.
                for _ in 0..20 {
                    if choices
                        .commands
                        .get(column * 4 + row)
                        .is_some_and(Option::is_some)
                    {
                        break;
                    }
                    row = (row + rows_step) % 4;
                    column = (column + columns_step) % columns;
                }
                // Left or Right that ends in the starting column opens Change or Defend,
                // also when an empty cell wrapped the move back.
                // The empty-cell repeat keeps the row, so the window opens beside the
                // starting cell, where Cancel returns.
                if column == start_column && matches!(input, MenuAction::Left) {
                    *choice = CommandChoice::Change { cell: index };
                } else if column == start_column && matches!(input, MenuAction::Right) {
                    *choice = CommandChoice::Defend { cell: index };
                } else if let Some(Some(next)) = choices.commands.get(column * 4 + row) {
                    *choice = next.clone();
                }
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
            }
            // A disabled command stays selected, so the rejection sound plays below.
            MenuAction::Confirm if choices.disabled_commands.contains(choice) => {}
            MenuAction::Confirm => match choice {
                CommandChoice::Attack
                | CommandChoice::Steal
                | CommandChoice::Sense
                | CommandChoice::Morph
                | CommandChoice::Deathblow
                | CommandChoice::Manipulate
                | CommandChoice::Slash(_)
                | CommandChoice::Mug => {
                    if let Some(target) = choices.targets.actors.first() {
                        *state = MenuState::Targets {
                            double: None,
                            actor,
                            action: match choice {
                                CommandChoice::Steal => SelectedAction::Steal,
                                CommandChoice::Sense => SelectedAction::Sense,
                                CommandChoice::Morph => SelectedAction::Morph,
                                CommandChoice::Deathblow => SelectedAction::Deathblow,
                                CommandChoice::Manipulate => SelectedAction::Manipulate,
                                CommandChoice::Slash(slash) => SelectedAction::Slash(*slash),
                                CommandChoice::Mug => SelectedAction::Mug,
                                _ => SelectedAction::Attack,
                            },
                            target: *target,
                            scope: choices.targets.default_scope,
                        };
                    }
                }
                CommandChoice::Coin if coin_throws => {
                    if let Some(entry) = choices.list.cells.iter().flatten().next() {
                        *state = MenuState::List {
                            actor,
                            action: entry.action.clone(),
                            double: None,
                        };
                    }
                }
                CommandChoice::Coin => {
                    *state = MenuState::Gil { actor, amount: 0 };
                }
                // Cait Sith's second-level Limit opens the Slots instead of the Limit list.
                CommandChoice::Limit if choices.slots.is_some() => {
                    *state = MenuState::Slots {
                        actor,
                        spin: SlotSpin::new(),
                    };
                    sounds.push(reel(0x1d3));
                }
                // Tifa's Limit opens the reel window instead of the Limit list.
                CommandChoice::Limit if !choices.reels.is_empty() => {
                    *state = MenuState::Reels {
                        actor,
                        spin: ReelSpin::new(choices.reels.len()),
                    };
                    sounds.push(reel(0x1d3));
                }
                CommandChoice::Control => {}
                CommandChoice::Magic
                | CommandChoice::Summon
                | CommandChoice::EnemySkill
                | CommandChoice::Limit
                | CommandChoice::Item
                | CommandChoice::Throw
                | CommandChoice::DoubleMagic
                | CommandChoice::DoubleSummon
                | CommandChoice::DoubleItem => {
                    if let Some(entry) = choices.list.cells.iter().flatten().next() {
                        let double = matches!(
                            choice,
                            CommandChoice::DoubleMagic
                                | CommandChoice::DoubleSummon
                                | CommandChoice::DoubleItem
                        )
                        .then_some(Double::First);
                        *state = MenuState::List {
                            actor,
                            action: entry.action.clone(),
                            double,
                        };
                    }
                }
                // Change's window handles its own confirmation above.
                CommandChoice::Change { .. } => {}
                // Mime opens recipient selection with the cursor fixed on the actor.
                CommandChoice::Mime => {
                    *state = MenuState::Targets {
                        double: None,
                        target: actor,
                        actor,
                        action: SelectedAction::Mime,
                        scope: TargetScope::Individual,
                    };
                }
                CommandChoice::Defend { .. } => {
                    *state = MenuState::Submitted {
                        actor,
                        choice: choice.clone(),
                    };
                    sounds.push(PlaySound::menu(SoundEffect::Cursor));
                    return vec![PlayerIntent {
                        actor,
                        command: BattleCommand::Defend,
                        follow: false,
                    }];
                }
            },
            _ => {}
        },
        MenuState::Slots { spin, .. } => match input {
            // The Slots close only before the first reel stops.
            MenuAction::Cancel if spin.stopped == 0 => {
                *state = MenuState::Commands {
                    actor,
                    choice: CommandChoice::Limit,
                };
                // The original plays this on the system channel and leaves the spin
                // loop running; channel 4 ends the loop.
                sounds.push(reel(4));
            }
            MenuAction::Confirm if spin.finished() => {
                let Some(attack) = choices.slots else {
                    return Vec::new();
                };
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
                let symbols = spin.symbols();
                *state = MenuState::Submitted {
                    actor,
                    choice: CommandChoice::Limit,
                };
                return vec![PlayerIntent {
                    actor,
                    command: BattleCommand::Slots {
                        attack,
                        symbols,
                        summon: None,
                    },
                    follow: false,
                }];
            }
            MenuAction::Confirm => {
                spin.stop(choices.seconds);
                if spin.finished() {
                    sounds.push(reel(0x1e3));
                }
            }
            _ => {}
        },
        MenuState::Reels { spin, .. } => match input {
            // The reels close only before the first stops.
            MenuAction::Cancel if spin.stopped == 0 => {
                *state = MenuState::Commands {
                    actor,
                    choice: CommandChoice::Limit,
                };
                sounds.push(reel(4));
            }
            MenuAction::Confirm if spin.finished() => {
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
                let candidates: Vec<_> =
                    choices.reels.iter().map(|value| value.candidate).collect();
                let strikes = ReelStrike::from_symbols(&choices.reels, &spin.symbols(&candidates));
                *state = MenuState::Submitted {
                    actor,
                    choice: CommandChoice::Limit,
                };
                return vec![PlayerIntent {
                    actor,
                    command: BattleCommand::Reels { strikes, pass: 0 },
                    follow: false,
                }];
            }
            MenuAction::Confirm => {
                spin.stop();
                if spin.finished() {
                    sounds.push(reel(0x1e3));
                }
            }
            _ => {}
        },
        MenuState::List { action, double, .. } => {
            match input {
                // The controlled enemy's attack list has no command window to return to.
                MenuAction::Cancel if matches!(action, SelectedAction::Control { .. }) => {}
                // Cancelling either list of a double command discards its first choice.
                MenuAction::Cancel => {
                    *state = MenuState::Commands {
                        actor,
                        choice: if double.is_some() {
                            action.choice().doubled()
                        } else {
                            action.choice()
                        },
                    };
                    sounds.push(PlaySound::menu(SoundEffect::Back));
                }
                MenuAction::Confirm => {
                    let enabled = choices
                        .list
                        .cells
                        .iter()
                        .flatten()
                        .any(|entry| entry.action == *action && entry.enabled);
                    match choices.targets.actors.first() {
                        Some(target) if enabled => {
                            *state = MenuState::Targets {
                                actor,
                                action: action.clone(),
                                target: *target,
                                scope: choices.targets.default_scope,
                                double: double.clone(),
                            };
                            sounds.push(PlaySound::menu(SoundEffect::Cursor));
                        }
                        _ => sounds.push(PlaySound::menu(SoundEffect::Error)),
                    }
                }
                // The Limit and Manipulate lists show every row: rows wrap and
                // there are no pages or columns to move to.
                MenuAction::Previous | MenuAction::Next
                    if matches!(
                        action.choice(),
                        CommandChoice::Limit | CommandChoice::Control
                    ) =>
                {
                    let Some(mut index) = choices.list.cells.iter().position(|entry| {
                        entry.as_ref().is_some_and(|entry| entry.action == *action)
                    }) else {
                        return Vec::new();
                    };
                    let previous = action.clone();
                    for _ in 0..choices.list.cells.len() {
                        let Some(next) = navigate(choices.list.cells.len(), index, direction)
                        else {
                            return Vec::new();
                        };
                        index = next;
                        if let Some(Some(entry)) = choices.list.cells.get(index) {
                            *action = entry.action.clone();
                            break;
                        }
                    }
                    if *action != previous {
                        sounds.push(PlaySound::menu(SoundEffect::Cursor));
                    }
                }
                MenuAction::Previous
                | MenuAction::Next
                | MenuAction::Left
                | MenuAction::Right
                | MenuAction::PagePrevious
                | MenuAction::PageNext
                    if !matches!(
                        action.choice(),
                        CommandChoice::Limit | CommandChoice::Control
                    ) =>
                {
                    let Some(index) = choices.list.cells.iter().position(|entry| {
                        entry.as_ref().is_some_and(|entry| entry.action == *action)
                    }) else {
                        return Vec::new();
                    };
                    let (index, sound) = select_cell(
                        choices.list.columns,
                        choices.list.cells.len(),
                        index,
                        first,
                        input,
                    );
                    if let Some(Some(entry)) = choices.list.cells.get(index) {
                        *action = entry.action.clone();
                    }
                    if sound {
                        sounds.push(PlaySound::menu(SoundEffect::Cursor));
                    }
                }
                _ => {}
            }
        }
        MenuState::Gil { amount, .. } => match input {
            MenuAction::Cancel => {
                *state = MenuState::Commands {
                    actor,
                    choice: CommandChoice::Coin,
                };
                sounds.push(PlaySound::menu(SoundEffect::Back));
            }
            MenuAction::Confirm => {
                if let Some(target) = choices.targets.actors.first() {
                    *state = MenuState::Targets {
                        actor,
                        action: SelectedAction::Coin { amount: *amount },
                        target: *target,
                        scope: choices.targets.default_scope,
                        double: None,
                    };
                }
            }
            MenuAction::Previous | MenuAction::Next | MenuAction::Left | MenuAction::Right => {
                // Up and Down step 10000 gil; Right and Left step 1000 gil.
                let step: i64 = match input {
                    MenuAction::Previous => 10000,
                    MenuAction::Next => -10000,
                    MenuAction::Right => 1000,
                    _ => -1000,
                };
                let limit = i64::from(coin::MAXIMUM_GIL.min(choices.gil));
                // The clamped value stays within u32 because the limit does.
                *amount = (i64::from(*amount) + step).clamp(0, limit) as u32;
            }
            _ => {}
        },
        MenuState::Targets {
            action,
            target,
            scope,
            double,
            ..
        } => match input {
            MenuAction::ToggleScope if choices.targets.toggle_scope => {
                *scope = match scope {
                    TargetScope::Individual => TargetScope::Group,
                    TargetScope::Group => TargetScope::Individual,
                };
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
            }
            MenuAction::Cancel => {
                sounds.push(PlaySound::menu(SoundEffect::Back));
                // The original gives the first W-Item pick's slot a unit here
                // and keeps the first pick, which duplicates items.
                if let Some(Double::Second {
                    action: SelectedAction::Item { item, slot },
                    ..
                }) = double
                {
                    stock.push(StockChange::Gift {
                        slot: *slot,
                        item: item.clone(),
                    });
                }
                *state = if let SelectedAction::Coin { amount } = action {
                    // Coin's recipient selection returns to its Gil Toss window.
                    MenuState::Gil {
                        actor,
                        amount: *amount,
                    }
                } else if !action.listed() {
                    MenuState::Commands {
                        actor,
                        choice: action.choice(),
                    }
                } else {
                    MenuState::List {
                        actor,
                        action: action.clone(),
                        double: double.clone(),
                    }
                }
            }
            MenuAction::Aim(aim) => {
                let next = match (scope, aim) {
                    (TargetScope::Individual, aim) => {
                        // Every direction sounds, also when the cursor cannot move.
                        sounds.push(PlaySound::menu(SoundEffect::Cursor));
                        aim.as_ref().and_then(|aim| {
                            target::directional_target(
                                target,
                                &choices.targets.actors,
                                positions,
                                aim,
                            )
                        })
                    }
                    // Group mode reads only Left and Right and moves whole groups.
                    (TargetScope::Group, Some(aim)) => {
                        let right = match aim {
                            TargetDirection::Right
                            | TargetDirection::UpRight
                            | TargetDirection::DownRight => Some(true),
                            TargetDirection::Left
                            | TargetDirection::UpLeft
                            | TargetDirection::DownLeft => Some(false),
                            TargetDirection::Up | TargetDirection::Down => None,
                        };
                        right.and_then(|right| {
                            // A selection of every actor ignores directions silently;
                            // other groups sound also when the group stays.
                            if choices.targets.moves != GroupMoves::All {
                                sounds.push(PlaySound::menu(SoundEffect::Cursor));
                            }
                            let current = choices
                                .targets
                                .groups
                                .iter()
                                .find(|group| group.focus == *target)?;
                            choices
                                .targets
                                .moves
                                .step(&current.key, right, &choices.targets.groups)
                        })
                    }
                    (TargetScope::Group, None) => None,
                };
                if let Some(next) = next {
                    *target = next;
                }
            }
            MenuAction::Previous | MenuAction::Next | MenuAction::Left | MenuAction::Right => {
                // Every direction sounds, also when the cursor cannot move.
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
                if let Some(next) = choices
                    .targets
                    .actors
                    .iter()
                    .position(|value| value == target)
                    .and_then(|index| navigate(choices.targets.actors.len(), index, direction))
                    .and_then(|index| choices.targets.actors.get(index))
                {
                    *target = *next;
                }
            }
            MenuAction::Confirm if locked => {
                sounds.push(PlaySound::menu(SoundEffect::Error));
            }
            MenuAction::Confirm => {
                let targets = if matches!(scope, TargetScope::Group) {
                    let Some(group) = choices
                        .targets
                        .groups
                        .iter()
                        .find(|group| group.focus == *target)
                    else {
                        sounds.push(PlaySound::menu(SoundEffect::Error));
                        return Vec::new();
                    };
                    group.actors.clone()
                } else {
                    vec![*target]
                };
                match double.clone() {
                    // The first choice of a double command returns to its list for the second.
                    Some(Double::First) => {
                        if let SelectedAction::Item { slot, .. } = action {
                            stock.push(StockChange::Take { slot: *slot });
                        }
                        *state = MenuState::List {
                            actor,
                            action: action.clone(),
                            double: Some(Double::Second {
                                action: action.clone(),
                                targets,
                                scope: *scope,
                            }),
                        };
                        return Vec::new();
                    }
                    Some(Double::Second {
                        action: first,
                        targets: first_targets,
                        scope: first_scope,
                    }) => {
                        // Recipient selection never holds an empty cell.
                        let (Some(mut first), Some(second)) = (
                            first.command(first_targets, first_scope),
                            action.command(targets, *scope),
                        ) else {
                            return Vec::new();
                        };
                        // The first W-Item pick took its unit at its confirmation.
                        if let BattleCommand::Item { taken, .. } = &mut first {
                            *taken = true;
                        }
                        *state = MenuState::Submitted {
                            actor,
                            choice: action.choice().doubled(),
                        };
                        sounds.push(PlaySound::menu(SoundEffect::Cursor));
                        return vec![
                            PlayerIntent {
                                actor,
                                command: first,
                                follow: false,
                            },
                            PlayerIntent {
                                actor,
                                command: second,
                                follow: true,
                            },
                        ];
                    }
                    None => {}
                }
                let Some(command) = action.command(targets, *scope) else {
                    return Vec::new();
                };
                *state = MenuState::Submitted {
                    actor,
                    choice: action.choice(),
                };
                sounds.push(PlaySound::menu(SoundEffect::Cursor));
                return vec![PlayerIntent {
                    actor,
                    command,
                    follow: false,
                }];
            }
            _ => {}
        },
        _ => {}
    }
    if commands_confirm {
        // A confirmation that leaves the command window open was rejected.
        sounds.push(PlaySound::menu(
            if matches!(state, MenuState::Commands { .. }) {
                SoundEffect::Error
            } else {
                SoundEffect::Cursor
            },
        ));
    }
    Vec::new()
}
