//! Runs effect entries written as Rust tick code.
//!
//! A behavior owns the state of an invocation. The effect runtime calls it once
//! per unpaused battle frame, starting at age zero, until it returns. Each call
//! starts operations through [`Branch`] handles. The runtime checks, binds and
//! submits them in call order after the call ends, so later operations in a
//! tick see the anchors, slots and fields that earlier operations publish.
//!
//! Behaviors receive resolved Dice faces and a checked source pose from the runtime.
//! Other placement, actor points, results and assets resolve when the runtime
//! binds an operation. Binding failures fault the
//! invocation and release its presentation children.
//!
//! Behaviors draw random values from [`EffectContext::random`], the invocation's
//! seeded visual stream. Replays with the same seed repeat every draw.
//!
//! # Branches
//!
//! | Branch input | Effect on bound operations |
//! | --- | --- |
//! | `recipient: None` | Uses invocation-wide slots and placement. |
//! | `recipient: Some(index)` | Selects the result recipient for recipient anchors and reveals; its slots shadow invocation-wide slots. |
//! | `birth` | Selects cyclic sprite choices and indexed distributions, such as ring radius steps. |

/// Holds operations that a behavior starts at later ages.
pub use super::timeline::Timeline;

use crate::action::DiceFace;
use crate::camera::scene::CameraPose;
use crate::effect::{
    recipe::EffectOperation,
    runtime::{EffectEmission, EffectStep},
};

use anyhow::{ensure, Context, Result};
use bevy::prelude::{GlobalTransform, IVec3, Quat, Vec2, Vec3};
use rand::rngs::SmallRng;
use std::{ops::Range, panic::Location};

/// Maximum bound recipients accepted by recipient branches.
const MAX_RECIPIENTS: usize = 4096;

/// Defines the invocation state and tick code of a behavior entry.
///
/// Scripts declare a behavior value in static storage; each invocation starts
/// from a clone of it. The runtime holds the state until root return, fault or
/// scope removal.
pub trait EffectBehavior: Send + Sync {
    /// Starts the current tick's operations and reports whether the root flow returns.
    ///
    /// An error faults the invocation. Operations started in the failing tick are discarded.
    fn tick(&mut self, context: &mut EffectContext<'_>) -> Result<Flow>;
}

/// Constructs invocation state from a behavior value.
///
/// Scripts declare values in static storage; runtime-authored definitions own them.
pub trait BehaviorTemplate: Send + Sync {
    /// Returns fresh invocation state.
    fn start(&self) -> Box<dyn EffectBehavior>;
}

impl<T: EffectBehavior + Clone + 'static> BehaviorTemplate for T {
    fn start(&self) -> Box<dyn EffectBehavior> {
        Box::new(self.clone())
    }
}

impl BehaviorTemplate for &'static dyn BehaviorTemplate {
    fn start(&self) -> Box<dyn EffectBehavior> {
        (**self).start()
    }
}

/// Selects the birth interval between recipient branches.
#[derive(Clone, Copy)]
pub enum RecipientSpacing {
    /// Starts each branch the same number of battle frames after the previous one.
    Fixed(
        /// Interval in battle frames; zero starts every branch together.
        u32,
    ),
    /// Starts small recipient groups together and staggers larger groups.
    Above {
        /// Recipient count above which branches stagger.
        count: usize,
        /// Interval in battle frames used for staggered groups.
        ticks: u32,
    },
}

/// Lists the emitter body indices that start at `age`.
///
/// The emitter starts at `start` and begins `count` bodies `interval` ticks
/// apart; a zero interval begins every body at `start`. Ages use battle frames.
pub fn births(age: u32, start: u32, count: u32, interval: u32) -> Range<u32> {
    let Some(offset) = age.checked_sub(start) else {
        return 0..0;
    };
    if interval == 0 {
        return if offset == 0 { 0..count } else { 0..0 };
    }
    let index = offset / interval;
    if offset % interval == 0 && index < count {
        index..index + 1
    } else {
        0..0
    }
}

