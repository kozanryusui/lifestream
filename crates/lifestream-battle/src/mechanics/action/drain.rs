//! Accumulates resource transfers and commits their acting-actor result groups.
//!
//! Resolution collects capped recipient amounts before applying the aggregate to
//! the source, together with HP and MP Absorb returns. HP precedes MP; dead sources skip transfers. Presentation delivers
//! these groups after the primary animation releases.

use super::result::{
    ActionId, ActorReaction, ActorSnapshot, HitOutcome, HitPresentation, HitResult, ResourceKind,
    ResultId, VisualGroup, VisualGroupKind,
};
use super::Support;
use crate::combatant::ActorId;
use crate::combatant::{state::ActorFlags, status::StatusSet};

use lifestream_formats::battle::action::{ActionDefinition, Modifier};
use lifestream_formats::StatusEffect;

/// Retains signed HP/MP transfers until the target batch finishes.
#[derive(Default)]
pub(super) struct Drain {
    /// Resolution-owned HP points; positive heals the source and negative damages it.
    hp: i64,
    /// Resolution-owned MP points with the same sign convention as HP.
    mp: i64,
}

impl Drain {
    /// Accumulates successful numeric hits, bounded by each recipient's starting resource.
    ///
    /// HP Absorb adds a tenth and MP Absorb a hundredth of each damage amount
    /// to the source, rounding down, whatever the amount's resource. Healing
    /// amounts give no absorb transfer. This differs from the original, which
    /// takes the share from the source on a heal: a Cure linked to MP Absorb
    /// costs the caster MP there.
    pub fn collect(&mut self, definition: &ActionDefinition, support: &Support, hit: &HitResult) {
        let HitOutcome::Amount {
            points,
            resource,
            healing,
            ..
        } = &hit.outcome
        else {
            return;
        };
        if !*healing {
            if support.hp_absorb {
                self.hp = self.hp.saturating_add(i64::from(*points / 10));
            }
            if support.mp_absorb {
                self.mp = self.mp.saturating_add(i64::from(*points / 100));
            }
        }
        if !definition.damage.modifiers.contains(&Modifier::Drain) {
            return;
        }
        let both = definition.damage.modifiers.contains(&Modifier::DrainHPMP);
        let sign = if *healing { -1 } else { 1 };
        if both || matches!(resource, ResourceKind::Hp) {
            self.hp = self
                .hp
                .saturating_add(i64::from((*points).min(hit.before.vitals.hp)) * sign);
        }
        if both || matches!(resource, ResourceKind::Mp) {
            self.mp = self
                .mp
                .saturating_add(i64::from((*points).min(u32::from(hit.before.vitals.mp))) * sign);
        }
    }

    /// Applies accumulated transfers and appends HP then MP groups with boundary snapshots.
    ///
    /// Source immunity suppresses amounts. Dead sources retain their resources;
    /// an HP transfer that kills the source suppresses its subsequent MP transfer.
    pub fn finish(
        &self,
        action: &ActionId,
        actor: &ActorId,
        definition: &ActionDefinition,
        flags: &ActorFlags,
        source: &mut ActorSnapshot,
        groups: &mut Vec<VisualGroup>,
    ) {
        let immune = flags.nullifies(&definition.damage.calculation.lane)
            || source.statuses.intersects(&StatusSet::AMOUNT_IMMUNE);
        for (delta, resource) in [(self.hp, ResourceKind::Hp), (self.mp, ResourceKind::Mp)] {
            if delta == 0 || source.statuses.contains(&StatusEffect::Death) {
                continue;
            }
            let before = source.clone();
            let healing = delta > 0;
            // Each hit contributes u32 points; saturation bounds malformed oversized batches.
            let points = if immune {
                0
            } else {
                delta.unsigned_abs().min(u64::from(u32::MAX)) as u32
            };
            let (current, maximum) = match resource {
                ResourceKind::Hp => (source.vitals.hp, source.vitals.hp_max),
                ResourceKind::Mp => (u32::from(source.vitals.mp), u32::from(source.vitals.mp_max)),
            };
            let next = if healing {
                current.saturating_add(points).min(maximum)
            } else {
                current.saturating_sub(points)
            };
            match resource {
                ResourceKind::Hp => {
                    source.vitals.hp = next;
                    if current != 0 && next == 0 {
                        source.statuses.insert(&StatusEffect::Death);
                    }
                }
                ResourceKind::Mp => source.vitals.mp = next as u16,
            }
            groups.push(VisualGroup {
                kind: VisualGroupKind::AfterAction,
                hits: vec![HitResult {
                    id: ResultId {
                        action: *action,
                        group: groups.len(),
                        hit: 0,
                    },
                    target: *actor,
                    outcome: HitOutcome::Amount {
                        points,
                        resource,
                        healing,
                        critical: false,
                    },
                    presentation: HitPresentation {
                        reaction: ActorReaction::Transfer,
                        sound: None,
                        impact: None,
                        shield: None,
                    },
                    secondary_reaction: false,
                    messages: Vec::new(),
                    before,
                    after: source.clone(),
                    final_death: false,
                }],
            });
        }
    }
}
