//! Fade state machine.
//!
//! Each [`FadeState`] tracks the active fade for an overlay and produces
//! per-frame overlay samples for the renderer. The state takes requests
//! through [`FadeState::apply_message`], is reset by
//! [`FadeState::reset_for_field_load`] and [`FadeState::reset_transparent`],
//! advances by [`FadeState::tick`] and finalizes in the fixed frame through
//! [`FadeState::finalize_completion`].
//!
//! A timed fade stores its [`FadeOwner`]. Each call that ends a fade returns
//! the owner of that fade, so the layer host can emit its completion.
//!
//! `FadeIn` variants ramp progress downward (overlay clears, scene
//! appears); `FadeOut` variants ramp progress upward (overlay fills,
//! scene hides). `Lerp*` variants instead lerp the fade RGB toward the
//! request's color over the resolved duration, emitting the lerped RGB
//! on the overlay's blend pipeline. Type 1/2 midrange fades write
//! persistent field-scene modulation separately from the alpha/additive
//! overlay sample.

use super::sample::{
    derive_timed_sample, logical_color, midrange_color_overlay_sample, neutral_modulation_sample,
};

use std::time::Duration;

use bevy::prelude::*;
use lifestream_types::{FadeProfile, TimedFadeKind};

use super::material::FadeOverlayBlendMode;
use super::{FadeOwner, FadeRequestMessage};

/// FF7 byte-range RGB color carried by [`FadeRequest`] and tracked by
/// the [`FadeState`] machine for color-lerp endpoints.
///
/// Channels are stored in the original `[0, 255]` range so the
/// per-channel lerp keeps integer fidelity at the endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FadeColor {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

/// Public fade-request payload accepted by the fade plugin.
///
/// A request fully replaces the active fade state on its target
/// overlay.
#[derive(Debug, Clone, PartialEq)]
pub struct FadeRequest {
    /// Fade color in the FF7 byte range.
    pub color: FadeColor,
    /// Selected fade profile.
    pub profile: FadeProfile,
}

/// Fade direction along the `[0, 1]` progress axis.
///
/// `In` ramps from `1.0` (overlay opaque) toward `0.0`; `Out` ramps from
/// `0.0` toward `1.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FadeDirection {
    In,
    Out,
}

/// Resolved per-frame overlay sample.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FadeSample {
    /// RGBA written into the material uniform. Pre-multiplied for the
    /// additive pipeline, straight for the alpha pipeline.
    pub(super) color: Vec4,
    /// Blend pipeline variant for the next render.
    pub(super) blend: FadeOverlayBlendMode,
}

/// Resolved samples consumed by the overlay renderer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FadeSamples {
    /// Alpha, additive, or multiply material sample owned by the active fade.
    pub(super) primary: FadeSample,
    /// Field-scene multiplier material sample written by type 1/2 midrange fades.
    pub(super) modulation: FadeSample,
}

/// Active fade state for one overlay.
///
/// `phase` controls how `tick` advances the overlay. The `Idle` phase
/// holds a static color (used for the overlay's resting state and for
/// instant fades).
#[derive(Debug, Clone)]
pub struct FadeState {
    /// Latest alpha/additive/multiply material sample.
    primary_sample: FadeSample,
    /// Persistent field-scene multiplier material sample.
    modulation_sample: FadeSample,
    /// Current fade RGB in byte channels.
    ///
    /// [`FadeProfile::ColorLerp`] uses this value as its start color.
    logical_color: FadeColor,
    /// Latched type 1/2 midrange modulation selector.
    ///
    /// Script type 1/2 fade requests set this when any request RGB channel is
    /// in `0x15..=0xdb`. Later non-midrange type 1/2 requests keep using
    /// the modulation path until type 0 cleanup, field-load reset, or a
    /// type 1/2 solid-black request clears it.
    color_midrange_modulation: bool,
    /// Lifecycle state for the current timed ramp.
    phase: FadePhase,
    /// Automatic fade gate used by map transitions and field-load fades.
    automatic_fade: AutomaticFadeState,
    /// Whether the last request was [`FadeProfile::InstantBlack`].
    ///
    /// Script fade type 4 turns off the field scene until the next fade
    /// request; the black overlay draws in its place. Read through
    /// [`FadeState::hides_scene`].
    scene_hidden: bool,
    /// Whether a type-0 clear waits for the next [`FadeState::tick`].
    ///
    /// Set when a clear arrives while a type-12 multiply holds the scene black.
    /// The next tick performs the clear; a map jump in the same frame takes it
    /// through [`FadeState::skips_map_jump_fade`] and keeps the black.
    clear_pending: bool,
}