/// Reports the root flow state after a behavior tick.
pub enum Flow {
    /// Calls the behavior again on the next eligible tick.
    Running,
    /// Releases the root's continuation hold and calls the behavior again on the next eligible tick.
    ///
    /// The root holds the action no longer, as if it had returned, and parts
    /// that later ticks start are detached: they do not hold the action. Parts
    /// started up to the release tick hold until they end. Use it when the
    /// original's owner continues in the actor callback pool. Operations that
    /// reveal results fault the invocation after the release. A fault after the
    /// release cancels the invocation's tails without canceling the action.
    /// Release latches.
    Release,
    /// Ends execution after this tick's operations; visual tails continue.
    Return,
}

impl Flow {
    /// Returns [`Flow::Return`] when `done` holds and [`Flow::Running`] otherwise.
    pub const fn until(done: bool) -> Self {
        if done {
            Self::Return
        } else {
            Self::Running
        }
    }
}

/// Supplies the acting actor's attachment, facing and extent for procedural effect motion.
#[derive(Clone)]
pub struct EffectSource {
    /// Actor-owned attachment zero position in Bevy world units, sampled during this fixed tick.
    pub position: Vec3,
    /// Actor-owned base placement position in Bevy world units, without active staging.
    pub placement: Vec3,
    /// Actor-owned positions of the package attachment selectors in Bevy world units, sampled during this fixed tick; absent for negative selectors.
    pub attachments: [Option<Vec3>; 16],
    /// Actor-owned unit quaternion in Bevy world axes, sampled during this fixed tick.
    pub rotation: Quat,
    /// Actor-owned model distance in Bevy world units; zero for models without extent metadata.
    pub extent: f32,
}

/// Supplies a result recipient's or a bound actor's sampled placement for procedural effect motion.
#[derive(Clone)]
pub struct EffectRecipient {
    /// Actor-owned first attachment position in Bevy world units, sampled during this fixed tick.
    pub position: Vec3,
    /// Actor-owned base placement position in Bevy world units, without active staging.
    pub placement: Vec3,
    /// Actor-owned base facing as a unit quaternion in Bevy world axes, without active staging.
    pub rotation: Quat,
    /// Actor-owned positions of the package attachment selectors in Bevy world units; absent for negative selectors.
    pub attachments: [Option<Vec3>; 16],
    /// Actor-owned number of published model points; [`PointSelection::Index`](crate::effect::recipe::PointSelection::Index) addresses `0..points`.
    pub points: usize,
    /// Actor-owned model distance in Bevy world units; zero for models without extent metadata.
    pub extent: f32,
    /// Actor-owned model distance times the published root scale, in Bevy world units.
    ///
    /// The root scale includes placement and Small scaling, so a Mini recipient
    /// reports half of [`EffectRecipient::extent`]. Zero for models without extent metadata.
    pub scaled_extent: f32,
    /// Actor-owned shadow X/Z multipliers from the unsigned Q12 model words; zero for models without metadata.
    pub shadow: Vec2,
    /// Actor-owned world Y of the lowest (X) and the highest (Y) published model point in Bevy world units, sampled during this fixed tick.
    pub heights: Vec2,
    /// Formation-owned original actor index: party slots 0..=2, enemy formation slots `4 + slot` (4..=9).
    pub identity: u16,
}

/// Describes the resolved outcome of a bound result occurrence.
///
/// [`EffectContext::outcomes`] lists these in recipient order. Resolution fixes
/// them before the effect starts; they do not change while it runs.
#[derive(Clone, Copy)]
pub struct EffectOutcome {
    /// Displayed resource points of an amount result; absent for misses, numberless hits, instant Death, restoration and reflection.
    ///
    /// The original's displayed word holds these points, or a negative sentinel
    /// in the absent cases.
    pub amount: Option<u32>,
    /// Reports whether the action succeeded on the recipient; a miss reports false.
    pub hit: bool,
    /// Reports whether this occurrence leaves its recipient dead after it was alive before.
    pub killed: bool,
    /// Reports whether this is the first occurrence of its recipient actor.
    pub first: bool,
    /// Reports whether the action removes the recipient from the battle, as Remove and escapes do.
    ///
    /// [`EffectOperation::ReleaseRecipient`](crate::effect::recipe::EffectOperation::ReleaseRecipient)
    /// takes such a recipient off the display when its result commits.
    pub removed: bool,
}

