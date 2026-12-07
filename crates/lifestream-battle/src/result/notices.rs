//! Drives result growth notices from committed changes and displayed levels.
//!
//! Party actors own level, socket and learned-Limit notice clocks. The scene owns
//! the mastered-copy queue. Result ticks advance these clocks while EXP is active;
//! input can finish counters and announce the resulting level without advancing time.

use crate::{
    combatant::party::PartyMember,
    outcome::{growth::GrowthResults, persist::LearnedLimits},
    result::experience::ExperienceCounter,
};
use lifestream_media::audio::{PlaySound, SoundEffect};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;

/// Retains the position and visible duration of a result-notice queue.
#[derive(Debug, Default)]
pub(crate) struct NoticeQueue {
    /// Zero-based index of the next retained growth notice to display.
    pub next: usize,
    /// Visible duration in30 Hz ticks; zero permits the next queue entry.
    pub remaining: u16,
}

impl NoticeQueue {
    /// Advances time and starts the next notice when the active duration expires.
    fn advance(&mut self, count: usize, duration: u16) -> bool {
        self.remaining = self.remaining.saturating_sub(1);
        if self.remaining == 0 && self.next < count {
            self.next += 1;
            self.remaining = duration;
            true
        } else {
            false
        }
    }
}

/// Retains a party actor's growth-notice clocks through result teardown.
#[derive(Component, Debug)]
pub(crate) struct ActorGrowthNotices {
    /// Last announced displayed character level, in1..=99.
    pub level: u8,
    /// Level banner duration in30 Hz ticks, restarted by a displayed level change.
    pub level_remaining: u16,
    /// Weapon-then-armor rank notices indexed into the actor's retained growth.
    pub materia: NoticeQueue,
    /// Learned-Limit notices, which start only while no rank notice shows.
    pub limit: LimitNotice,
}

/// Retains the scan position and visible duration of an actor's learned-Limit notices.
#[derive(Debug, Default)]
pub(crate) struct LimitNotice {
    /// Next learned-flag bit to scan, from 0 through 10; the shown bit precedes it.
    pub next: u8,
    /// Visible duration in 30 Hz ticks; zero permits the next notice.
    pub remaining: u16,
}

/// Retains scene-wide mastered-copy notices through result teardown.
#[derive(Component, Debug, Default)]
pub(crate) struct MasterNotices {
    /// Mastered entries in retained growth award order, with a75-tick duration.
    pub queue: NoticeQueue,
}

/// Updates notices after EXP samples change during a fixed tick or acceleration.
///
/// `advance_time` consumes a30 Hz tick. Acceleration observes the final displayed
/// level immediately while preserving durations and queue positions.
pub(super) fn advance(world: &mut World, root: Entity, advance_time: bool) -> Result<()> {
    let mut actors = world.query::<(Entity, &PartyMember, &ExperienceCounter)>();
    let results = world
        .get::<GrowthResults>(root)
        .context("growth notices require retained growth")?;
    let learned = world.get::<LearnedLimits>(root);
    let updates: Vec<_> = actors
        .iter(world)
        .filter_map(|(actor, member, counter)| {
            let change = results
                .changes
                .iter()
                .find(|change| change.character == member.initial.identity)?;
            let limits = learned
                .and_then(|learned| {
                    learned
                        .characters
                        .iter()
                        .find(|(character, _)| *character == member.initial.identity)
                })
                .map_or(0, |(_, bits)| *bits);
            Some((
                actor,
                counter.display(&change.intervals, &change.grown, 1.0).level,
                change.materia.len(),
                limits,
            ))
        })
        .collect();
    let master_count = results
        .changes
        .iter()
        .flat_map(|change| &change.materia)
        .filter(|notice| notice.mastered)
        .count();
    let mut sounds = Vec::new();
    if advance_time {
        let mut master = world
            .get_mut::<MasterNotices>(root)
            .context("master notice clock is absent")?;
        // The native150-display-update duration spans75 ticks at30 Hz.
        if master.queue.advance(master_count, 75) {
            sounds.push(0x1e1);
        }
    }
    for (actor, level, count, limits) in updates {
        let mut notice = world
            .get_mut::<ActorGrowthNotices>(actor)
            .context("actor growth notice clock is absent")?;
        if advance_time {
            notice.level_remaining = notice.level_remaining.saturating_sub(1);
            // The native80-display-update duration spans40 ticks at30 Hz.
            if notice.materia.advance(count, 40) {
                sounds.push(0x1e1);
            }
            notice.limit.remaining = notice.limit.remaining.saturating_sub(1);
            // Learned Limits wait for every rank notice and show one at a time.
            if notice.materia.remaining == 0 && notice.limit.remaining == 0 {
                while notice.limit.next < 10 {
                    let bit = notice.limit.next;
                    notice.limit.next += 1;
                    if limits & (1 << bit) != 0 {
                        notice.limit.remaining = 40;
                        sounds.push(0x1e1);
                        break;
                    }
                }
            }
        }
        if notice.level != level {
            notice.level = level;
            notice.level_remaining = 40;
            sounds.push(0x180);
        }
    }
    if !sounds.is_empty() {
        let mut messages = world
            .get_resource_mut::<Messages<PlaySound>>()
            .context("growth notices require sound messages")?;
        for sound in sounds {
            messages.write(PlaySound::menu(SoundEffect::Id(sound)));
        }
    }
    Ok(())
}