/// Gate state for automatic field fades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutomaticFadeState {
    /// No fade state blocks automatic field fades.
    Clear,
    /// A script or explicit engine fade blocks automatic map and load fades.
    ExplicitHeld,
    /// The engine map-transition fade-out is running.
    MapTransitionFadingOut,
    /// A completed map-transition fade blocks another map fade.
    ///
    /// This state allows the field-load fade-in to reveal the loaded
    /// destination field from black.
    MapTransitionComplete,
    /// The engine field-load fade-in is revealing the loaded field.
    FieldLoadFadingIn,
}

/// Internal lifecycle of an overlay's current fade.
#[derive(Debug, Clone)]
enum FadePhase {
    /// No animation in flight. The overlay holds the last submitted
    /// color and blend.
    Idle,
    /// Timed ramp from `start` to `end` over `duration`. The direction
    /// (in/out) is encoded in `start` vs `end` so it does not need to
    /// be carried separately here.
    ///
    /// `start_color` and `target_color` carry the per-channel lerp
    /// endpoints used by the `Lerp*` kinds. `start_color` is the
    /// overlay's current logical RGB so chained color-lerp requests lerp
    /// from the previously held color. Other kinds ignore
    /// `start_color` and use `target_color`. `owner` is the requester that
    /// receives the completion of the ramp.
    Timed {
        owner: FadeOwner,
        kind: TimedFadeKind,
        start_color: FadeColor,
        target_color: FadeColor,
        start: f32,
        end: f32,
        elapsed: Duration,
        duration: Duration,
    },
}

impl FadeState {
    /// Default overlay state: transparent black on the alpha pipeline.
    ///
    /// The overlay starts transparent so UI contexts created before a field
    /// load remain visible. Field loads call [`FadeState::reset_for_field_load`]
    /// to restore the load-time opaque black state.
    pub(super) fn transparent() -> Self {
        Self {
            primary_sample: FadeSample {
                color: Vec4::new(0.0, 0.0, 0.0, 0.0),
                blend: FadeOverlayBlendMode::Alpha,
            },
            modulation_sample: neutral_modulation_sample(),
            logical_color: FadeColor { r: 0, g: 0, b: 0 },
            color_midrange_modulation: false,
            phase: FadePhase::Idle,
            automatic_fade: AutomaticFadeState::Clear,
            scene_hidden: false,
            clear_pending: false,
        }
    }

    /// Default overlay state: fully opaque black on the alpha pipeline.
    ///
    /// Field loads use this state so the screen is black while field data and
    /// scene entities are initialized; the engine fade-in then clears it.
    pub(super) fn opaque_black() -> Self {
        Self {
            primary_sample: FadeSample {
                color: Vec4::new(0.0, 0.0, 0.0, 1.0),
                blend: FadeOverlayBlendMode::Alpha,
            },
            modulation_sample: neutral_modulation_sample(),
            logical_color: FadeColor { r: 0, g: 0, b: 0 },
            color_midrange_modulation: false,
            phase: FadePhase::Idle,
            automatic_fade: AutomaticFadeState::Clear,
            scene_hidden: false,
            clear_pending: false,
        }
    }

    /// Returns the most recently resolved per-frame samples.
    pub(super) fn samples(&self) -> FadeSamples {
        FadeSamples {
            primary: self.primary_sample.clone(),
            modulation: self.modulation_sample.clone(),
        }
    }

