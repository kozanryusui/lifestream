//! Owns effect-owned actor fade leases.
//!
//! Effect execution spawns [`TintFadeLease`] components beneath the invocation with the
//! actors captured at birth. Fixed updates advance their clocks and apply their
//! fade word writes. While a lease lives, it replaces the appearance-worker and
//! status tints of its actors with its own color and weight; body materials and
//! ground-shadow alpha read the result through [`strongest`]. Lease removal
//! through expiry or effect cancellation restores the underlying tints on the
//! next rendered frame.
//!
//! # Status pulse
//!
//! The original keeps a fade word for each actor. The effect writes it, and
//! the status pulse adds or subtracts `0x80` on each unpaused frame before the
//! actor draws. Each lease keeps that word for each of its actors:
//!
//! | Frame | Fade word |
//! | --- | --- |
//! | [`FadeWrite::Set`] | The written value. |
//! | [`FadeWrite::Hold`] | The previous word plus the pulse step of the frame. |
//! | Shown | The word plus the next pulse step [`StatusTint::pulse_step`]. |
//!
//! The status pulse keeps its own phase during the lease. Expiry restores the
//! status phase and fade that the lease saved on its first update, as the
//! original restores the saved actor fields. Cancellation leaves the status
//! pulse at its current phase.

use super::status::StatusTint;
use crate::effect::runtime::result::LastSample;
use crate::{
    combatant::ActorIdentity,
    effect::recipe::{ActorFadeRecipe, FadeWrite},
    turn::clock::TimerHolds,
};

use bevy::prelude::*;
use std::{borrow::Cow, collections::HashMap};

/// Saves the status pulse state of a faded actor for restoration at lease expiry.
#[derive(Debug)]
struct SavedPulse {
    /// Status pulse phase in `0..=31`.
    phase: u8,
    /// Status blend weight in Q12 units.
    fade: u16,
}

/// Keeps the fade word of an actor under a lease.
#[derive(Debug)]
pub(crate) struct FadedActor {
    /// Birth-captured combat entity.
    pub entity: Entity,
    /// Signed Q12 fade word after the current frame's write, before the next pulse step.
    word: i16,
    /// Mix weight in `0..=1` shown before the latest update, the interpolation start.
    previous: f32,
    /// Status pulse state captured on the first update; [`None`] before it.
    saved: Option<SavedPulse>,
}

/// Mixes birth-selected actors toward a color while its effect-owned lifetime remains active.
///
/// Effect execution creates this beneath the invocation. [`advance`] owns the
/// clock and the fade words; actor and shadow presentation read the weights
/// through [`strongest`]. Concurrent leases on an actor compose by maximum
/// weight; the strongest lease supplies the color.
#[derive(Component)]
pub(crate) struct TintFadeLease {
    /// Scene-owned root supplying pause state during the lease.
    pub root: Entity,
    /// Birth-captured actors with their fade words; [`advance`] prunes removed actors.
    pub actors: Vec<FadedActor>,
    /// Definition-owned fade word writes, one per battle frame from birth.
    pub writes: Cow<'static, [FadeWrite]>,
    /// Definition-owned normalized RGB mix target; black darkens the actors.
    pub color: Vec3,
    /// Lease-owned elapsed eligible updates at 15 Hz, starting at zero on birth.
    pub age: u16,
}

impl TintFadeLease {
    /// Creates a lease whose actors start at the recipe's first written fade word.
    pub(crate) fn new(root: Entity, actors: Vec<Entity>, recipe: ActorFadeRecipe) -> Self {
        // The recipe check requires a first write that sets the word.
        let word = match recipe.writes.first() {
            Some(FadeWrite::Set(word)) => *word,
            _ => 0,
        };
        Self {
            root,
            actors: actors
                .into_iter()
                .map(|entity| FadedActor {
                    entity,
                    word,
                    previous: weight(word),
                    saved: None,
                })
                .collect(),
            writes: recipe.writes,
            color: recipe.color,
            age: 0,
        }
    }
}

