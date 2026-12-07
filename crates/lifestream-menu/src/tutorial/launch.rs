//! Field tutorial requests validate resources before acquiring the menu lifecycle.

use super::{
    state::{Instruction, PlaybackPhase},
    TutorialSession,
};
use crate::host::{MenuCompleted, TutorialRequest};
use crate::{
    fade::write_black_fade_with_frames,
    state::{ActiveMenuTransition, PartyHost, PartyPhase},
};
use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_app::player_input::InputButton;
use lifestream_app::vfs::VFS;
use lifestream_formats::{
    common::text::{Field, Text},
    TutorialButton, TutorialInstruction, TUT,
};
use lifestream_types::TimedFadeKind;
use lifestream_ui::fade::{FadeLayer, FadeMessage};
use log::{info, warn};
use std::collections::VecDeque;

/// Accepts a tutorial after field dispatch and before menu input preparation.
pub(super) fn launch(
    mut commands: Commands,
    mut requests: MessageReader<TutorialRequest>,
    vfs: Res<VFS>,
    mut completed: MessageWriter<MenuCompleted>,
    active: Option<Res<ActiveMenuTransition>>,
    mut fades: MessageWriter<FadeMessage>,
) {
    let mut occupied = active.is_some();
    for request in requests.read() {
        if occupied {
            warn!("Tutorial requested while another menu owns the field");
            completed.write(MenuCompleted);
            continue;
        }
        let program = match load(&vfs, request.path, request.entry) {
            Ok(program) => program,
            Err(error) => {
                warn!("Cannot start tutorial: {error:#}");
                completed.write(MenuCompleted);
                continue;
            }
        };
        commands.insert_resource(TutorialSession {
            program,
            delay: 20,
            budget: 0.0,
            frame: 0,
            fraction: 0.0,
            position: (0, 0),
            phase: PlaybackPhase::Running,
        });
        commands.insert_resource(ActiveMenuTransition::Party {
            host: PartyHost::Field,
            phase: PartyPhase::FieldFadeOut,
            // The tutorial session reports the completion itself.
            script_waits: false,
        });
        write_black_fade_with_frames(
            &mut fades,
            FadeLayer::FieldOverlay,
            TimedFadeKind::ColorOverlayFadeOut,
            0.0,
            0x12,
        );
        occupied = true;
        info!("Started tutorial {}", request.id);
    }
}

/// Converts validated resource instructions into engine-owned menu operations.
fn load(vfs: &VFS, path: &str, entry: usize) -> Result<VecDeque<Instruction>> {
    let mut resource = vfs.get_parsed::<TUT>(path)?;
    let instructions = resource
        .tutorials
        .get_mut(entry)
        .and_then(Option::take)
        .context("tutorial entry is absent")?;
    instructions
        .into_iter()
        .map(|instruction| {
            Ok(match instruction {
                TutorialInstruction::Wait(ticks) => Instruction::Wait(ticks),
                TutorialInstruction::Noop => Instruction::Noop,
                TutorialInstruction::End => Instruction::End,
                TutorialInstruction::Position { x, y } => {
                    ensure!(
                        x <= i16::MAX as u16 && y <= i16::MAX as u16,
                        "caption position outside menu coordinates"
                    );
                    Instruction::Position(x, y)
                }
                TutorialInstruction::Caption(mut bytes) => {
                    bytes.push(0xff);
                    Instruction::Caption(Text::<Field>::parse(&bytes)?.text)
                }
                TutorialInstruction::Button(button) => Instruction::Pulse(match button {
                    TutorialButton::Up => InputButton::Up,
                    TutorialButton::Down => InputButton::Down,
                    TutorialButton::Left => InputButton::Left,
                    TutorialButton::Right => InputButton::Right,
                    TutorialButton::Menu => InputButton::Menu,
                    TutorialButton::Cancel => InputButton::Cancel,
                    TutorialButton::Switch => InputButton::Switch,
                    TutorialButton::Confirm => InputButton::Ok,
                    TutorialButton::PageNext => InputButton::PageNext,
                    TutorialButton::Target => InputButton::Target,
                    TutorialButton::PagePrevious => InputButton::PagePrevious,
                    TutorialButton::Camera => InputButton::Camera,
                }),
            })
        })
        .collect()
}