    /// Returns whether an instant black request hides the scene.
    ///
    /// Set by [`FadeProfile::InstantBlack`] and cleared by the next request.
    /// The black overlay stands in for the hidden scene; a scene that draws a
    /// layer outside the fade, such as a field movie, uses this to hide the
    /// rest itself.
    pub fn hides_scene(&self) -> bool {
        self.scene_hidden
    }

    /// Returns whether a map jump that starts this frame skips the transition fade.
    ///
    /// Call it on the script fade layer once per started map jump, after this
    /// frame's fade requests apply. A script fade other than a completed
    /// fade-in or a type-0 clear holds the screen. The next field then loads
    /// without the transition fade, and the frame that starts the jump is not
    /// shown. Field `life`, entity 0, script 0, offsets `0x00A6..0x00F9`, fades
    /// to white, then starts a type-2 fade to black and the map jump in the
    /// same frame; the screen goes from white to the next field's load black.
    ///
    /// A pending type-0 clear is taken and also skips the fade, so the black
    /// stays: field `corelin`, entity 2, script 0, offsets `0x006A..0x007E`,
    /// clears a type-12 multiply to white in the frame that starts the jump.
    pub fn skips_map_jump_fade(&mut self) -> bool {
        std::mem::take(&mut self.clear_pending)
            || self.automatic_fade == AutomaticFadeState::ExplicitHeld
    }

    /// Resets the field overlay to the load-time black state.
    ///
    /// Returns the owner of the running fade that the reset ends. The caller
    /// emits its completion.
    #[must_use]
    pub fn reset_for_field_load(&mut self) -> Option<FadeOwner> {
        let ended = self.running_owner();
        *self = Self::opaque_black();
        ended
    }

    /// Resets the overlay to the transparent state of [`FadeState::transparent`].
    ///
    /// Returns the owner of the running fade that the reset ends. The caller
    /// emits its completion.
    #[must_use]
    pub fn reset_transparent(&mut self) -> Option<FadeOwner> {
        let ended = self.running_owner();
        *self = Self::transparent();
        ended
    }

    /// Applies the field-to-field map transition fade request.
    ///
    /// The field frame loop starts its transition fade when no explicit fade
    /// owns the overlay. An engine field-load fade-in is reversed from its
    /// current progress so a map jump entered during the reveal still fades
    /// out before the next field loads.
    fn apply_field_map_transition_to_black(
        &mut self,
        owner: &FadeOwner,
        duration: Duration,
    ) -> bool {
        let start = match self.automatic_fade {
            AutomaticFadeState::Clear => 0.0,
            AutomaticFadeState::FieldLoadFadingIn => self.active_timed_progress(),
            AutomaticFadeState::ExplicitHeld
            | AutomaticFadeState::MapTransitionFadingOut
            | AutomaticFadeState::MapTransitionComplete => return true,
        };

        let start = normalize_progress(start);
        let duration = scale_duration(duration, 1.0 - start);
        self.scene_hidden = false;

        let start_color = FadeColor { r: 0, g: 0, b: 0 };
        let target_color = start_color;
        self.logical_color = target_color;
        self.primary_sample = derive_timed_sample(
            TimedFadeKind::EngineBlackFadeLong,
            &start_color,
            &target_color,
            start,
            false,
        );

        if duration.is_zero() || start >= 1.0 {
            self.phase = FadePhase::Idle;
            self.automatic_fade = AutomaticFadeState::MapTransitionComplete;
            return true;
        }

        self.phase = FadePhase::Timed {
            owner: *owner,
            kind: TimedFadeKind::EngineBlackFadeLong,
            start_color,
            target_color,
            start,
            end: 1.0,
            elapsed: Duration::ZERO,
            duration,
        };
        self.automatic_fade = AutomaticFadeState::MapTransitionFadingOut;
        false
    }

