//! Drives the game from a scripted input file for development checks.
//!
//! The command line supplies an input script, screenshot requests and an exit
//! tick. Times count 30 Hz fixed ticks since startup. Scripted buttons press
//! their configured keyboard keys in Bevy's keyboard state before semantic input
//! sampling, so repeats, fixed latching and menus behave as with a keyboard.
//! The [`control`](crate::control) channel queues steps into the same script
//! while the game runs.
//!
//! # Script format
//!
//! One command per line: `<tick> <action> <button>`. Actions are `press` (held
//! for two ticks), `hold` and `release`. Buttons are `up`, `down`, `left`,
//! `right`, `page_previous`, `page_next`, `ok`, `cancel`, `menu`, `switch`,
//! `start`, `camera`, `target`, `assist` and `encounters`. `key:<KeyCode>` presses
//! a keyboard key by its Bevy [`KeyCode`] variant name, for example `key:KeyW` or `key:F10`;
//! it reaches keys without a gameplay button such as the `--debug` bindings.
//! A key that starts to be held also sends a [`KeyboardInput`] message, so
//! text entry screens receive letters, digits, Space, Enter and Backspace.
//! Empty lines and lines starting with `#` are ignored.

use lifestream_app::player_input::{
    InputButton, InputButtonConfig, PhysicalInput, PlayerInputSystems,
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::{
    input::{
        keyboard::{Key, KeyboardInput, NativeKey},
        ButtonState, InputSystems,
    },
    prelude::*,
    reflect::enums::{DynamicEnum, DynamicVariant},
    render::view::screenshot::{save_to_disk, Screenshot},
    window::PrimaryWindow,
};
use log::{info, warn};
use std::{fs, path::PathBuf};

/// Ticks a scripted press stays held, so at least one fixed tick samples it.
const PRESS_TICKS: u32 = 2;

/// Selects scripted input, screenshots and the exit tick for a development run.
///
/// The executable inserts it from command-line options; [`AutomationPlugin`]
/// consumes it for the whole run.
#[derive(Resource, Default)]
pub struct Automation {
    /// Scripted button changes, ordered by tick.
    pub steps: Vec<ScriptStep>,
    /// Screenshot requests as fixed tick and output path.
    pub screenshots: Vec<(u32, PathBuf)>,
    /// Fixed tick at which the application exits; absence keeps it running.
    pub exit_after: Option<u32>,
}

/// Changes a scripted button at a fixed tick.
pub struct ScriptStep {
    /// Fixed tick since startup at which the change applies.
    tick: u32,
    /// Whether the button becomes held; release steps clear it.
    held: bool,
    /// Key that changes.
    key: ScriptKey,
}

/// Selects the keyboard key of a script step.
#[derive(Clone)]
enum ScriptKey {
    /// Configured keyboard key of a semantic button.
    Button(InputButton),
    /// Keyboard key named in the script.
    Key(KeyCode),
}

/// Parses an input script into ordered steps.
///
/// A `press` becomes a hold and a release [`PRESS_TICKS`] later.
pub fn parse_script(path: &PathBuf) -> Result<Vec<ScriptStep>> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("input script {} is unreadable", path.display()))?;
    let mut steps = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let context = || format!("input script line {}", number + 1);
        let mut parts = line.split_whitespace();
        let (Some(tick), Some(action), Some(button), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            bail!("{} must read `<tick> <action> <button>`", context());
        };
        let tick = tick.parse::<u32>().with_context(context)?;
        steps.extend(script_steps(tick, action, button).with_context(context)?);
    }
    steps.sort_by_key(|step| step.tick);
    Ok(steps)
}

/// Converts an `action` on a `button` at `tick` into script steps.
///
/// Actions and button names follow the script format of this module. A
/// `press` returns a hold and a release [`PRESS_TICKS`] later.
pub(crate) fn script_steps(tick: u32, action: &str, button: &str) -> Result<Vec<ScriptStep>> {
    let key = match button {
        "up" => ScriptKey::Button(InputButton::Up),
        "down" => ScriptKey::Button(InputButton::Down),
        "left" => ScriptKey::Button(InputButton::Left),
        "right" => ScriptKey::Button(InputButton::Right),
        "page_previous" => ScriptKey::Button(InputButton::PagePrevious),
        "page_next" => ScriptKey::Button(InputButton::PageNext),
        "ok" => ScriptKey::Button(InputButton::Ok),
        "cancel" => ScriptKey::Button(InputButton::Cancel),
        "menu" => ScriptKey::Button(InputButton::Menu),
        "switch" => ScriptKey::Button(InputButton::Switch),
        "start" => ScriptKey::Button(InputButton::Start),
        "camera" => ScriptKey::Button(InputButton::Camera),
        "target" => ScriptKey::Button(InputButton::Target),
        "assist" => ScriptKey::Button(InputButton::Assist),
        "encounters" => ScriptKey::Button(InputButton::Encounters),
        other => {
            let Some(name) = other.strip_prefix("key:") else {
                bail!("unknown button `{other}`");
            };
            let Some(key) = KeyCode::from_reflect(&DynamicEnum::new(name, DynamicVariant::Unit))
            else {
                bail!("unknown key `{name}`");
            };
            ScriptKey::Key(key)
        }
    };
    Ok(match action {
        "press" => vec![
            ScriptStep {
                tick,
                held: true,
                key: key.clone(),
            },
            ScriptStep {
                tick: tick.saturating_add(PRESS_TICKS),
                held: false,
                key,
            },
        ],
        "hold" => vec![ScriptStep {
            tick,
            held: true,
            key,
        }],
        "release" => vec![ScriptStep {
            tick,
            held: false,
            key,
        }],
        other => bail!("unknown action `{other}`"),
    })
}

