//! Remembers command and list cursor positions per party actor for the Memory cursor setting.
//!
//! The scene root owns the record for the battle, so a new battle starts at the
//! initial positions. Menu selection records the focus after each input and, when
//! the saved cursor setting is Memory, moves a newly opened command window or list
//! to the remembered position. The Initial setting opens every window at its first
//! cell.
//!
//! Lists remember cell positions and their first visible row, so a list whose
//! content changes keeps the position and not the entry. Throw shares the Item list position, and the
//! double-command variants share the positions of their single lists.

use super::{CommandChoice, MenuChoices, MenuState};
use crate::combatant::ActorId;

use bevy::prelude::*;

/// Identifies a list window whose cursor position persists per actor.
#[derive(PartialEq, Eq)]
enum ListWindow {
    /// Magic and W-Magic list.
    Magic,
    /// Summon and W-Summon list.
    Summon,
    /// Enemy Skill list.
    EnemySkill,
    /// Limit list.
    Limit,
    /// Item, W-Item and Throw list.
    Item,
}

impl ListWindow {
    /// Returns the window of a list command family; command cells and Manipulate have none.
    fn of(choice: &CommandChoice) -> Option<Self> {
        match choice {
            CommandChoice::Magic | CommandChoice::DoubleMagic => Some(Self::Magic),
            CommandChoice::Summon | CommandChoice::DoubleSummon => Some(Self::Summon),
            CommandChoice::EnemySkill => Some(Self::EnemySkill),
            CommandChoice::Limit => Some(Self::Limit),
            CommandChoice::Item | CommandChoice::Throw | CommandChoice::DoubleItem => {
                Some(Self::Item)
            }
            _ => None,
        }
    }
}

/// Stores the last command and list cells each party actor focused in the battle.
///
/// [`spawn`](crate::menu::spawn) installs it on the scene root beside [`MenuState`],
/// and menu selection updates it after each input. It lives until battle teardown.
#[derive(Component, Default)]
pub(crate) struct CursorMemory {
    /// Last focused command per actor; Change and Defend are not recorded.
    commands: Vec<(ActorId, CommandChoice)>,
    /// Last focused row-major cell index and first visible row per actor and list window.
    lists: Vec<(ActorId, ListWindow, usize, usize)>,
}

impl CursorMemory {
    /// Records the focused command, or the list cell and first visible row `first`, of an open window.
    ///
    /// Change and Defend keep the command recorded before, so the next command
    /// window opens on the last command cell.
    ///
    /// `choices` must be projected for `state`.
    pub(crate) fn record(&mut self, state: &MenuState, choices: &MenuChoices, first: usize) {
        match state {
            MenuState::Commands { actor, choice } => {
                if matches!(
                    choice,
                    CommandChoice::Change { .. } | CommandChoice::Defend { .. }
                ) {
                    return;
                }
                match self.commands.iter_mut().find(|(owner, _)| owner == actor) {
                    Some((_, remembered)) => *remembered = choice.clone(),
                    None => self.commands.push((*actor, choice.clone())),
                }
            }
            MenuState::List { actor, action, .. } => {
                let Some(window) = ListWindow::of(&action.choice()) else {
                    return;
                };
                let Some(index) =
                    choices.list.cells.iter().position(|cell| {
                        cell.as_ref().is_some_and(|entry| entry.action == *action)
                    })
                else {
                    return;
                };
                match self
                    .lists
                    .iter_mut()
                    .find(|(owner, list, ..)| owner == actor && *list == window)
                {
                    Some((_, _, remembered, view)) => {
                        *remembered = index;
                        *view = first;
                    }
                    None => self.lists.push((*actor, window, index, first)),
                }
            }
            _ => {}
        }
    }

    /// Moves the focus of a newly opened command window or list to its remembered position.
    ///
    /// A remembered command that the actor no longer has, or a remembered cell
    /// that is now empty, keeps the initial focus. A restored list cell also
    /// restores the first visible row into `first`. `choices` must be projected
    /// for `state`. Returns whether the focus changed, so the caller projects again.
    pub(crate) fn restore(
        &self,
        state: &mut MenuState,
        choices: &MenuChoices,
        first: &mut usize,
    ) -> bool {
        match state {
            MenuState::Commands { actor, choice } => {
                let Some((_, remembered)) = self.commands.iter().find(|(owner, _)| owner == actor)
                else {
                    return false;
                };
                if remembered == choice
                    || !choices
                        .commands
                        .iter()
                        .flatten()
                        .any(|entry| entry == remembered)
                {
                    return false;
                }
                *choice = remembered.clone();
                true
            }
            MenuState::List { actor, action, .. } => {
                let Some(window) = ListWindow::of(&action.choice()) else {
                    return false;
                };
                let Some((entry, view)) = self
                    .lists
                    .iter()
                    .find(|(owner, list, ..)| owner == actor && *list == window)
                    .and_then(|(_, _, index, view)| {
                        Some((choices.list.cells.get(*index)?.as_ref()?, *view))
                    })
                else {
                    return false;
                };
                *first = view;
                if entry.action == *action {
                    return false;
                }
                *action = entry.action.clone();
                true
            }
            _ => false,
        }
    }
}