    /// Applies the field-load fade-in request.
    ///
    /// The load fade-in starts only while no scripted or explicit fade
    /// owns the overlay. If another fade has already reached
    /// this state machine, the automatic load fade-in leaves it intact and
    /// completes at once, so its owner does not wait for a fade that does not
    /// run. A load fade-in that already runs continues and completes later.
    fn apply_field_load_fade_in(&mut self, owner: &FadeOwner, duration: Duration) -> bool {
        match self.automatic_fade {
            AutomaticFadeState::ExplicitHeld | AutomaticFadeState::MapTransitionFadingOut => {
                return true;
            }
            AutomaticFadeState::FieldLoadFadingIn => return false,
            AutomaticFadeState::Clear | AutomaticFadeState::MapTransitionComplete => {}
        }

        self.scene_hidden = false;
        let start_color = FadeColor { r: 0, g: 0, b: 0 };
        let target_color = start_color;
        self.logical_color = target_color;
        self.primary_sample = derive_timed_sample(
            TimedFadeKind::ColorOverlayFadeIn,
            &start_color,
            &target_color,
            1.0,
            false,
        );
        self.phase = FadePhase::Timed {
            owner: *owner,
            kind: TimedFadeKind::ColorOverlayFadeIn,
            start_color,
            target_color,
            start: 1.0,
            end: 0.0,
            elapsed: Duration::ZERO,
            duration,
        };
        self.automatic_fade = AutomaticFadeState::FieldLoadFadingIn;
        false
    }

    /// Starts an engine black fade over a wall-clock duration.
    /// Completion is emitted by the next fixed-frame finalization after its endpoint.
    fn apply_black_transition(
        &mut self,
        owner: &FadeOwner,
        opening: bool,
        duration: Duration,
    ) -> bool {
        let kind = if opening {
            TimedFadeKind::ColorOverlayFadeIn
        } else {
            TimedFadeKind::ColorOverlayFadeOut
        };
        let start = if opening { 1.0 } else { 0.0 };
        let color = FadeColor { r: 0, g: 0, b: 0 };
        self.scene_hidden = false;
        self.logical_color = color;
        self.color_midrange_modulation = false;
        self.modulation_sample = neutral_modulation_sample();
        self.primary_sample = derive_timed_sample(kind, &color, &color, start, false);
        self.phase = FadePhase::Timed {
            owner: *owner,
            kind,
            start_color: color,
            target_color: color,
            start,
            end: 1.0 - start,
            elapsed: Duration::ZERO,
            duration,
        };
        self.automatic_fade = AutomaticFadeState::ExplicitHeld;
        false
    }

    /// Applies a [`FadeMessage`] operation of `owner`.
    ///
    /// Returns the owners whose fades end with this request, in order: the
    /// owner of a running fade that the request replaces, then `owner` when the
    /// operation completes at once. The host emits a completion for each. A
    /// running fade of `owner` itself ends without a completion, because the
    /// owner now waits for the new fade.
    ///
    /// [`FadeMessage`]: super::FadeMessage
    pub fn apply_message(
        &mut self,
        owner: &FadeOwner,
        request: &FadeRequestMessage,
    ) -> Vec<FadeOwner> {
        let previous = self.running_owner();
        let completed = match request {
            FadeRequestMessage::Request { request } => self.apply(owner, request),
            FadeRequestMessage::BlackTransition { opening, duration } => {
                self.apply_black_transition(owner, *opening, *duration)
            }
            FadeRequestMessage::FieldMapTransitionToBlack { duration } => {
                self.apply_field_map_transition_to_black(owner, duration.as_duration())
            }
            FadeRequestMessage::FieldLoadFadeIn { duration } => {
                self.apply_field_load_fade_in(owner, duration.as_duration())
            }
        };
        let mut ended = Vec::new();
        if let Some(previous) = previous.filter(|previous| previous != owner) {
            if self.running_owner().as_ref() != Some(&previous) {
                ended.push(previous);
            }
        }
        if completed {
            ended.push(*owner);
        }
        ended
    }

    /// Returns the owner of the running timed fade.
    fn running_owner(&self) -> Option<FadeOwner> {
        match &self.phase {
            FadePhase::Timed { owner, .. } => Some(*owner),
            FadePhase::Idle => None,
        }
    }

