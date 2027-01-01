//! Builds the Sense command's result messages for its recipients.
//!
//! Resolution supplies each recipient's live values after its hit. This module
//! chooses the battle text entries, their placeholder parameters, the shared
//! display duration and the start delay of the first text. Playback announces
//! them when the action's visual starts, so they show while it plays.
//!
//! # Messages per recipient
//!
//! | Entry | Parameters |
//! | --- | --- |
//! | `0x74` | Lane, designation letter (`0xffff` for none), level; sound `0x2d7` plays when it shows |
//! | `0x72` or `0x75` | HP, maximum HP, and MP and maximum MP when maximum MP is nonzero |
//! | `0x6d` | `0x5d + element` for each weak element, once per enemy kind |
//!
//! Restricted Sense skips recipients with at least 30000 maximum HP. When every recipient
//! is skipped, the first hit announces entry `0x76` instead.

use super::result::ResultMessage;
use crate::combatant::affinities::ElementSet;

use lifestream_formats::Element;

/// Battle frames the first Sense text waits before it shows.
///
/// Sense queues its first text with start delay byte `0x20`; the message timer
/// subtracts 1, so the text waits `0x1f` frames.
const FIRST_DELAY: u16 = 0x20 - 1;

/// Supplies a Sense recipient's values sampled after its hit.
pub(super) struct SenseTarget {
    /// AI lane, party zero through two and enemies four through nine.
    pub lane: u16,
    /// Duplicate ordinal shown as a letter when the formation holds several of the enemy.
    pub letter: Option<u8>,
    /// Combat level.
    pub level: u8,
    /// Current HP points.
    pub hp: u32,
    /// Maximum HP points.
    pub hp_max: u32,
    /// Current MP points.
    pub mp: u16,
    /// Maximum MP points.
    pub mp_max: u16,
    /// Enemy identity used to list weaknesses once per kind; party members list theirs each.
    pub kind: Option<u16>,
    /// Elements of the Death, sure-hit and double response categories, listed as weaknesses.
    pub weak: ElementSet,
}

/// Returns the messages each recipient announces, in recipient order.
pub(super) fn messages(targets: &[SenseTarget], unrestricted: bool) -> Vec<Vec<ResultMessage>> {
    // Native maximum HP is compared before any message is built.
    let eligible: Vec<bool> = targets
        .iter()
        .map(|target| unrestricted || target.hp_max < 30000)
        .collect();
    let mut output: Vec<Vec<ResultMessage>> = targets.iter().map(|_| Vec::new()).collect();
    if !eligible.iter().any(|eligible| *eligible) {
        if let Some(first) = output.first_mut() {
            first.push(ResultMessage {
                entry: 0x76,
                parameters: Vec::new(),
                duration: None,
                delay: FIRST_DELAY,
                sound: false,
            });
        }
        return output;
    }
    let mut kinds = Vec::new();
    let weaknesses: Vec<Vec<u16>> = targets
        .iter()
        .zip(&eligible)
        .map(|(target, eligible)| {
            if !eligible {
                return Vec::new();
            }
            if let Some(kind) = target.kind {
                if kinds.contains(&kind) {
                    return Vec::new();
                }
                kinds.push(kind);
            }
            (0..16)
                .filter_map(Element::from_raw)
                .filter(|element| target.weak.contains(element))
                .map(|element| u16::from(element.raw()))
                .collect()
        })
        .collect();
    let count = eligible.iter().filter(|eligible| **eligible).count();
    let details: usize = weaknesses.iter().map(Vec::len).sum::<usize>() + count * 2;
    // The game splits 60 (one recipient) or 90 visual updates across every message,
    // with a four-frame minimum.
    let budget = if count < 2 { 60 } else { 90 };
    let duration = Some((budget / details).max(4) as u16);
    for ((target, eligible), (messages, weak)) in targets
        .iter()
        .zip(&eligible)
        .zip(output.iter_mut().zip(weaknesses))
    {
        if !eligible {
            continue;
        }
        messages.push(ResultMessage {
            entry: 0x74,
            parameters: vec![
                u32::from(target.lane),
                target.letter.map_or(0xffff, u32::from),
                u32::from(target.level),
            ],
            duration,
            delay: 0,
            sound: true,
        });
        let mut parameters = vec![target.hp, target.hp_max];
        let entry = if target.mp_max != 0 {
            parameters.extend([u32::from(target.mp), u32::from(target.mp_max)]);
            0x75
        } else {
            0x72
        };
        messages.push(ResultMessage {
            entry,
            parameters,
            duration,
            delay: 0,
            sound: false,
        });
        for element in weak {
            messages.push(ResultMessage {
                entry: 0x6d,
                parameters: vec![0x5d + u32::from(element)],
                duration,
                delay: 0,
                sound: false,
            });
        }
    }
    if let Some(first) = output.iter_mut().flatten().next() {
        first.delay = FIRST_DELAY;
    }
    output
}
