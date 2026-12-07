//! Pure fade sampling converts byte RGB and normalized progress into render colors.
//!
//! The state machine owns elapsed time, modulation latches, and completion.
//! Sampling returns material values without advancing or finalizing that state.

use super::{
    material::FadeOverlayBlendMode,
    state::{FadeColor, FadeSample},
};
use bevy::prelude::*;
use lifestream_types::TimedFadeKind;

/// Returns the neutral field-scene modulation sample.
pub(super) fn neutral_modulation_sample() -> FadeSample {
    FadeSample {
        color: Vec4::new(1.0, 1.0, 1.0, 1.0),
        blend: FadeOverlayBlendMode::Multiply,
    }
}

/// Returns `true` for the `Lerp*` family. These kinds use a per-channel
/// color lerp from `start_color` to `target_color` driven by `progress`
/// in `[0, 1]`; all other kinds use `progress` as an alpha or intensity
/// scalar applied to a fixed color.
fn is_color_lerp(kind: TimedFadeKind) -> bool {
    matches!(
        kind,
        TimedFadeKind::LerpSubtractive | TimedFadeKind::LerpMultiply
    )
}

/// Linearly interpolates a single channel.
fn lerp_channel_byte(start: u8, target: u8, t: f32) -> f32 {
    let start = f32::from(start) / 255.0;
    let target = f32::from(target) / 255.0;
    start + (target - start) * t.clamp(0.0, 1.0)
}

/// Resolves the logical fade color tracked by the state machine.
///
/// For color-lerp kinds this is the per-channel lerp result used as the
/// start color for any subsequent color-lerp request. Other kinds
/// snap to `target_color`.
pub(super) fn logical_color(
    kind: TimedFadeKind,
    start_color: &FadeColor,
    target_color: &FadeColor,
    progress: f32,
) -> FadeColor {
    if !is_color_lerp(kind) {
        return *target_color;
    }

    let to_byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    FadeColor {
        r: to_byte(lerp_channel_byte(start_color.r, target_color.r, progress)),
        g: to_byte(lerp_channel_byte(start_color.g, target_color.g, progress)),
        b: to_byte(lerp_channel_byte(start_color.b, target_color.b, progress)),
    }
}

/// Builds the scene multiplier used by type 1/2 midrange color fades.
///
/// The fade renderer receives inverted color channels for types 1 and
/// 2, then computes a background modulation color from the script
/// request color. A zero progress value emits neutral
/// white because type 0 cleanup clears the modulation after a fade-in
/// reaches its endpoint.
pub(super) fn midrange_color_overlay_sample(target_color: &FadeColor, progress: f32) -> FadeSample {
    let progress = (progress.clamp(0.0, 1.0) * 255.0).round() as u16;
    if progress == 0 {
        return FadeSample {
            color: Vec4::new(1.0, 1.0, 1.0, 1.0),
            blend: FadeOverlayBlendMode::Multiply,
        };
    }

    let red_factor = 0x100u16.saturating_sub(progress / 2);
    let green_blue_factor = 0x110u16.saturating_sub(progress);
    let scale = |channel: u8, factor: u16| {
        let value = (u32::from(channel) * u32::from(factor)) >> 8;
        value.min(0xff) as f32 / 255.0
    };

    FadeSample {
        color: Vec4::new(
            scale(target_color.r, red_factor),
            scale(target_color.g, green_blue_factor),
            scale(target_color.b, green_blue_factor),
            1.0,
        ),
        blend: FadeOverlayBlendMode::Multiply,
    }
}