impl Automation {
    /// Inserts `steps` among the steps that `clock` has not applied yet,
    /// ordered by tick.
    ///
    /// A step at the current tick applies in the next frame. Steps with the
    /// same tick keep their order of insertion.
    pub(crate) fn queue(&mut self, clock: &AutomationClock, steps: Vec<ScriptStep>) {
        for step in steps {
            let later = self.steps.get(clock.applied..).map_or(0, |pending| {
                pending.partition_point(|queued| queued.tick <= step.tick)
            });
            let index = clock.applied.saturating_add(later).min(self.steps.len());
            self.steps.insert(index, step);
        }
    }
}

/// Counts fixed ticks since startup and tracks applied script progress.
#[derive(Resource, Default)]
pub(crate) struct AutomationClock {
    /// Fixed ticks since startup; [`FixedFirst`] increments it once per 30 Hz tick.
    pub(crate) ticks: u32,
    /// Number of script steps already applied.
    applied: usize,
    /// Number of screenshot requests already taken.
    captured: usize,
    /// Keys the script currently holds.
    held: Vec<KeyCode>,
}

/// Registers the tick counter, key injection, screenshots and exit.
pub struct AutomationPlugin;

impl Plugin for AutomationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Automation>()
            .init_resource::<AutomationClock>()
            .add_systems(FixedFirst, count)
            .add_systems(
                PreUpdate,
                inject.after(InputSystems).before(PlayerInputSystems),
            )
            .add_systems(Update, (capture, exit));
    }
}

/// Counts fixed ticks.
fn count(mut clock: ResMut<AutomationClock>) {
    clock.ticks = clock.ticks.saturating_add(1);
}

/// Applies due script steps to the keyboard state before semantic sampling.
///
/// Held keys are pressed again every frame because Bevy's keyboard update
/// keeps only the state of physical events.
fn inject(
    automation: Res<Automation>,
    config: Res<InputButtonConfig>,
    mut clock: ResMut<AutomationClock>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut typed: MessageWriter<KeyboardInput>,
    windows: Query<Entity, With<PrimaryWindow>>,
) {
    while let Some(step) = automation.steps.get(clock.applied) {
        if step.tick > clock.ticks {
            break;
        }
        clock.applied += 1;
        let key = match &step.key {
            ScriptKey::Button(button) => {
                let key = config
                    .buttons
                    .iter()
                    .find_map(|binding| match &binding.source {
                        PhysicalInput::Key { key_code } if binding.target == *button => {
                            Some(*key_code)
                        }
                        _ => None,
                    });
                let Some(key) = key else {
                    warn!("Scripted button {button:?} has no keyboard binding");
                    continue;
                };
                key
            }
            ScriptKey::Key(key) => *key,
        };
        if step.held {
            if !clock.held.contains(&key) {
                clock.held.push(key);
                if let Some(window) = windows.iter().next() {
                    let logical_key = logical_key(&key);
                    typed.write(KeyboardInput {
                        key_code: key,
                        text: match &logical_key {
                            Key::Character(text) => Some(text.clone()),
                            _ => None,
                        },
                        logical_key,
                        state: ButtonState::Pressed,
                        repeat: false,
                        window,
                    });
                }
            }
        } else {
            clock.held.retain(|held| *held != key);
            keys.release(key);
        }
    }
    for key in &clock.held {
        keys.press(*key);
    }
}

/// Returns the logical key of a US keyboard layout for the keys that type
/// text, Enter and Backspace; other keys are unidentified.
fn logical_key(key: &KeyCode) -> Key {
    let name = format!("{key:?}");
    let character = match key {
        KeyCode::Enter => return Key::Enter,
        KeyCode::Backspace => return Key::Backspace,
        KeyCode::Space => return Key::Space,
        KeyCode::Period => Some(".".to_string()),
        KeyCode::Minus => Some("-".to_string()),
        KeyCode::Slash => Some("/".to_string()),
        KeyCode::Comma => Some(",".to_string()),
        _ => name
            .strip_prefix("Key")
            .or_else(|| name.strip_prefix("Digit"))
            .filter(|rest| rest.len() == 1)
            .map(str::to_lowercase),
    };
    match character {
        Some(text) => Key::Character(text.into()),
        None => Key::Unidentified(NativeKey::Unidentified),
    }
}

/// Saves requested screenshots once their tick arrives.
fn capture(
    mut commands: Commands,
    automation: Res<Automation>,
    mut clock: ResMut<AutomationClock>,
) {
    while let Some((tick, path)) = automation.screenshots.get(clock.captured) {
        if *tick > clock.ticks {
            break;
        }
        clock.captured += 1;
        info!("Saving screenshot {} at tick {tick}", path.display());
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.clone()));
    }
}

/// Exits the application at the requested tick.
fn exit(
    automation: Res<Automation>,
    clock: Res<AutomationClock>,
    mut exits: MessageWriter<AppExit>,
) {
    if automation
        .exit_after
        .is_some_and(|tick| clock.ticks >= tick)
    {
        info!("Exiting after tick {}", clock.ticks);
        exits.write(AppExit::Success);
    }
}
