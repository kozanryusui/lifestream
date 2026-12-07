//! Scripted screen fade requests.

use crate::FrameDuration;

/// Selects the renderer family of a timed fade.
///
/// Naming convention: `[Inverse]{Blend}Fade{In|Out}`. `Inverse` selects the
/// inverse color-overlay renderer; otherwise the standard color-overlay
/// renderer is used. `Additive` selects the additive overlay quad;
/// otherwise the alpha quad is used. `In` ramps progress down (overlay
/// clears, scene appears); `Out` ramps progress up (overlay fills, scene
/// hides). The two `Lerp*` variants are named after the blend pipeline
/// that produces their visual result: [`TimedFadeKind::LerpSubtractive`]
/// darkens the scene via an additive overlay with the lerped color, and
/// [`TimedFadeKind::LerpMultiply`] tints the scene via a multiply overlay
/// with the inverted lerped color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimedFadeKind {
    /// Type 1: alpha-blended color overlay clears, scene fades in.
    /// Requests whose target RGB falls in the midrange set
    /// (any channel in `[0x15, 0xdb]`) latch the background modulation
    /// path instead of the standard alpha quad. Later type 1/2 requests
    /// use that path until type 0 cleanup, field-load reset, or a
    /// solid-black type 1/2 request clears it.
    ColorOverlayFadeIn,
    /// Type 2: alpha-blended color overlay fills, scene fades out.
    /// Same latched modulation path as [`TimedFadeKind::ColorOverlayFadeIn`].
    ColorOverlayFadeOut,
    /// Type 3: 34-frame engine-driven fade-to-black countdown. Used by the
    /// field loader for highway/chocobo/etc transitions; not normally
    /// reached from script bytecode.
    EngineBlackFadeLong,
    /// Type 5: additive color overlay clears, scene fades in. The
    /// original PC renderer submits at a fixed `0x80` alpha, which
    /// scales the channels by ~0.5 before the hardware add.
    AdditiveOverlayFadeIn,
    /// Type 6: additive color overlay fills, scene fades out. Same
    /// 0.5 scale as [`TimedFadeKind::AdditiveOverlayFadeIn`].
    AdditiveOverlayFadeOut,
    /// Type 7: inverse color overlay clears, scene fades in. The request
    /// routes the renderer to the background-tile modulation path, which
    /// the PC renderer disables, so the ramp draws nothing. Lifestream
    /// treats the ramp as a no-op fade to match.
    InverseOverlayFadeIn,
    /// Type 8: inverse color overlay fills, scene fades out. Same
    /// PC-skip behavior as [`TimedFadeKind::InverseOverlayFadeIn`].
    InverseOverlayFadeOut,
    /// Type 9: inverse renderer with additive blend, scene fades in.
    /// Same 0.5 scale as [`TimedFadeKind::AdditiveOverlayFadeIn`].
    InverseAdditiveFadeIn,
    /// Type 10: inverse renderer with additive blend, scene fades out.
    /// Same 0.5 scale as [`TimedFadeKind::AdditiveOverlayFadeIn`].
    InverseAdditiveFadeOut,
    /// Type 11: per-channel color lerp drawn through the additive quad
    /// (visual result is subtractive against the field). The original
    /// renderer submits the lerped RGB at full alpha (`0xff`), not at
    /// the `0x80` fixed-alpha used by the ordinary additive types.
    LerpSubtractive,
    /// Type 12: per-channel color lerp that modulates the scene by a
    /// global RGB multiplier. The PSX renderer implements this by
    /// writing `(0xff - R, 0xff - G, 0xff - B)` into every scene
    /// vertex's diffuse color, yielding a `dst * (1 - lerp)` tint. The
    /// PC port is broken: it packs only the lerped red channel into the
    /// alpha slot of a black alpha quad, leaving green and blue input
    /// discarded and most scene tints invisible. Lifestream reproduces
    /// the PSX behavior.
    LerpMultiply,
}

/// Describes how a screen fade reaches its color.
#[derive(Debug, Clone, PartialEq)]
pub enum FadeProfile {
    /// Clear the active fade overlay immediately.
    ClearInstant,
    /// Switch to a fully black overlay immediately.
    InstantBlack,
    /// Timed fade ramp.
    Timed {
        /// Which timed fade family to render.
        kind: TimedFadeKind,
        /// Fade duration in 30 Hz frames.
        duration: FrameDuration,
        /// Progress seed normalized to `[0.0, 1.0]`.
        ///
        /// Types 1, 2, 5, 6, 7, 8, 9, and 10 start the ramp at this
        /// progress instead of at an end point.
        initial_progress: f32,
    },
    /// Timed per-channel color lerp.
    ///
    /// Progress starts at `0` and the current fade RGB lerps toward the
    /// requested RGB over `duration`.
    ColorLerp {
        /// Which lerp renderer family to use.
        kind: TimedFadeKind,
        /// Lerp duration in 30 Hz frames.
        duration: FrameDuration,
    },
}
