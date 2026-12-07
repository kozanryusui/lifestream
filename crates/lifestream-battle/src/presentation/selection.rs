//! Selects actor choreography and effect/camera bindings for resolved actions.
//!
//! Playback reads the retained command and immutable results before replacing an
//! actor stream. Enemy definitions supply stream and camera overrides. The result
//! order supplies occurrence identities; target bindings retain first occurrence
//! order for actor-relative requests.

use crate::{
    action::result::{ActionResult, ActorReaction, FailurePresentation},
    ai::catalog::SceneActions,
    camera::PREVIOUS_CAMERA,
    combatant::{enemy::EnemyMember, ActorId, ActorSource},
    quirks,
    turn::command::BattleCommand,
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::catalog::WIND_SPELLS;

use anyhow::{bail, ensure, Context, Result};
use std::collections::VecDeque;

/// Lists the actor streams of kernel attacks `0x60` through `0x7f`; absent attacks keep the command's stream.
const FOLLOW_UP_STREAMS: [Option<u8>; 32] = [
    None,
    None,
    Some(0x3c),
    Some(0x3d),
    Some(0x3e),
    Some(0x3f),
    Some(0x40),
    Some(0x41),
    Some(0x42),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(0x40),
    Some(0x41),
    Some(0x42),
    Some(0x43),
    Some(0x44),
    Some(0x45),
    Some(0x46),
    Some(0x47),
    Some(0x43),
    Some(0x48),
    Some(0x44),
    None,
    None,
    None,
    None,
    None,
];

/// Actor stream of Beat Rush, the first reel strike of Tifa's Limit.
const BEAT_RUSH_STREAM: u8 = 0x3c;

/// Selects the dispatch family consumed by effect preparation and startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EffectFamily {
    /// Uses the acting character's weapon effect.
    Weapon,
    /// Uses a Magic definition's effect.
    Magic,
    /// Uses a Summon definition's effect.
    Summon,
    /// Uses an Enemy Skill definition's effect.
    EnemySkill,
    /// Uses a Limit definition's effect.
    Limit,
    /// Uses an Item definition's effect.
    Item,
    /// Uses a scene enemy definition's effect.
    Enemy,
    /// Uses the Coin command's fixed coin scatter, selector zero.
    Coin,
    /// Uses the Throw command's weapon model; the selector is the thrown weapon's index.
    Throw,
}

/// Retains choreography selected before actor execution begins.
#[derive(Debug)]
pub(crate) struct PlaybackPlan {
    /// Source model-table stream selector retained for this action.
    pub stream: u8,
    /// Command-selected effect table domain.
    pub family: EffectFamily,
    /// Definition-selected family-local effect identity; absent weapon selectors use actor cues.
    pub effect: Option<u8>,
    /// Selected camera identity; absence selects camera id `-1` and [`PREVIOUS_CAMERA`] keeps the previous camera.
    pub camera: Option<u16>,
    /// First-occurrence target identities for actor placement, in result order.
    pub targets: Vec<ActorId>,
    /// Acting streams that play in order after the source stream releases; playback waits for them.
    ///
    /// A failed party command with a failure message plays stream `0x3b` while the
    /// message shows. A party command that fails by default plays stream 3, which
    /// steps forward and writes the home position, then stream 4, which steps back
    /// by `0x204` and writes it again, so the home position ends where it started.
    pub closing: VecDeque<u8>,
    /// Model stream that the source stream continues with once it starts its effect.
    ///
    /// A reel Limit whose first strike is not Beat Rush plays the opening of
    /// Beat Rush's stream `0x3c` (the aura, the limit sound, the action message
    /// and the effect start with its motion bank), then the strike's stream.
    pub continuation: Option<u8>,
}

