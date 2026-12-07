//! Runs model render substreams that scroll an actor's texture coordinates.
//!
//! An actor instruction selects one of the model's eight render substreams and
//! inserts [`RenderSubstream`] on the actor. A later selection replaces the
//! running substream. The worker advances once per battle frame and writes
//! [`TextureScroll`], which presentation applies to every body material.
//!
//! # Byte language
//!
//! | Byte | Operands | Behavior |
//! | --- | --- | --- |
//! | `fd` | `u8` U, `u8` V, `u8` duration | Sets the offset to U/256 and V/256 and waits for the duration in battle frames. |
//! | `fe` | — | Restarts at the first byte and keeps fetching in the same frame. |
//! | `ff` | — | Ends the substream; the offset stays. |
//! | other | — | Ends the frame without a change. |
//!
//! Warning Board, Soul Fire, Icicle, Sculpture and Guard System use substreams.
//! Idle streams run as motion playback at battle start, so a selection before
//! the idle stream's first motion starts when the actor is built (Sculpture).

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{
    decode_actor_instruction, ActorControl, ActorInstruction, ActorScriptMetadata, ActorScripts,
    StreamSlot,
};
use log::warn;

/// Largest substream length the signed byte cursor can reach from its entry.
pub(super) const SUBSTREAM_REACH: usize = 128;

/// Instructions scanned at the start of an idle stream for a substream selection.
const STARTUP_SCAN: usize = 8;

/// Restarts allowed in one frame before a looping substream is stopped.
const MAX_RESTARTS: usize = 2;

/// Runs a selected render substream until it ends or a later selection replaces it.
///
/// Actor instruction execution inserts it on the actor; [`advance`] consumes it
/// on battle frames and removes it when the substream ends.
#[derive(Component)]
pub(crate) struct RenderSubstream {
    /// Substream bytes from the selected entry, at most [`SUBSTREAM_REACH`] long.
    bytes: Vec<u8>,
    /// Next byte position; the original cursor is a signed byte.
    cursor: usize,
    /// Battle frames left before the next fetch.
    delay: u8,
}

impl RenderSubstream {
    /// Starts a substream at its first byte.
    pub(super) fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            cursor: 0,
            delay: 0,
        }
    }
}

/// Copies the bytes of a model render substream, at most [`SUBSTREAM_REACH`] long.
pub(super) fn select(scripts: &ActorScripts, stream: u8) -> Result<Vec<u8>> {
    let ActorScriptMetadata::Actor { render_streams, .. } = &scripts.metadata else {
        bail!("auxiliary actor members have no render substreams");
    };
    let Some(StreamSlot::Entry { offset }) = render_streams.get(usize::from(stream)) else {
        bail!("render substream {stream} is absent");
    };
    let end = offset
        .saturating_add(SUBSTREAM_REACH)
        .min(scripts.bytes.len());
    Ok(scripts
        .bytes
        .get(*offset..end)
        .context("render substream exceeds the actor member")?
        .to_vec())
}

/// Returns the substream that the idle stream selects before its first motion.
pub(super) fn startup(scripts: &ActorScripts) -> Result<Option<RenderSubstream>> {
    let Some(StreamSlot::Entry { offset }) = scripts.streams.first() else {
        return Ok(None);
    };
    let mut pc = 0u8;
    let mut selected = None;
    for _ in 0..STARTUP_SCAN {
        let entry = decode_actor_instruction(&scripts.bytes, *offset, pc)?;
        match entry.instruction {
            ActorInstruction::Control {
                operation: ActorControl::StartRenderStream { stream },
            } => selected = Some(RenderSubstream::new(select(scripts, stream)?)),
            ActorInstruction::Control {
                operation: ActorControl::Noop | ActorControl::LoopAnchor,
            } => {}
            _ => break,
        }
        pc = entry.next_pc;
    }
    Ok(selected)
}

/// Supplies an actor's texture coordinate offset to presentation.
///
/// [`advance`] inserts and updates it; it stays after the substream ends until
/// the actor despawns. Absence means a zero offset.
#[derive(Component, Default)]
pub(crate) struct TextureScroll {
    /// Offset in normalized texture coordinates, positive U right and V down.
    pub offset: Vec2,
}

/// Advances render substreams on battle frames after actor movement tracks.
///
/// Running past the copied bytes or restarting more than [`MAX_RESTARTS`] times in a
/// frame stops the substream with a warning.
pub(crate) fn advance(
    mut commands: Commands,
    mut actors: Query<(Entity, &mut RenderSubstream, Option<&mut TextureScroll>)>,
) {
    for (actor, mut substream, scroll) in &mut actors {
        if substream.delay != 0 {
            substream.delay -= 1;
            continue;
        }
        let mut restarts = 0;
        let mut offset = None;
        let finished = loop {
            let Some(byte) = substream.bytes.get(substream.cursor).copied() else {
                warn!("Actor render substream ran past its bytes");
                break true;
            };
            substream.cursor += 1;
            match byte {
                0xfd => {
                    let cursor = substream.cursor;
                    let Some([u, v, duration]) = substream
                        .bytes
                        .get(cursor..cursor + 3)
                        .and_then(|operands| <[u8; 3]>::try_from(operands).ok())
                    else {
                        warn!("Actor render substream operands are truncated");
                        break true;
                    };
                    substream.cursor += 3;
                    substream.delay = duration;
                    // The offset bytes are fractions of the texture size in 1/256 units.
                    offset = Some(Vec2::new(f32::from(u), f32::from(v)) / 256.0);
                    break false;
                }
                0xfe if restarts < MAX_RESTARTS => {
                    restarts += 1;
                    substream.cursor = 0;
                }
                0xfe => {
                    warn!("Actor render substream restarts without a wait");
                    break true;
                }
                0xff => break true,
                _ => break false,
            }
        };
        if let Some(offset) = offset {
            match scroll {
                Some(mut scroll) => scroll.offset = offset,
                None => {
                    commands.entity(actor).insert(TextureScroll { offset });
                }
            }
        }
        if finished {
            commands.entity(actor).remove::<RenderSubstream>();
        }
    }
}
