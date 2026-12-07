//! Owns the world message table, the window rules of world scripts and the
//! retained choice.
//!
//! World scripts use dialog slot 0 of [`DialogHost`]. The host changes the
//! slot synchronously; [`crate::ui`] advances it in the late fixed phase.

use crate::{
    lifecycle::{WorldInitSystems, WorldResources},
    WorldPhase,
};
use lifestream_ui::dialog::{DialogHost, DialogPhase, DialogPlane};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::common::text::Character;
use lifestream_types::{WindowId, WindowMode};
use lifestream_vm_world::host::presentation::window::{WindowCommand, WindowStyle};

/// Registers dialog state creation before world script initialization.
pub(super) struct WorldDialogPlugin;

impl Plugin for WorldDialogPlugin {
    /// Installs dialog messages and state for each world scene.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            initialize.in_set(WorldInitSystems::Create),
        );
    }
}

/// Installs fresh dialog state and resets the dialog host for the world.
///
/// The world window defaults to a height of 73 logical UI pixels.
fn initialize(
    mut commands: Commands,
    resources: Res<WorldResources>,
    mut host: ResMut<DialogHost>,
) {
    host.reset(DialogPlane::World);
    host.config_mut(&WindowId::FIRST).h = 73;
    commands.insert_resource(WorldDialog {
        messages: resources.messages.clone(),
        choice: -1,
    });
}

/// Holds the message table and retained choice of a world scene.
/// The dialog plugin replaces it on initialization.
#[derive(Resource)]
pub struct WorldDialog {
    /// Localized resource messages indexed by script message number.
    pub messages: Vec<Vec<Character>>,
    /// Retained selection of the last choice; negative while a choice is active.
    pub choice: i32,
}

impl WorldDialog {
    /// Applies a window command to slot 0 of `host` without reporting completion.
    ///
    /// Bounds clamp into the screen. Messages and choices are ignored while
    /// the slot is not idle.
    pub fn apply(&mut self, host: &mut DialogHost, command: WindowCommand) -> Result<()> {
        let window = WindowId::FIRST;
        match command {
            WindowCommand::Bounds {
                x,
                y,
                width,
                height,
            } => {
                ensure!(
                    (8..=304).contains(&width) && (8..=216).contains(&height),
                    "invalid world window dimensions"
                );
                let config = host.config_mut(&window);
                config.x = x.clamp(8, 312 - width);
                config.y = y.clamp(8, 224 - height);
                config.w = u16::try_from(width)?;
                config.h = u16::try_from(height)?;
            }
            WindowCommand::Options {
                style,
                interactable,
                immediate,
            } => {
                let config = host.config_mut(&window);
                config.mode = match style {
                    WindowStyle::Normal => WindowMode::Normal,
                    WindowStyle::Borderless => WindowMode::NoBorder,
                    WindowStyle::Transparent => WindowMode::Transparent,
                };
                config.interactable = interactable;
                config.immediate = immediate;
            }
            WindowCommand::Close => host.close(&window),
            command @ (WindowCommand::Message(_) | WindowCommand::Choice { .. }) => {
                if host.slot(&window).phase() != DialogPhase::Idle {
                    return Ok(());
                }
                let (message, choices) = match command {
                    WindowCommand::Message(message) => (message, None),
                    WindowCommand::Choice {
                        message,
                        first,
                        last,
                    } => {
                        ensure!(
                            first >= 0 && first <= last && last <= 255,
                            "invalid choice range"
                        );
                        (message, Some([first as u8, last as u8]))
                    }
                    _ => bail!("invalid world message request"),
                };
                let text = self
                    .messages
                    .get(usize::try_from(message)?)
                    .context("world message index outside resource")?
                    .clone();
                if choices.is_some() {
                    self.choice = -1;
                }
                host.show(&window, text, choices);
            }
        }
        Ok(())
    }
}