/// Describes a combat actor that was a living target when the effect started.
///
/// [`EffectContext::living`] lists these in ascending identity order;
/// [`EffectAnchor::living`](crate::effect::recipe::EffectAnchor::living) addresses the same order.
#[derive(Clone, Copy)]
pub struct LivingActor {
    /// Formation-owned side: set for party members, clear for enemies.
    pub party: bool,
    /// Index of the actor's first occurrence among the bound result recipients; absent for other actors.
    pub recipient: Option<usize>,
}

/// Supplies the invocation clock, resolved inputs and randomness and collects a tick's operations.
///
/// The runtime builds the context for a tick; borrowed inputs stay valid for
/// that tick only.
pub struct EffectContext<'a> {
    /// Invocation age of this tick in battle frames, starting at zero.
    pub age: u32,
    /// Number of bound result recipients; zero for visual-only invocations.
    ///
    /// More than one bound occurrence is the original's grouped presentation,
    /// which selects alternate trees for some spells.
    pub recipients: usize,
    /// Resolution-owned outcome of each bound recipient, in recipient order; empty for visual-only invocations.
    pub outcomes: Vec<EffectOutcome>,
    /// Reports whether every bound recipient is the action's source actor.
    ///
    /// A follow-up whose recipients all died binds the acting actor alone, so
    /// definitions can skip visuals that need another recipient. Visual-only
    /// invocations report false.
    pub source_only: bool,
    /// Reports whether the resolved action queues a follow-up with recipients.
    ///
    /// A follow-up without living recipients plays on the acting actor alone
    /// and reports false. Visual-only invocations report false.
    pub follow_up: bool,
    /// Scene-owned battle-scoped effect control word as it stood before this tick.
    ///
    /// [`EffectOperation::ShareFlags`](crate::effect::recipe::EffectOperation::ShareFlags)
    /// writes it; the writes of earlier invocations in the same pass are visible.
    pub shared_flags: u32,
    /// Number of caller-bound actor slots, `0..=10`, selectable by actor anchors.
    pub actors: usize,
    /// Actor-owned placement of the caller-bound actor slots, sampled during this fixed tick in slot order.
    ///
    /// An entry is absent when its actor has no checked attachment.
    pub actor_points: Vec<Option<EffectRecipient>>,
    /// Actor-owned placement of every formation actor with a checked attachment, sampled during this fixed tick.
    ///
    /// Entries follow ascending [`EffectRecipient::identity`]; they let
    /// definitions address actors that the action does not bind, such as the
    /// original's fixed actor masks.
    pub formation: &'a [EffectRecipient],
    /// Resolution-owned Dice faces in draw order; empty for other actions and visual invocations.
    pub dice: Vec<DiceFace>,
    /// Caller-captured invocation position in Bevy world units, fixed for the invocation.
    pub origin: Vec3,
    /// Actor-owned source pose for this tick; absent when no checked action attachment is available.
    pub source: Option<EffectSource>,
    /// Actor-owned world transforms of the source's published model points, indexed by model point, sampled during this fixed tick.
    ///
    /// Index zero is the motion root. A frame maps a point-local offset in
    /// Bevy world units, with native `(x, y, z)` as `(x, -y, -z) * 0.01`, to
    /// its Bevy world position, as the original transforms local points by a
    /// model-point matrix. The list is empty when [`Self::source`] is absent.
    pub source_frames: &'a [GlobalTransform],
    /// Actor-owned placement of the bound recipients, sampled during this fixed tick in recipient order.
    ///
    /// An entry is absent when its recipient has no checked attachment.
    /// Visual-only invocations supply no entries.
    pub recipient_points: Vec<Option<EffectRecipient>>,
    /// Living targets when the effect started, in ascending identity order; empty for visual-only invocations.
    pub living: &'a [LivingActor],
    /// Camera-owned eye and focus published before this fixed tick, in Bevy world units.
    ///
    /// Definitions whose motion follows the battle camera read it once per tick.
    /// It is absent when the invocation's battle root has no camera rig.
    pub camera: Option<&'a CameraPose>,
    /// Reports whether the stage style draws auxiliary models through stage track 1 instead of the view.
    ///
    /// Only the scrolling-pairs style (style 2, stage 18) does. A view turn
    /// that the original applies to the drawn scene then turns these models
    /// too. It stays fixed for the battle scene.
    pub auxiliary_on_stage: bool,
    /// Arena-owned phase of each stage transform track in Q12 turns (`0x1000` per turn), in track order.
    ///
    /// Rotating tracks report their angle after this battle frame's step;
    /// other tracks report `None`. Stage style 4 (stage 57) rotates tracks 1,
    /// 2 and 3 about native Z by `+8`, `+6` and `+4` per frame. The list is
    /// empty when the invocation's battle root has no stage.
    pub stage_angles: &'a [Option<i16>],
    /// Reports whether the invocation's root has returned or released and its holding parts had ended by the previous update.
    ///
    /// This is the original's empty primary effect task pool as an actor-pool
    /// worker reads it: the last primary worker retires on update `n`, and a
    /// released root reads `true` from update `n + 1`. A root that has not
    /// released reads `false`.
    pub drained: bool,
    /// Invocation-owned visual random stream, returned to operation binding after the tick.
    ///
    /// Gameplay randomness and render frequency do not drive it.
    pub random: SmallRng,
    /// Returns the source's Euler angles of an attachment selector's joint on demand.
    source_angles: Option<&'a dyn Fn(usize) -> Option<IVec3>>,
    /// Operations started during this tick and the remaining work budget.
    pub(in crate::effect) tick: TickSteps,
    /// Names of the condition waits that [`Self::wait_expired`] ended during this tick.
    pub(in crate::effect) expired_waits: Vec<&'static str>,
}

