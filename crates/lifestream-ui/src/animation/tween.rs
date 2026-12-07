//! Elapsed-time interpolation for UI entities lives here.
//!
//! UI callers attach typed translation animations with explicit endpoints and
//! durations. The shared [`Update`] system advances them from real elapsed
//! time, applies exact final values, and emits completion messages. Domain
//! state owns transition decisions and uses [`UiAnimationToken`] only to match
//! completions with requested tracks.

use crate::color::UiColorMaterial;
use std::time::Duration;

use bevy::prelude::*;

/// Identifies a caller-owned UI animation track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiAnimationToken(
    /// Caller-selected completion identity retained by the animation until it finishes.
    pub u32,
);

/// Reports that a UI animation reached its final endpoint.
#[derive(Message, Debug, Clone)]
pub struct UiAnimationCompleted {
    /// Entity whose animated property reached its final value.
    pub entity: Entity,
    /// Caller-owned track identity supplied when the animation started.
    pub token: UiAnimationToken,
}

/// Interpolates an entity's translation in Bevy UI coordinates.
#[derive(Component, Debug, Clone)]
pub struct UiTranslationAnimation {
    /// Translation at elapsed time zero, in Bevy UI coordinates.
    from: Vec3,
    /// Translation at completion, in Bevy UI coordinates.
    to: Vec3,
    /// Real elapsed time accumulated during [`Update`].
    elapsed: Duration,
    /// Real duration of the linear interpolation.
    duration: Duration,
    /// Caller-owned identity returned through [`UiAnimationCompleted`].
    token: UiAnimationToken,
}

/// Interpolates a solid-color material's alpha channel.
#[derive(Component, Debug, Clone)]
pub struct UiColorAlphaAnimation {
    /// Alpha at elapsed time zero in normalized display units.
    from: f32,
    /// Alpha at completion in normalized display units.
    to: f32,
    /// Real elapsed time accumulated during [`Update`].
    elapsed: Duration,
    /// Real duration of the linear interpolation.
    duration: Duration,
    /// Caller-owned identity returned through [`UiAnimationCompleted`].
    token: UiAnimationToken,
}

/// Alternates an entity between inherited and hidden visibility.
#[derive(Component, Debug, Clone)]
pub struct UiVisibilityAnimation {
    /// Real elapsed time accumulated during [`Update`].
    elapsed: Duration,
    /// Duration of each visible or hidden phase in real time.
    phase_duration: Duration,
}

impl UiVisibilityAnimation {
    /// Creates a visibility blink with equal visible and hidden phases.
    pub fn blinking(phase_duration: Duration) -> Self {
        Self {
            elapsed: Duration::ZERO,
            phase_duration,
        }
    }
}

impl UiTranslationAnimation {
    /// Creates a linear translation animation with explicit endpoints.
    pub fn linear(from: Vec3, to: Vec3, duration: Duration, token: UiAnimationToken) -> Self {
        Self {
            from,
            to,
            elapsed: Duration::ZERO,
            duration,
            token,
        }
    }
}

impl UiColorAlphaAnimation {
    /// Creates a linear alpha animation with normalized endpoints.
    pub fn linear(from: f32, to: f32, duration: Duration, token: UiAnimationToken) -> Self {
        Self {
            from: from.clamp(0.0, 1.0),
            to: to.clamp(0.0, 1.0),
            elapsed: Duration::ZERO,
            duration,
            token,
        }
    }
}

/// Advances UI translation animations during uncapped [`Update`].
pub(crate) fn ui_advance_translation_animations(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut animations: Query<(Entity, &mut Transform, &mut UiTranslationAnimation)>,
    mut completions: MessageWriter<UiAnimationCompleted>,
) {
    for (entity, mut transform, mut animation) in &mut animations {
        animation.elapsed = animation.elapsed.saturating_add(time.delta());
        let duration_seconds = animation.duration.as_secs_f32();
        let progress = if duration_seconds <= 0.0 {
            1.0
        } else {
            (animation.elapsed.as_secs_f32() / duration_seconds).clamp(0.0, 1.0)
        };
        transform.translation = animation.from.lerp(animation.to, progress);

        if progress < 1.0 {
            continue;
        }
        transform.translation = animation.to;
        commands.entity(entity).remove::<UiTranslationAnimation>();
        completions.write(UiAnimationCompleted {
            entity,
            token: animation.token,
        });
    }
}

/// Advances solid-color alpha animations during uncapped [`Update`].
pub(crate) fn ui_advance_color_alpha_animations(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut animations: Query<(
        Entity,
        &MeshMaterial2d<UiColorMaterial>,
        &mut UiColorAlphaAnimation,
    )>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
    mut completions: MessageWriter<UiAnimationCompleted>,
) {
    for (entity, material_handle, mut animation) in &mut animations {
        animation.elapsed = animation.elapsed.saturating_add(time.delta());
        let duration_seconds = animation.duration.as_secs_f32();
        let progress = if duration_seconds <= 0.0 {
            1.0
        } else {
            (animation.elapsed.as_secs_f32() / duration_seconds).clamp(0.0, 1.0)
        };
        let alpha = animation.from + (animation.to - animation.from) * progress;
        if let Some(mut material) = materials.get_mut(&material_handle.0) {
            material.color = material.color.with_alpha(alpha);
        }
        if progress < 1.0 {
            continue;
        }
        commands.entity(entity).remove::<UiColorAlphaAnimation>();
        completions.write(UiAnimationCompleted {
            entity,
            token: animation.token,
        });
    }
}

/// Advances visibility animations during uncapped [`Update`].
pub(crate) fn ui_advance_visibility_animations(
    time: Res<Time<Real>>,
    mut animations: Query<(&mut UiVisibilityAnimation, &mut Visibility)>,
) {
    for (mut animation, mut visibility) in &mut animations {
        animation.elapsed = animation.elapsed.saturating_add(time.delta());
        let phase_seconds = animation.phase_duration.as_secs_f64();
        if phase_seconds <= 0.0 {
            *visibility = Visibility::Inherited;
            continue;
        }
        let phase = (animation.elapsed.as_secs_f64() / phase_seconds).floor() as u64;
        *visibility = if phase.is_multiple_of(2) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