    /// Replaces the active state with a new request. Returns `true`
    /// when the request is "instantly complete" (clear / instant-black)
    /// and the host should treat the fade as done immediately.
    ///
    /// A clear while a type-12 multiply holds the scene black waits for the next
    /// [`FadeState::tick`], so a map jump in the same frame can keep the black.
    fn apply(&mut self, owner: &FadeOwner, request: &FadeRequest) -> bool {
        self.scene_hidden = request.profile == FadeProfile::InstantBlack;
        self.clear_pending = false;
        match &request.profile {
            FadeProfile::ClearInstant => {
                let multiplied_black = self.primary_sample.blend == FadeOverlayBlendMode::Multiply
                    && self.primary_sample.color.truncate() == Vec3::ZERO;
                if multiplied_black {
                    self.clear_pending = true;
                } else {
                    self.clear();
                }
                true
            }
            FadeProfile::InstantBlack => {
                self.primary_sample = FadeSample {
                    color: Vec4::new(0.0, 0.0, 0.0, 1.0),
                    blend: FadeOverlayBlendMode::Alpha,
                };
                self.logical_color = FadeColor { r: 0, g: 0, b: 0 };
                self.phase = FadePhase::Idle;
                self.automatic_fade = AutomaticFadeState::ExplicitHeld;
                true
            }
            FadeProfile::Timed {
                kind,
                duration,
                initial_progress,
            } => {
                let start = initial_progress.clamp(0.0, 1.0);
                let duration = duration.as_duration();
                let end = match direction_of(*kind) {
                    FadeDirection::In => 0.0,
                    FadeDirection::Out => 1.0,
                };
                let start_color = request.color;
                let target_color = request.color;
                let use_color_modulation_path = color_midrange_modulation_enabled(
                    *kind,
                    self.color_midrange_modulation,
                    &request.color,
                );

                self.logical_color = target_color;
                self.color_midrange_modulation = use_color_modulation_path;
                self.primary_sample = derive_timed_sample(
                    *kind,
                    &start_color,
                    &target_color,
                    start,
                    use_color_modulation_path,
                );
                if use_color_modulation_path {
                    self.modulation_sample = midrange_color_overlay_sample(&target_color, start);
                }
                // Types 7 and 8 write the request color as the field scene
                // modulation for the whole phase; progress only times the
                // fade wait. Field `lost2`, entity "fade", script 3 holds a
                // (176,176,224) blue tint this way.
                if matches!(
                    kind,
                    TimedFadeKind::InverseOverlayFadeIn | TimedFadeKind::InverseOverlayFadeOut
                ) {
                    self.modulation_sample = FadeSample {
                        color: Vec4::new(
                            f32::from(target_color.r) / 255.0,
                            f32::from(target_color.g) / 255.0,
                            f32::from(target_color.b) / 255.0,
                            1.0,
                        ),
                        blend: FadeOverlayBlendMode::Multiply,
                    };
                }
                self.phase = FadePhase::Timed {
                    owner: *owner,
                    kind: *kind,
                    start_color,
                    target_color,
                    start,
                    end,
                    elapsed: Duration::ZERO,
                    duration,
                };
                self.automatic_fade = AutomaticFadeState::ExplicitHeld;
                false
            }
            FadeProfile::ColorLerp { kind, duration } => {
                let start_color = self.logical_color;
                let target_color = request.color;

                self.logical_color = start_color;
                self.primary_sample =
                    derive_timed_sample(*kind, &start_color, &target_color, 0.0, false);
                self.phase = FadePhase::Timed {
                    owner: *owner,
                    kind: *kind,
                    start_color,
                    target_color,
                    start: 0.0,
                    end: 1.0,
                    elapsed: Duration::ZERO,
                    duration: duration.as_duration(),
                };
                self.automatic_fade = AutomaticFadeState::ExplicitHeld;
                false
            }
        }
    }

    /// Returns the current progress of the active timed fade.
    fn active_timed_progress(&self) -> f32 {
        let FadePhase::Timed {
            start,
            end,
            elapsed,
            duration,
            ..
        } = &self.phase
        else {
            return self.primary_sample.color.w;
        };

        timed_progress(*start, *end, *elapsed, *duration)
    }

