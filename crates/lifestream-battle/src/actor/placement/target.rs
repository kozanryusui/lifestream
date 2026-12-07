//! Applies action-relative facing and home-position requests.
//!
//! Playback supplies acting and target subjects. Requests read current fixed poses
//! before changing placement, so later instructions see the preceding writes.
//! Individual facing retains a target approach heading for movement and reactions.
//! Subject placement moves the actor in front of the subject along its base facing
//! or along its approach facing.

use super::{ActorExtent, ActorHome, ActorRole, PlacementData};
use super::{PlacementDataItem, PlacementDataReadOnlyItem};
use crate::{
    action::target::FormationGroup,
    catalog::BATTLE_SCALE,
    presentation::{
        action::{PlaybackBindings, PlaybackSubject},
        selection::{EffectFamily, PlaybackPlan},
    },
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{battle::ActorMovement, BattleLayout};
use std::f32::consts::PI;

/// Applies action-relative placement and reports whether the request belongs here.
///
/// Group centers use horizontal bounds with world Y zero. All placement reads
/// precede their dependent writes. The bindings stay authoritative for the group.
pub(in crate::actor) fn apply(
    operation: &ActorMovement,
    actor: Entity,
    arrangement: &BattleLayout,
    bindings: &PlaybackBindings,
    plan: &PlaybackPlan,
    placements: &mut Query<PlacementData>,
    extents: &Query<&ActorExtent>,
) -> Result<bool> {
    match operation {
        ActorMovement::FaceTarget => match bindings.subject {
            PlaybackSubject::Actor(target) => {
                if bindings.acting == target
                    || (matches!(plan.family, EffectFamily::EnemySkill)
                        && plan.effect == Some(0x15))
                {
                    return Ok(true);
                }
                let PlacementDataReadOnlyItem {
                    samples: target_pose,
                    ..
                } = placements
                    .get(target)
                    .context("target placement is absent")?;
                let destination = target_pose.current.translation;
                let PlacementDataItem {
                    samples: mut pose, ..
                } = placements
                    .get_mut(actor)
                    .context("actor placement is absent")?;
                let offset = destination - pose.current.translation;
                let facing = Quat::from_rotation_y(offset.x.atan2(offset.z));
                pose.current.rotation = facing;
                let PlacementDataItem {
                    facing: mut approach,
                    ..
                } = placements
                    .get_mut(target)
                    .context("target approach facing is absent")?;
                approach.rotation = facing * Quat::from_rotation_y(PI);
            }
            PlaybackSubject::Group => match arrangement {
                BattleLayout::SideAttack
                | BattleLayout::PincerAttack2
                | BattleLayout::SideAttack2
                | BattleLayout::SideAttack3 => {
                    let PlacementDataReadOnlyItem { home, .. } =
                        placements.get(actor).context("actor placement is absent")?;
                    let opposite = opposite_base(home);
                    for PlacementDataItem { role, mut home, .. } in placements.iter_mut() {
                        if matches!(role, ActorRole::Enemy) {
                            home.facing = opposite;
                        }
                    }
                }
                BattleLayout::PincerAttack => {
                    let mut first = false;
                    let mut second = false;
                    for target in &bindings.targets {
                        let PlacementDataReadOnlyItem { relations, .. } =
                            placements
                                .get(*target)
                                .context("target placement is absent")?;
                        let relations = relations.context("target formation group is absent")?;
                        first |= relations.group == FormationGroup::FirstOuter;
                        second |= relations.group == FormationGroup::SecondOuter;
                    }
                    let PlacementDataItem {
                        samples: mut pose, ..
                    } = placements
                        .get_mut(actor)
                        .context("actor placement is absent")?;
                    if first {
                        pose.current.rotation = Quat::IDENTITY;
                    }
                    if second {
                        pose.current.rotation = Quat::from_rotation_y(-PI);
                    }
                }
                _ => {}
            },
        },
        ActorMovement::FaceMaskCenter => {
            ensure!(
                !bindings.targets.is_empty(),
                "mask-center facing has no targets"
            );
            let mut minimum = Vec3::splat(f32::INFINITY);
            let mut maximum = Vec3::splat(f32::NEG_INFINITY);
            for target in &bindings.targets {
                let PlacementDataReadOnlyItem { samples: pose, .. } = placements
                    .get(*target)
                    .context("target placement is absent")?;
                minimum = minimum.min(pose.current.translation);
                maximum = maximum.max(pose.current.translation);
            }
            let center = (minimum + maximum) * 0.5;
            let PlacementDataItem {
                samples: mut pose, ..
            } = placements
                .get_mut(actor)
                .context("actor placement is absent")?;
            let offset = center - pose.current.translation;
            pose.current.rotation = Quat::from_rotation_y(offset.x.atan2(offset.z));
        }
        ActorMovement::PlaceWithCue { distance, height }
        | ActorMovement::PlaceFromTarget { distance, height }
        | ActorMovement::PlaceFromTargetAlternate { distance, height } => {
            // A group subject places the actor in front of its first recipient.
            let subject = match bindings.subject {
                PlaybackSubject::Actor(target) => target,
                PlaybackSubject::Group => *bindings
                    .targets
                    .first()
                    .context("placement group has no targets")?,
            };
            let cue = matches!(operation, ActorMovement::PlaceWithCue { .. });
            let PlacementDataReadOnlyItem {
                home,
                facing: approach,
                samples: subject_pose,
                ..
            } = placements
                .get(subject)
                .context("placement subject is absent")?;
            // The cue form follows the subject's base facing; the target forms follow the
            // heading of the latest approach toward the subject.
            let heading = if cue { home.facing } else { approach.rotation };
            let origin = subject_pose.current.translation;
            let subject_scale = subject_pose.current.scale.x;
            let extent = extents
                .get(subject)
                .context("placement subject extent is absent")?
                .distance;
            let PlacementDataItem {
                samples: mut pose, ..
            } = placements
                .get_mut(actor)
                .context("actor placement is absent")?;
            let offset =
                f32::from(*distance) * BATTLE_SCALE * pose.current.scale.x + extent * subject_scale;
            let mut destination = origin + heading * Vec3::Z * offset;
            // The height operand is native Y, which maps to Bevy -Y.
            destination.y = -f32::from(*height) * BATTLE_SCALE;
            ensure!(destination.is_finite(), "subject placement is non-finite");
            pose.current.translation = destination;
            if cue {
                // The actor turns back along the subject's heading to face the subject.
                pose.current.rotation = heading * Quat::from_rotation_y(PI);
            }
        }
        ActorMovement::LatchActingHomeXZ => {
            let PlacementDataItem {
                mut home,
                samples: pose,
                ..
            } = placements
                .get_mut(bindings.acting)
                .context("acting placement is absent")?;
            home.position.x = pose.current.translation.x;
            home.position.z = pose.current.translation.z;
        }
        ActorMovement::FaceArrangement => {
            let PlacementDataReadOnlyItem { role, .. } =
                placements.get(actor).context("actor placement is absent")?;
            let target = match bindings.subject {
                PlaybackSubject::Actor(target) => Some(target),
                PlaybackSubject::Group => None,
            };
            let opposite = match (arrangement, role) {
                (
                    BattleLayout::SideAttack
                    | BattleLayout::PincerAttack2
                    | BattleLayout::SideAttack2,
                    ActorRole::Enemy,
                ) => true,
                (BattleLayout::PincerAttack, ActorRole::Party) => {
                    target.is_some_and(|target| actor != target || actor != bindings.acting)
                }
                _ => return Ok(false),
            };
            if opposite {
                let counterpart = if actor == bindings.acting {
                    target.context("formation facing requires an individual result recipient")?
                } else {
                    bindings.acting
                };
                let PlacementDataReadOnlyItem { home, .. } = placements
                    .get(counterpart)
                    .context("counterpart placement is absent")?;
                let facing = opposite_base(home);
                let PlacementDataItem {
                    mut home,
                    samples: mut pose,
                    ..
                } = placements
                    .get_mut(actor)
                    .context("actor placement is absent")?;
                home.facing = facing;
                pose.current.rotation = facing;
            } else {
                let PlacementDataItem {
                    home,
                    samples: mut pose,
                    ..
                } = placements
                    .get_mut(actor)
                    .context("actor placement is absent")?;
                pose.current.rotation = home.facing;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Selects the half-turn base facing opposite a counterpart's native base yaw.
///
/// Native yaw zero selects `0x800`; other yaw values select zero. Bevy Y rotation
/// negates native yaw. Machine epsilon permits quaternion conversion roundoff.
fn opposite_base(home: &ActorHome) -> Quat {
    if home.facing.dot(Quat::IDENTITY).abs() >= 1.0 - f32::EPSILON {
        Quat::from_rotation_y(-PI)
    } else {
        Quat::IDENTITY
    }
}