/// Builds a per-frame [`FadeSample`] for a timed kind at a given
/// `[0, 1]` progress.
///
/// For other kinds, `progress` acts as an alpha or intensity scalar
/// applied to `target_color` (and `start_color` is ignored). For color-lerp
/// kinds, `progress` is the lerp parameter from `start_color` to
/// `target_color`.
///
/// Lifestream represents renderer branches that normally write global
/// scene modulation as fullscreen multiply overlays:
///
/// - Types 1 and 2 while the midrange modulation selector is latched:
///   use the background-modulation formula as a scene-wide multiplier
///   below dialog UI.
/// - Types 7 and 8 (`Inverse*Fade*`): the primary sample stays transparent.
///   [`super::state::FadeState::apply`] sets the request color as the scene multiplier,
///   which holds for the whole phase.
///
/// Types 5 and 6 submit their progress-scaled color with the additive
/// blend quad. The quad registers blend mode 1, which selects a full
/// `src=One, dst=One` add, so a white fade reaches full white. Types 9 and
/// 10 submit fixed RGB on the same pipeline; their progress still controls
/// the completion of script fade waits.
///
/// Type 11 ([`TimedFadeKind::LerpSubtractive`]) submits the lerped RGB at full alpha
/// (`0xff`).
///
/// Type 12 ([`TimedFadeKind::LerpMultiply`]) submits the lerped RGB on the multiply
/// pipeline, reproducing FF7's PSX global-tint path that scales every
/// background and model vertex by the same RGB multiplier. The PC
/// port's type 12 renderer is broken: it packs only the lerped red
/// channel into the alpha slot of a black alpha quad, so most type-12
/// tints render as no visible change. Lifestream uses the PSX behavior
/// instead.
pub(super) fn derive_timed_sample(
    kind: TimedFadeKind,
    start_color: &FadeColor,
    target_color: &FadeColor,
    progress: f32,
    use_color_modulation_path: bool,
) -> FadeSample {
    let progress = progress.clamp(0.0, 1.0);
    let r = f32::from(target_color.r) / 255.0;
    let g = f32::from(target_color.g) / 255.0;
    let b = f32::from(target_color.b) / 255.0;

    match kind {
        // Types 1 and 2: alpha-blend color overlay. The latched
        // midrange selector takes the background-modulation path.
        // Lifestream applies the same byte formula as a scene-wide
        // multiplier so the field scene, including models, darkens
        // below dialog UI.
        TimedFadeKind::ColorOverlayFadeIn | TimedFadeKind::ColorOverlayFadeOut => {
            if use_color_modulation_path {
                FadeSample {
                    color: Vec4::new(0.0, 0.0, 0.0, 0.0),
                    blend: FadeOverlayBlendMode::Alpha,
                }
            } else {
                FadeSample {
                    color: Vec4::new(r, g, b, progress),
                    blend: FadeOverlayBlendMode::Alpha,
                }
            }
        }
        // Type 3: engine-driven black fade-to-black with explicit
        // alpha. No midrange gate applies.
        TimedFadeKind::EngineBlackFadeLong => FadeSample {
            color: Vec4::new(r, g, b, progress),
            blend: FadeOverlayBlendMode::Alpha,
        },
        // Types 7 and 8: inverse color overlay. The tint is the scene
        // multiplier, so no overlay quad is drawn.
        TimedFadeKind::InverseOverlayFadeIn | TimedFadeKind::InverseOverlayFadeOut => FadeSample {
            color: Vec4::new(0.0, 0.0, 0.0, 0.0),
            blend: FadeOverlayBlendMode::Alpha,
        },
        // Types 5 and 6: additive color overlay. The renderer scales RGB
        // by progress, then adds it in full.
        TimedFadeKind::AdditiveOverlayFadeIn | TimedFadeKind::AdditiveOverlayFadeOut => {
            FadeSample {
                color: Vec4::new(r * progress, g * progress, b * progress, 1.0),
                blend: FadeOverlayBlendMode::Additive,
            }
        }
        // Types 9 and 10: inverse-additive overlay. The renderer ignores
        // progress for RGB; progress is still advanced for completion.
        TimedFadeKind::InverseAdditiveFadeIn | TimedFadeKind::InverseAdditiveFadeOut => {
            FadeSample {
                color: Vec4::new(r, g, b, 1.0),
                blend: FadeOverlayBlendMode::Additive,
            }
        }
        // Type 11: color-lerp subtractive: Submits the lerped RGB at
        // full alpha on the additive quad.
        TimedFadeKind::LerpSubtractive => {
            let lr = lerp_channel_byte(start_color.r, target_color.r, progress);
            let lg = lerp_channel_byte(start_color.g, target_color.g, progress);
            let lb = lerp_channel_byte(start_color.b, target_color.b, progress);
            FadeSample {
                color: Vec4::new(lr, lg, lb, 1.0),
                blend: FadeOverlayBlendMode::Additive,
            }
        }
        TimedFadeKind::LerpMultiply => {
            // PSX renderer writes vertex diffuse color
            // `0xFF, (0xff-R), (0xff-G), (0xff-B)` into every scene
            // vertex, so the destination gets multiplied by
            // `(1 - R/255, 1 - G/255, 1 - B/255)`. Reproducing that as
            // a fullscreen multiply quad keeps the result equivalent
            // for opaque scene geometry (which is all field rendering
            // submits by the time the overlay blends in).
            let lr = lerp_channel_byte(start_color.r, target_color.r, progress);
            let lg = lerp_channel_byte(start_color.g, target_color.g, progress);
            let lb = lerp_channel_byte(start_color.b, target_color.b, progress);
            FadeSample {
                color: Vec4::new(1.0 - lr, 1.0 - lg, 1.0 - lb, 1.0),
                blend: FadeOverlayBlendMode::Multiply,
            }
        }
    }
}
