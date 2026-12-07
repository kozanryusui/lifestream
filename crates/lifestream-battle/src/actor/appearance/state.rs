//! Defines actor tint samples and model-selected disappearance behavior.
//!
//! Asset conversion selects typed disappearance modes. Appearance workers own
//! fixed tint samples until another presentation request changes them; rendering
//! consumes their interpolation throughout the actor's lifetime.

use bevy::prelude::*;
use lifestream_formats::battle::Disappearance;

/// Selects an actor's disappearance behavior.
#[derive(Clone, Debug)]
pub(crate) enum DisappearanceMode {
    /// Type 0: darkens the actor toward red over fourteen mutations.
    Red,
    /// Types 1 and 10: raises and spins the actor over fourteen mutations.
    Spin,
    /// Type 2: stretches X/Z and collapses Y over fourteen mutations.
    Stretch,
    /// Type 3: rotates the actor around Y over fourteen mutations.
    Turn,
    /// Type 7: collapses X and rotates the actor over sixteen mutations.
    Flatten,
    /// Type 8: collapses Z and raises the actor over sixteen mutations.
    Rise,
    /// Types 17 and 18: shakes the actor through a long red disappearance.
    LongFade,
    /// Retains a source mode that starts no finishing disappearance worker.
    Inactive {
        /// Model-selected native mode, from zero through 63.
        value: u8,
    },
}

impl DisappearanceMode {
    /// Converts a model's disappearance into its behavior.
    pub(crate) fn from_model(disappearance: &Disappearance) -> Self {
        match disappearance {
            Disappearance::Red => Self::Red,
            Disappearance::Spin | Disappearance::SpinAlternate => Self::Spin,
            Disappearance::Stretch => Self::Stretch,
            Disappearance::Turn => Self::Turn,
            Disappearance::Flatten => Self::Flatten,
            Disappearance::Rise => Self::Rise,
            Disappearance::LongFade | Disappearance::LongFadeAlternate => Self::LongFade,
            Disappearance::Inactive(value) => Self::Inactive { value: *value },
        }
    }
}

/// Retains the model-selected disappearance behavior until model replacement.
#[derive(Component, Clone)]
pub(crate) struct ModelAppearance {
    /// Package-selected disappearance mode consumed by appearance requests.
    pub disappearance: DisappearanceMode,
}

/// Selects how an actor's body draws its tint.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum TintPass {
    /// Mixes the body color toward the tint in the body's own blend.
    #[default]
    Darken,
    /// Draws the body additively at full strength.
    ///
    /// The tinted body adds to the scene behind it, so it shows through, and
    /// it fades out as the tint color drops toward black. The original draws
    /// every model fade this way.
    Fade,
}

/// Retains fixed tint samples for interpolated actor material presentation.
///
/// The pass belongs to the tint: a worker that starts or ends a fade sets it
/// together with the tint color. Disappearance workers, visibility fades and
/// additive shading samples select [`TintPass::Fade`]; disappearances and
/// appear fades return to [`TintPass::Darken`] when they finish, and a vanish
/// fade leaves the hidden model in [`TintPass::Fade`].
#[derive(Component, Default)]
#[require(AdditiveRestore)]
pub(crate) struct ActorTint {
    /// Previous normalized tint RGB and interpolation weight, supplied by a presentation worker.
    pub previous: Vec4,
    /// Current normalized tint RGB and interpolation weight, authoritative until the next mutation.
    pub current: Vec4,
    /// Pass of the current sample.
    pub pass: TintPass,
}

/// Stores the body material blends that a [`TintPass::Fade`] pass replaced.
///
/// Presentation owns it: it saves the alpha modes and constant alphas when the
/// fade pass starts and restores them when the pass ends. A model replacement
/// resets it, because the saved values belong to the old materials.
#[derive(Component, Default)]
pub(crate) struct AdditiveRestore {
    /// Body material alpha modes and constant alphas from zero through one.
    pub saved: Option<Vec<(AlphaMode, f32)>>,
}

/// Snapshots actor tint at the start of each fixed presentation update.
///
/// Workers mutate current values afterward. Sampling actors with held workers
/// clears their preceding delta so pause and fault states retain a stationary tint.
pub(crate) fn begin_tick(mut actors: Query<&mut ActorTint>) {
    for mut tint in &mut actors {
        tint.previous = tint.current;
    }
}