/// Selects choreography for a supported command and its immutable results.
///
/// Enemy stream and camera choices use the first matching attack binding.
/// `frogged` reports Frog among the acting enemy's statuses settled before the
/// action; it then replaces the binding's stream with a Frog model stream.
/// Item selection uses the resolved party-side target mask. Result occurrences
/// remain in the result groups when target bindings collapse duplicate identities.
///
/// `quadra_repeat` selects a Quadra Magic cast after the first. Except for Summon,
/// such a cast starts its effect without actor motion and selects camera id `-1`.
pub(crate) fn select(
    command: &BattleCommand,
    quadra_repeat: bool,
    source: &ActorSource,
    frogged: bool,
    enemy: Option<&EnemyMember>,
    scene: Option<&SceneActions>,
    catalog: Option<&ItemCatalog>,
    result: &ActionResult,
    target_sources: &[(ActorId, ActorSource)],
) -> Result<PlaybackPlan> {
    let mut targets = Vec::new();
    let group = result
        .groups
        .first()
        .context("action has no visual group")?;
    for hit in &group.hits {
        if !targets.contains(&hit.target) {
            targets.push(hit.target);
        }
    }
    ensure!(!targets.is_empty(), "playback group has no result targets");
    ensure!(
        targets
            .iter()
            .all(|target| target_sources.iter().any(|(id, _)| id == target)),
        "playback target identity is absent"
    );
    let mut camera = *result
        .definition
        .presentation
        .cameras
        .get(usize::from(targets.len() > 1))
        .context("camera selection is absent")?;
    // A failed casting plays its failure stream without an effect or camera.
    if let Some(failure) = &result.failure {
        let FailurePresentation::Stream(stream) = failure else {
            bail!("a silent failure plays without a stream");
        };
        let stream = *stream;
        let failing = !matches!(command, BattleCommand::Change | BattleCommand::RestoreModel);
        let message = group.hits.iter().any(|hit| !hit.messages.is_empty());
        let closing = [
            (failing && message).then_some(0x3b),
            (failing && stream == 3).then_some(4),
        ]
        .into_iter()
        .flatten()
        .collect();
        return Ok(PlaybackPlan {
            stream,
            family: EffectFamily::Weapon,
            effect: None,
            camera: None,
            targets,
            closing,
            continuation: None,
        });
    }
    let mut continuation = None;
    let (mut stream, family) = match command {
        BattleCommand::PoisonTick => (0x2e, EffectFamily::Enemy),
        BattleCommand::DeathSentence | BattleCommand::SelfEffect { .. } => {
            (0x34, EffectFamily::Magic)
        }
        BattleCommand::DeathResponse if matches!(source, ActorSource::Enemy { .. }) => {
            (0x2f, EffectFamily::Enemy)
        }
        BattleCommand::Attack { .. } if matches!(source, ActorSource::Party { .. }) => {
            // Command 0x01 supplies stream 0x14 before physical attribute loading.
            (0x14, EffectFamily::Weapon)
        }
        BattleCommand::Magic { ability, .. } if matches!(source, ActorSource::Party { .. }) => {
            // Attack 0x36 overrides the ordinary Magic stream 0x1d. The Wind
            // spells copy enemy attacks, so they play enemy effects.
            (
                if ability.raw() == 0x36 { 0x34 } else { 0x1d },
                if WIND_SPELLS.contains(&ability.raw()) {
                    EffectFamily::Enemy
                } else {
                    EffectFamily::Magic
                },
            )
        }
        // Limit streams follow the attack's position among the character's assigned attacks.
        BattleCommand::Limit { attack, .. } => {
            let ActorSource::Party { character, .. } = source else {
                bail!("only party actors use Limit commands");
            };
            let ordinal = catalog
                .and_then(|catalog| catalog.limit_ordinal(character, *attack))
                .context("Limit attack has no assigned position")?;
            (0x3c + ordinal, EffectFamily::Limit)
        }
        // A summon's follow-up keeps the summon stream 0x1f and its effect family.
        BattleCommand::FollowUp { summon: true, .. } => (0x1f, EffectFamily::Summon),
        BattleCommand::FollowUp { attack, .. } | BattleCommand::Transformed { attack, .. } => {
            (follow_up_stream(*attack)?, EffectFamily::Limit)
        }
        // Slots keep the Limit's stream; a summon outcome plays a summon effect.
        BattleCommand::Slots { attack, summon, .. } => {
            let ActorSource::Party { character, .. } = source else {
                bail!("only party actors use Limit commands");
            };
            let ordinal = catalog
                .and_then(|catalog| catalog.limit_ordinal(character, *attack))
                .context("Limit attack has no assigned position")?;
            let family = if summon.is_some() {
                EffectFamily::Summon
            } else {
                EffectFamily::Limit
            };
            (0x3c + ordinal, family)
        }
        // The closing pass after the last reel strike plays stream 0x47.
        BattleCommand::Reels { strikes, pass } => {
            let stream = strikes
                .get(*pass)
                .map_or(Ok(0x47), |strike| follow_up_stream(strike.attack))?;
            // Only Beat Rush's stream opens the Limit; the other strike
            // streams continue it.
            if *pass == 0 && stream != BEAT_RUSH_STREAM && stream != 0x47 {
                continuation = Some(stream);
                (BEAT_RUSH_STREAM, EffectFamily::Limit)
            } else {
                (stream, EffectFamily::Limit)
            }
        }
        // Command 0x0d supplies stream 0x1e.
        BattleCommand::EnemySkill { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x1e, EffectFamily::EnemySkill)
        }
        // Commands 0x05 and 0x11 supply streams 0x22 and 0x24.
        BattleCommand::Steal { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x22, EffectFamily::Weapon)
        }
        BattleCommand::Mug { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x24, EffectFamily::Weapon)
        }
        BattleCommand::Slash { slash, pass, .. } if matches!(source, ActorSource::Party { .. }) => {
            if *pass > 0 {
                // Later passes keep the previous camera (camera id -4).
                camera = Some(PREVIOUS_CAMERA);
            }
            (slash.stream(*pass), EffectFamily::Weapon)
        }
        // Command 0x0b supplies stream 0x2c.
        BattleCommand::Manipulate { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x2c, EffectFamily::Weapon)
        }
        // Command 0x08 supplies stream 0x21.
        BattleCommand::Throw { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x21, EffectFamily::Throw)
        }
        // Command 0x07 supplies stream 0x21.
        BattleCommand::Coin { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x21, EffectFamily::Coin)
        }
        // Command 0x0a supplies stream 0x2a.
        BattleCommand::Deathblow { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x2a, EffectFamily::Weapon)
        }
        // Command 0x09 supplies stream 0x28.
        BattleCommand::Morph { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x28, EffectFamily::Weapon)
        }
        // Command 0x06 supplies stream 0x26.
        BattleCommand::Sense { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x26, EffectFamily::Weapon)
        }
        // Command 0x03 supplies stream 0x1f.
        BattleCommand::Summon { .. } if matches!(source, ActorSource::Party { .. }) => {
            (0x1f, EffectFamily::Summon)
        }
        BattleCommand::Item { .. } if matches!(source, ActorSource::Party { .. }) => {
            let party_target = targets.iter().any(|target| {
                target_sources
                    .iter()
                    .any(|(id, source)| id == target && matches!(source, ActorSource::Party { .. }))
            });
            (if party_target { 0x20 } else { 0x21 }, EffectFamily::Item)
        }
        BattleCommand::SceneAttack { attack, .. }
            if matches!(source, ActorSource::Enemy { .. }) =>
        {
            let enemy = enemy.context("enemy definition binding is absent")?;
            let binding = scene
                .and_then(|scene| scene.enemies.get(usize::from(enemy.group)))
                .and_then(|bindings| bindings.iter().find(|binding| binding.attack == *attack))
                .context("enemy attack choreography is absent")?;
            if let Some(selected) = &binding.camera {
                camera = Some(*selected);
            }
            let family = match *attack {
                0..=0x37 => EffectFamily::Magic,
                0x38..=0x47 => EffectFamily::Summon,
                0x48..=0x5f => EffectFamily::EnemySkill,
                0x60..=0xff => EffectFamily::Limit,
                _ => EffectFamily::Enemy,
            };
            // A frogged enemy plays a Frog model stream for command 0x20: stream
            // 0x14 for an attack without a visual effect (0xff) and 0x1d for the
            // others. Stream 0x34 stays.
            let stream = match (frogged, binding.animation) {
                (false, stream) | (true, stream @ 0x34) => stream,
                (true, _) if result.definition.presentation.effect.is_none() => 0x14,
                (true, _) => 0x1d,
            };
            (stream, family)
        }
        _ => bail!("command has no actor playback selection for {source:?}"),
    };
    // Several recipients, or a Long Range reach past row 15, select the group stream.
    if matches!(source, ActorSource::Party { .. }) && (targets.len() > 1 || result.ranged) {
        stream = match stream {
            0x14 | 0x22 | 0x24 | 0x26 | 0x28 | 0x2a | 0x2c => stream + 1,
            _ => stream,
        };
    }
    if let ActorSource::Party { character, .. } = source {
        stream = quirks::sephiroth::command_stream(character, stream);
    }
    if quadra_repeat && !matches!(command, BattleCommand::Summon { .. }) {
        // Stream 0x34 prepares and starts the effect without actor motion.
        stream = 0x34;
        camera = None;
    }
    if group
        .hits
        .iter()
        .any(|hit| matches!(hit.presentation.reaction, ActorReaction::Cover { .. }))
    {
        camera = None;
    }
    Ok(PlaybackPlan {
        stream,
        family,
        effect: result.definition.presentation.effect,
        camera,
        targets,
        closing: VecDeque::new(),
        continuation,
    })
}

/// Selects the actor stream of a kernel attack from `0x60` that continues a command.
fn follow_up_stream(attack: u16) -> Result<u8> {
    u8::try_from(attack)
        .ok()
        .and_then(|attack| attack.checked_sub(0x60))
        .and_then(|index| FOLLOW_UP_STREAMS.get(usize::from(index)))
        .and_then(|stream| *stream)
        .context("follow-up attack has no actor stream")
}