/// Converts a signed Q12 fade word to the mix weight toward the lease color.
///
/// The control byte is `(255 - (word >> 4)) & 0xff` for `word >> 4 < 256`
/// and zero otherwise; the weight is `1 - control / 255`.
fn weight(word: i16) -> f32 {
    let shifted = i32::from(word) >> 4;
    let control = if shifted < 0x100 {
        (0xff - shifted) & 0xff
    } else {
        0
    };
    1.0 - control as f32 / 255.0
}

/// Returns the color and weight of the strongest live lease for each leased actor.
///
/// `overstep` is the rendered frame's fraction between fixed updates; leases of
/// a paused scene hold their current weight. The current weight adds the next
/// status pulse step to the fade word. A live lease at weight zero still hides
/// the worker and status tints of its actors until it ends.
pub(crate) fn strongest(
    overstep: f32,
    roots: &Query<&TimerHolds>,
    fades: &Query<&TintFadeLease>,
    statuses: &Query<&StatusTint>,
) -> HashMap<Entity, (Vec3, f32)> {
    let mut leases: HashMap<Entity, (Vec3, f32)> = HashMap::new();
    for fade in fades {
        let paused = roots.get(fade.root).is_ok_and(|holds| holds.paused);
        let fraction = if paused || fade.age == 0 {
            1.0
        } else {
            overstep
        };
        for actor in &fade.actors {
            let step = statuses
                .get(actor.entity)
                .map_or(0, |status| status.pulse_step());
            let current = weight(actor.word.wrapping_add(step));
            let weight = actor.previous + (current - actor.previous) * fraction;
            if !weight.is_finite() {
                continue;
            }
            let stronger = leases
                .get(&actor.entity)
                .is_none_or(|(_, strongest)| weight > *strongest);
            if stronger {
                leases.insert(actor.entity, (fade.color, weight));
            }
        }
    }
    leases
}

/// Advances actor fade leases before effect births in [`FixedUpdate`].
///
/// Must run before the status pulse sampler of the same update, so that
/// [`StatusTint::pulse_step`] is the step that the sampler applies. Pause holds
/// the clock and the words. A [`FadeWrite::Hold`] adds the pulse step to the
/// word; a [`FadeWrite::Set`] replaces it. A missing root or an empty actor
/// list releases the lease; the end of the writes releases it and restores the
/// saved status pulse state.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<Option<&TimerHolds>>,
    actors: Query<(), With<ActorIdentity>>,
    mut statuses: Query<&mut StatusTint>,
    mut fades: Query<(Entity, &mut TintFadeLease)>,
) {
    for (entity, mut fade) in &mut fades {
        fade.actors.retain(|actor| actors.contains(actor.entity));
        let Ok(holds) = roots.get(fade.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fade.actors.is_empty() {
            commands.entity(entity).despawn();
            continue;
        }
        if holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        fade.age = fade.age.saturating_add(1);
        let write = fade.writes.get(usize::from(fade.age)).cloned();
        for actor in &mut fade.actors {
            let status = statuses.get(actor.entity).ok();
            let step = status.map_or(0, |status| status.pulse_step());
            if actor.saved.is_none() {
                actor.saved = status.map(|status| SavedPulse {
                    phase: status.phase,
                    fade: status.fade,
                });
            }
            let shown = actor.word.wrapping_add(step);
            actor.previous = weight(shown);
            actor.word = match &write {
                Some(FadeWrite::Set(word)) => *word,
                Some(FadeWrite::Hold) | None => shown,
            };
        }
        if write.is_none() {
            for actor in &fade.actors {
                if let (Some(saved), Ok(mut status)) =
                    (&actor.saved, statuses.get_mut(actor.entity))
                {
                    status.phase = saved.phase;
                    status.fade = saved.fade;
                }
            }
            commands.entity(entity).despawn();
        }
    }
}

impl LastSample for TintFadeLease {
    fn last_sample(&self) -> bool {
        usize::from(self.age) + 1 >= self.writes.len()
    }
}