    /// Returns the samples of the active fade `ahead` of its elapsed time.
    ///
    /// The state does not change. A fixed-tick owner renders between two ticks
    /// with this, so the fade changes smoothly while its timing and completion
    /// stay on whole frames.
    pub(super) fn samples_ahead(&self, ahead: Duration) -> FadeSamples {
        let FadePhase::Timed {
            kind,
            start_color,
            target_color,
            start,
            end,
            elapsed,
            duration,
            ..
        } = &self.phase
        else {
            return self.samples();
        };
        let elapsed = elapsed.saturating_add(ahead).min(*duration);
        let progress = timed_progress(*start, *end, elapsed, *duration);
        let use_color_modulation_path = self.color_midrange_modulation;
        FadeSamples {
            primary: derive_timed_sample(
                *kind,
                start_color,
                target_color,
                progress,
                use_color_modulation_path,
            ),
            modulation: if use_color_modulation_path {
                midrange_color_overlay_sample(target_color, progress)
            } else {
                self.modulation_sample.clone()
            },
        }
    }

    /// Clears the overlay and the field-scene modulation.
    fn clear(&mut self) {
        self.primary_sample = FadeSample {
            color: Vec4::new(0.0, 0.0, 0.0, 0.0),
            blend: FadeOverlayBlendMode::Alpha,
        };
        self.modulation_sample = neutral_modulation_sample();
        self.logical_color = FadeColor { r: 0, g: 0, b: 0 };
        self.color_midrange_modulation = false;
        self.phase = FadePhase::Idle;
        self.automatic_fade = AutomaticFadeState::Clear;
    }

    /// Advances the active fade by `dt` without changing completion state.
    ///
    /// Performs a clear that [`FadeState::apply`] left pending.
    pub fn tick(&mut self, dt: Duration) {
        if std::mem::take(&mut self.clear_pending) {
            self.clear();
        }
        let FadePhase::Timed {
            kind,
            start_color,
            target_color,
            start,
            end,
            elapsed,
            duration,
            ..
        } = &mut self.phase
        else {
            return;
        };

        *elapsed = elapsed.saturating_add(dt).min(*duration);

        let progress = timed_progress(*start, *end, *elapsed, *duration);
        let kind = *kind;
        let start_color = *start_color;
        let target_color = *target_color;
        let use_color_modulation_path = self.color_midrange_modulation;

        self.logical_color = logical_color(kind, &start_color, &target_color, progress);
        self.primary_sample = derive_timed_sample(
            kind,
            &start_color,
            &target_color,
            progress,
            use_color_modulation_path,
        );
        if use_color_modulation_path {
            self.modulation_sample = midrange_color_overlay_sample(&target_color, progress);
        }
    }

    /// Finalizes a completed timed fade in the fixed field frame.
    ///
    /// Returns the owner of the fade when it reached its endpoint in this call.
    pub fn finalize_completion(&mut self) -> Option<FadeOwner> {
        let FadePhase::Timed {
            owner,
            kind,
            start_color,
            target_color,
            start,
            end,
            elapsed,
            duration,
        } = &self.phase
        else {
            return None;
        };

        if *elapsed < *duration {
            return None;
        }

        let owner = *owner;
        let kind = *kind;
        let progress = timed_progress(*start, *end, *elapsed, *duration);
        self.logical_color = logical_color(kind, start_color, target_color, progress);
        self.primary_sample = derive_timed_sample(
            kind,
            start_color,
            target_color,
            progress,
            self.color_midrange_modulation,
        );
        if self.color_midrange_modulation {
            self.modulation_sample = midrange_color_overlay_sample(target_color, progress);
        }
        if direction_of(kind) == FadeDirection::In {
            self.modulation_sample = neutral_modulation_sample();
        }
        self.phase = FadePhase::Idle;
        self.automatic_fade = completed_timed_gate_state(kind, self.automatic_fade);
        Some(owner)
    }
}

