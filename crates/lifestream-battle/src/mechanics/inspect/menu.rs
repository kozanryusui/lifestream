//! Drives battle menu navigation at selected fixed ticks.
//!
//! Inspection presses gameplay buttons through the fixed input that the
//! production menu and result screen read. Commands still pass through ordinary
//! admission and preparation. Reporting retains the selected actor, command and
//! target after the requested updates.

use crate::{
    menu::{hud::label::TargetLabel, state::MenuState},
    turn::clock::TimerHolds,
};
use lifestream_app::player_input::{FixedPlayerInput, InputButton};

use anyhow::{bail, ensure, Context as ContextExt, Error, Result};
use bevy::prelude::*;
use clap::Args;
use std::str::FromStr;

/// Selects fixed menu requests for a development capture.
#[derive(Args)]
pub(super) struct MenuOptions {
    /// Caller-owned requests in `tick:action` form. Requests at equal ticks press
    /// their buttons together, and the menu applies its button priority.
    #[arg(long = "menu-input", requires = "actors", value_name = "TICK:ACTION")]
    inputs: Vec<MenuInput>,
    /// Selects the saved Memory cursor setting, so reopened menus keep their positions.
    #[arg(long, requires = "actors")]
    pub cursor_memory: bool,
}

/// Retains a button press until its selected inspection tick.
#[derive(Clone)]
struct MenuInput {
    /// Caller-selected one-based 30 Hz update at which the button is pressed.
    tick: u32,
    /// Caller-selected gameplay button.
    button: InputButton,
}

impl FromStr for MenuInput {
    /// Reports invalid tick syntax or an unknown request.
    type Err = Error;

    /// Parses `tick:action` with a nonzero fixed tick.
    fn from_str(value: &str) -> Result<Self> {
        let (tick, action) = value
            .split_once(':')
            .context("menu input requires tick:action")?;
        let tick = tick.parse::<u32>().context("menu input tick is invalid")?;
        ensure!(tick != 0, "menu input tick must be nonzero");
        let button = match action {
            "up" => InputButton::Up,
            "down" => InputButton::Down,
            "left" => InputButton::Left,
            "right" => InputButton::Right,
            "confirm" => InputButton::Ok,
            "cancel" => InputButton::Cancel,
            "switch" => InputButton::Switch,
            "menu" => InputButton::Menu,
            "help" => InputButton::Assist,
            "scope" => InputButton::PageNext,
            "target" => InputButton::Target,
            _ => {
                bail!("menu action must be up, down, left, right, confirm, cancel, switch, menu, help, scope or target")
            }
        };
        Ok(Self { tick, button })
    }
}

/// Replaces the fixed input with the buttons selected for this tick.
///
/// Runs before the fixed battle pass, so the menu and the result screen read
/// the presses in their ordinary order.
pub(super) fn press(world: &mut World, options: &MenuOptions, tick: u32) {
    let buttons = options
        .inputs
        .iter()
        .filter(|input| input.tick == tick)
        .map(|input| input.button);
    world.insert_resource(FixedPlayerInput::pressed(buttons));
}

/// Reports scene-owned focus, the battle lock and visible target labels after fixed execution.
pub(super) fn report(world: &mut World) {
    let mut states = world.query::<(&MenuState, Option<&TimerHolds>)>();
    for (state, holds) in states.iter(world) {
        println!("battle menu: {state:?}");
        println!(
            "battle lock: {}",
            holds.is_some_and(|holds| holds.battle_locked())
        );
    }
    let mut labels = world.query_filtered::<&Visibility, With<TargetLabel>>();
    let total = labels.iter(world).count();
    let visible = labels
        .iter(world)
        .filter(|visibility| matches!(visibility, Visibility::Inherited))
        .count();
    println!("target labels: visible={visible} total={total}");
}