/// Collects the operations that a tick starts and checks them against the tick's budget.
pub(in crate::effect) struct TickSteps {
    /// Operations started during this tick, in call order.
    pub(in crate::effect) steps: Vec<EffectStep>,
    /// Remaining expanded operation count for this tick.
    remaining: usize,
    /// Number of bound result recipients that recipient branches may select.
    recipients: usize,
}

/// Supplies the resolved inputs of an invocation tick to [`EffectContext`].
///
/// Each field sets the [`EffectContext`] field of the same name; see there
/// for units and ownership. The default describes a visual-only invocation
/// without actors, camera or stage.
#[derive(Default)]
pub(crate) struct TickInputs<'a> {
    /// Number of bound result recipients.
    pub recipients: usize,
    /// Outcome of each bound recipient, in recipient order.
    pub outcomes: Vec<EffectOutcome>,
    /// Reports whether every bound recipient is the action's source actor.
    pub source_only: bool,
    /// Reports whether the resolved action queues a follow-up with recipients.
    pub follow_up: bool,
    /// Placement of the caller-bound actor slots, in slot order.
    pub actor_points: Vec<Option<EffectRecipient>>,
    /// Placement of the formation actors, in ascending identity order.
    pub formation: &'a [EffectRecipient],
    /// Resolved Dice faces in draw order.
    pub dice: &'a [DiceFace],
    /// Invocation position in Bevy world units.
    pub origin: Vec3,
    /// Source pose of this tick.
    pub source: Option<EffectSource>,
    /// Source model-point transforms; empty without a source.
    pub source_frames: &'a [GlobalTransform],
    /// Source joint angles by attachment selector; absent without a source.
    pub source_angles: Option<&'a dyn Fn(usize) -> Option<IVec3>>,
    /// Placement of the bound recipients, in recipient order.
    pub recipient_points: Vec<Option<EffectRecipient>>,
    /// Living targets when the effect started, in ascending identity order.
    pub living: &'a [LivingActor],
    /// Camera eye and focus published before this fixed tick.
    pub camera: Option<&'a CameraPose>,
    /// Reports whether the stage style draws auxiliary models through stage track 1.
    pub auxiliary_on_stage: bool,
    /// Phase of each stage transform track in Q12 turns.
    pub stage_angles: &'a [Option<i16>],
    /// Scene-owned effect control word before this tick.
    pub shared_flags: u32,
    /// Reports whether the invocation's root and holding parts had ended by the previous update.
    pub drained: bool,
}

