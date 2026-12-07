//! Selects timer conditions for the offscreen battle inspector.
//!
//! Command-line settings replace preparation inputs before roster registration.
//! Hold conditions apply before fixed advancement, using production timer owners.

use crate::{action::target::TargetingPolicy, turn::clock::TimerHolds};

use bevy::prelude::*;
use clap::{Args, ValueEnum};
use lifestream_state::AtbMode;

/// Selects an ATB mode through command-line arguments.
#[derive(Clone, Copy, Debug, Default, ValueEnum)]
pub(super) enum Mode {
    /// Advances timers during selection.
    Active,
    /// Applies action-controller prompt rules.
    #[default]
    Recommended,
    /// Holds timers during selection.
    Wait,
}

/// Supplies caller-selected battle timer conditions.
#[derive(Args)]
pub(super) struct TimerOptions {
    /// Saved speed input from zero through 255; 128 is the new-game value.
    #[arg(long, default_value_t = 128)]
    pub battle_speed: u8,
    /// Selection-mode input used by timer policy.
    #[arg(long, value_enum, default_value_t = Mode::Recommended)]
    pub atb_mode: Mode,
    /// Explicit pause held throughout fixed inspection.
    #[arg(long)]
    pub paused: bool,
    /// Logic tick that begins explicit pause before timer and message advancement.
    #[arg(long, requires = "actors")]
    pub pause_tick: Option<u32>,
    /// Logic tick that releases the selected explicit pause.
    #[arg(long, requires = "pause_tick")]
    pub unpause_tick: Option<u32>,
    /// Submenu selection held throughout fixed inspection.
    #[arg(long)]
    pub selection: bool,
    /// Battle-wide captivity mode installed before fixed inspection, from zero through three.
    #[arg(long, requires = "actors", value_parser = clap::value_parser!(u8).range(0..=3))]
    pub captivity_mode: Option<u8>,
}

impl From<&Mode> for AtbMode {
    /// Converts a command-line mode into the gameplay selection policy.
    fn from(mode: &Mode) -> Self {
        match mode {
            Mode::Active => Self::Active,
            Mode::Recommended => Self::Recommended,
            Mode::Wait => Self::Wait,
        }
    }
}

/// Adds inspection holds after registration and each menu update before command admission.
pub(super) fn install(world: &mut World, options: &TimerOptions, tick: u32) {
    if tick == 0 {
        if let Some(mode) = options.captivity_mode {
            let mut policies = world.query::<&mut TargetingPolicy>();
            for mut policy in policies.iter_mut(world) {
                policy.captivity_mode = mode;
            }
        }
    }
    let paused = (options.paused || options.pause_tick.is_some_and(|at| tick >= at))
        && !options.unpause_tick.is_some_and(|at| tick >= at);
    let mut holds = world.query::<&mut TimerHolds>();
    for mut hold in holds.iter_mut(world) {
        hold.paused = paused;
        hold.selection |= options.selection;
    }
}