/// Resolves the current progress for a timed fade phase.
fn timed_progress(start: f32, end: f32, elapsed: Duration, duration: Duration) -> f32 {
    let t = if duration.is_zero() {
        1.0
    } else {
        (elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
    };

    normalize_progress(start + (end - start) * t)
}

/// Clamps a fade-progress value and maps invalid values to clear.
fn normalize_progress(progress: f32) -> f32 {
    if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Scales a duration by a normalized progress span.
fn scale_duration(duration: Duration, factor: f32) -> Duration {
    let factor = normalize_progress(factor);
    if factor <= 0.0 {
        return Duration::ZERO;
    }
    if factor >= 1.0 {
        return duration;
    }

    let scaled_nanos = (duration.as_nanos() as f64 * f64::from(factor)).round();
    if scaled_nanos >= u64::MAX as f64 {
        return duration;
    }

    Duration::from_nanos(scaled_nanos as u64)
}

/// Returns the automatic fade gate state after a timed fade completes.
fn completed_timed_gate_state(
    kind: TimedFadeKind,
    automatic_fade: AutomaticFadeState,
) -> AutomaticFadeState {
    if automatic_fade == AutomaticFadeState::MapTransitionFadingOut {
        return AutomaticFadeState::MapTransitionComplete;
    }

    match kind {
        TimedFadeKind::ColorOverlayFadeIn
        | TimedFadeKind::AdditiveOverlayFadeIn
        | TimedFadeKind::InverseOverlayFadeIn
        | TimedFadeKind::InverseAdditiveFadeIn => AutomaticFadeState::Clear,
        TimedFadeKind::ColorOverlayFadeOut
        | TimedFadeKind::AdditiveOverlayFadeOut
        | TimedFadeKind::InverseOverlayFadeOut
        | TimedFadeKind::InverseAdditiveFadeOut
        | TimedFadeKind::EngineBlackFadeLong
        | TimedFadeKind::LerpSubtractive
        | TimedFadeKind::LerpMultiply => AutomaticFadeState::ExplicitHeld,
    }
}

/// Maps a [`TimedFadeKind`] to its progress direction.
fn direction_of(kind: TimedFadeKind) -> FadeDirection {
    match kind {
        TimedFadeKind::ColorOverlayFadeIn
        | TimedFadeKind::AdditiveOverlayFadeIn
        | TimedFadeKind::InverseOverlayFadeIn
        | TimedFadeKind::InverseAdditiveFadeIn => FadeDirection::In,
        TimedFadeKind::ColorOverlayFadeOut
        | TimedFadeKind::AdditiveOverlayFadeOut
        | TimedFadeKind::InverseOverlayFadeOut
        | TimedFadeKind::InverseAdditiveFadeOut
        | TimedFadeKind::EngineBlackFadeLong
        | TimedFadeKind::LerpSubtractive
        | TimedFadeKind::LerpMultiply => FadeDirection::Out,
    }
}

/// Returns `true` when any channel of `color` falls in the midrange
/// set `[0x15, 0xdb]` to flag types 1 and 2 as "midrange
/// tints" that run on the background-tile modulation path.
fn is_midrange_color(color: &FadeColor) -> bool {
    let in_range = |c: u8| (0x15..=0xdb).contains(&c);
    in_range(color.r) || in_range(color.g) || in_range(color.b)
}

/// Resolves the latched type 1/2 midrange modulation selector.
///
/// Script type 1/2 fade requests with any request RGB channel in
/// `[0x15, 0xdb]` set the selector. Later type 1/2 requests keep using
/// the modulation path until type 0 cleanup, field-load reset, or a
/// solid-black type 1/2 request clears it.
fn color_midrange_modulation_enabled(
    kind: TimedFadeKind,
    currently_enabled: bool,
    color: &FadeColor,
) -> bool {
    if !matches!(
        kind,
        TimedFadeKind::ColorOverlayFadeIn | TimedFadeKind::ColorOverlayFadeOut
    ) {
        return currently_enabled;
    }

    if color.r == 0 && color.g == 0 && color.b == 0 {
        return false;
    }

    currently_enabled || is_midrange_color(color)
}