impl<'a> EffectContext<'a> {
    /// Starts an empty tick with an expanded operation budget.
    pub(in crate::effect) fn new(
        age: u32,
        inputs: TickInputs<'a>,
        random: SmallRng,
        budget: usize,
    ) -> Self {
        Self {
            age,
            recipients: inputs.recipients,
            outcomes: inputs.outcomes,
            source_only: inputs.source_only,
            follow_up: inputs.follow_up,
            shared_flags: inputs.shared_flags,
            actors: inputs.actor_points.len(),
            actor_points: inputs.actor_points,
            formation: inputs.formation,
            dice: inputs.dice.to_vec(),
            origin: inputs.origin,
            source: inputs.source,
            source_frames: inputs.source_frames,
            recipient_points: inputs.recipient_points,
            living: inputs.living,
            camera: inputs.camera,
            auxiliary_on_stage: inputs.auxiliary_on_stage,
            stage_angles: inputs.stage_angles,
            drained: inputs.drained,
            random,
            source_angles: inputs.source_angles,
            tick: TickSteps {
                steps: Vec::new(),
                remaining: budget,
                recipients: inputs.recipients,
            },
            expired_waits: Vec::new(),
        }
    }

    /// Returns the Euler XYZ angles of the source's attachment joint in the published motion frame.
    ///
    /// `selector` is a package attachment selector in `0..16`. Units are
    /// `0x1000` per turn on native axes; every lane is at least zero. Returns
    /// `None` without a [`Self::source`], for negative selectors and for joints
    /// without a motion frame.
    pub fn source_angles(&self, selector: usize) -> Option<IVec3> {
        self.source_angles.and_then(|angles| angles(selector))
    }

    /// Reports whether a condition wait that started at age `since` has lasted `limit` battle frames.
    ///
    /// Definitions call this while they wait for a condition that the arena,
    /// another effect or the runtime supplies, and proceed without the
    /// condition once it returns `true`, so that a missing signal cannot stall
    /// the battle. The runtime logs a warning that names the effect and `wait`
    /// for each tick on which it returns `true`; definitions stop waiting on
    /// that tick. Choose `limit` well above the longest wait the original
    /// shows.
    pub fn wait_expired(&mut self, since: u32, limit: u32, wait: &'static str) -> bool {
        let expired = self.age.saturating_sub(since) >= limit;
        if expired {
            self.expired_waits.push(wait);
        }
        expired
    }

    /// Selects the recipient and emitter body index for subsequent operations.
    ///
    /// `birth` is the zero-based body index of the enclosing emission; it must fit
    /// in 16 bits. Operations outside emissions use zero.
    pub fn branch(&mut self, recipient: Option<usize>, birth: u32) -> Branch<'_> {
        Branch {
            tick: &mut self.tick,
            recipient,
            birth,
        }
    }

    /// Lists each started recipient branch with its branch age, in recipient order.
    ///
    /// Branch `n` starts `n` intervals after age zero. Requires 1..=4096 bound recipients.
    pub fn recipient_ages(&self, spacing: &RecipientSpacing) -> Result<Vec<(usize, u32)>> {
        let interval = self.recipient_interval(spacing)?;
        Ok((0..self.recipients)
            .filter_map(|recipient| {
                // The recipient count is bounded by MAX_RECIPIENTS, so indices fit in u32.
                let start = (recipient as u32).saturating_mul(interval);
                Some((recipient, self.age.checked_sub(start)?))
            })
            .collect())
    }

    /// Reports whether the last recipient branch has reached branch age `duration`.
    ///
    /// Requires 1..=4096 bound recipients.
    pub fn recipients_done(&self, spacing: &RecipientSpacing, duration: u32) -> Result<bool> {
        let interval = self.recipient_interval(spacing)?;
        // The recipient count is bounded by MAX_RECIPIENTS, so it fits in u32.
        let last = (self.recipients as u32 - 1).saturating_mul(interval);
        Ok(self.age >= last.saturating_add(duration))
    }

    /// Reveals every bound recipient's result in recipient order.
    #[track_caller]
    pub fn reveal_recipients(&mut self) -> Result<()> {
        for recipient in 0..self.recipients {
            self.branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(())
    }

    /// Resolves the branch interval for the bound recipient count.
    fn recipient_interval(&self, spacing: &RecipientSpacing) -> Result<u32> {
        ensure!(
            (1..=MAX_RECIPIENTS).contains(&self.recipients),
            "effect requires 1..={MAX_RECIPIENTS} recipients"
        );
        Ok(match spacing {
            RecipientSpacing::Fixed(ticks) => *ticks,
            RecipientSpacing::Above { count, ticks } => {
                if self.recipients > *count {
                    *ticks
                } else {
                    0
                }
            }
        })
    }
}

/// Starts operations with a fixed recipient and emitter body index.
pub struct Branch<'a> {
    /// Tick collector that receives the started operations.
    tick: &'a mut TickSteps,
    /// Result recipient index; absence selects invocation-wide slots.
    recipient: Option<usize>,
    /// Zero-based emitter body index, at most `u16::MAX`.
    birth: u32,
}

impl Branch<'_> {
    /// Selects another emitter body index within the same recipient context.
    pub fn birth(&mut self, birth: u32) -> Branch<'_> {
        Branch {
            tick: self.tick,
            recipient: self.recipient,
            birth,
        }
    }

    /// Checks an operation's numeric inputs and queues it for binding.
    ///
    /// The caller's source line becomes the operation's diagnostic site. Invalid
    /// inputs, an unbound recipient, an oversized body index or an exhausted tick
    /// budget return an error.
    #[track_caller]
    pub fn start(&mut self, mut operation: EffectOperation) -> Result<()> {
        let site = Location::caller();
        let mut detached = false;
        while let EffectOperation::Detached(inner) = operation {
            operation = *inner;
            detached = true;
        }
        let work = operation
            .check()
            .with_context(|| format!("effect operation is invalid at {site}"))?;
        ensure!(
            self.recipient
                .is_none_or(|recipient| recipient < self.tick.recipients),
            "effect recipient {:?} is unbound at {site}",
            self.recipient
        );
        let birth_index = u16::try_from(self.birth)
            .with_context(|| format!("effect body index exceeds 16 bits at {site}"))?;
        self.tick.remaining = self
            .tick
            .remaining
            .checked_sub(work)
            .with_context(|| format!("effect tick exceeds its work budget at {site}"))?;
        self.tick.steps.push(EffectStep {
            operation,
            site,
            emission: EffectEmission {
                birth_index,
                recipient: self.recipient,
            },
            detached,
        });
        Ok(())
    }

    /// Starts each operation in order with [`Branch::start`] and stops at the first error.
    ///
    /// The caller's source line becomes the diagnostic site of every operation.
    #[track_caller]
    pub fn start_all(
        &mut self,
        operations: impl IntoIterator<Item = EffectOperation>,
    ) -> Result<()> {
        for operation in operations {
            self.start(operation)?;
        }
        Ok(())
    }
}
