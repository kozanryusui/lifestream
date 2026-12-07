//! Presents interpolated resource intervals, ATB fills and Limit colors.
//!
//! Party menu samples drive retained gradient meshes. Rendering changes widths
//! between logic ticks without advancing combat. Limit samples follow displayed
//! result boundaries while colors use the displayed statuses. Barrier and Magic
//! Barrier bars show the actor's duration counters minus the clock units that
//! elapsed during the current action.

use super::sample::{AtbSamples, LimitSamples, MenuAge, PanelResources, SelectionPulse};
use crate::{
    combatant::ActorIdentity, menu::state::MenuState, presentation::resources::DisplayedActor,
    status::StatusTimers,
};
use lifestream_ui::{
    gauge::{UiGaugeFill, LIMIT_FULL_COLORS},
    gradient::{build_gradient_rects, UiGradientCorners, UiGradientRect},
};

use bevy::prelude::*;
use lifestream_formats::StatusEffect;

/// Selects a resource underbar channel for an actor-bound mesh.
pub(crate) enum BarResource {
    /// Displays HP and its pending resource interval.
    Hp,
    /// Displays MP and its pending resource interval.
    Mp,
}

/// Retains the resource binding and last geometry sample until screen teardown.
#[derive(Component)]
pub(crate) struct Underbar {
    /// Scene-owned actor supplying displayed resource samples.
    pub(super) actor: Entity,
    /// Construction-selected resource channel retained through the screen lifetime.
    pub(super) kind: BarResource,
    /// Construction-selected full width in logical UI pixels.
    pub(super) width: f32,
    /// Last geometry's interpolated value and target in points multiplied by 256, and maximum in points.
    pub(super) shown: Option<(f64, u64, u32)>,
}

/// Selects the value and color policy for an actor-bound gauge.
pub(crate) enum GaugeKind {
    /// Displays sampled ATB and the selected-ready-actor pulse.
    Atb,
    /// Displays interpolated Limit progress and displayed status colors.
    Limit,
    /// Displays the remaining [`StatusEffect::Barrier`] duration in color `0x80800000`.
    Barrier,
    /// Displays the remaining [`StatusEffect::MagicBarrier`] duration in color `0x80804000`.
    MagicBarrier,
}

/// Retains an actor gauge binding until screen teardown.
#[derive(Component)]
pub(crate) struct PanelGauge {
    /// Scene-owned actor whose gauge supplies this fill.
    pub(super) actor: Entity,
    /// Construction-selected gauge channel retained through the screen lifetime.
    pub(super) kind: GaugeKind,
}

/// Interpolates retained status geometry in [`Update`] before transform propagation.
///
/// Resource meshes preserve the background, changing interval and low fill order.
/// Gauge values retain their left edge. Geometry clamps to its panel extent
/// when modded values exceed the displayed maximum.
pub(crate) fn present(
    time: Res<Time<Fixed>>,
    roots: Query<(&MenuState, &SelectionPulse, &MenuAge)>,
    actors: Query<(
        &ActorIdentity,
        &LimitSamples,
        &DisplayedActor,
        &PanelResources,
        &AtbSamples,
        Option<&StatusTimers>,
    )>,
    mut underbars: Query<(&mut Underbar, &Mesh2d)>,
    mut gauges: Query<(&PanelGauge, &mut UiGaugeFill)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let fraction = time.overstep_fraction();
    let Ok((state, pulse, age)) = roots.single() else {
        return;
    };
    let selected = match state {
        MenuState::Commands { actor, .. } => Some(actor),
        _ => None,
    };
    for (mut bar, handle) in &mut underbars {
        let Ok((_, _, _, resources, _, _)) = actors.get(bar.actor) else {
            continue;
        };
        let width = bar.width;
        let (channel, color) = match bar.kind {
            BarResource::Hp => (&resources.hp, 0x800080ff),
            BarResource::Mp => (&resources.mp, 0x8000ff80),
        };
        let current = channel.previous as f64
            + (channel.current as f64 - channel.previous as f64) * f64::from(fraction);
        let shown = (current, channel.target, channel.maximum);
        if bar.shown.as_ref() == Some(&shown) {
            continue;
        }
        let Some(mut mesh) = meshes.get_mut(&handle.0) else {
            continue;
        };
        let mut rectangles = Vec::new();
        if channel.maximum != 0 {
            rectangles.push(UiGradientRect::new(
                0.0,
                0.0,
                width,
                2.0,
                UiGradientCorners::from_argb(0x80500000, 0x80500000, 0x80000000, 0x80000000),
            ));
            let target = channel.target as f64;
            let maximum = f64::from(channel.maximum) * 256.0;
            let low = (current.min(target) / maximum).clamp(0.0, 1.0) as f32 * width;
            let high = (current.max(target) / maximum).clamp(0.0, 1.0) as f32 * width;
            if current != target {
                let interval_color = if current < target {
                    0x8000c850
                } else {
                    0x80c80000
                };
                rectangles.push(UiGradientRect::new(
                    0.0,
                    0.0,
                    high,
                    1.0,
                    UiGradientCorners::from_argb(
                        interval_color,
                        interval_color,
                        interval_color,
                        interval_color,
                    ),
                ));
            }
            rectangles.push(UiGradientRect::new(
                0.0,
                0.0,
                low,
                1.0,
                UiGradientCorners::from_argb(color, 0x80c8c8c8, color, 0x80c8c8c8),
            ));
        }
        *mesh = build_gradient_rects(&rectangles);
        bar.shown = Some(shown);
    }
    for (gauge, mut fill) in &mut gauges {
        let Ok((identity, samples, displayed, _, atb, timers)) = actors.get(gauge.actor) else {
            continue;
        };
        let (ratio, color) = match gauge.kind {
            GaugeKind::Atb => {
                let fill = f32::from(atb.previous)
                    + (f32::from(atb.current) - f32::from(atb.previous)) * fraction;
                let color = if atb.current == u16::MAX {
                    if selected == Some(&identity.id) {
                        let value =
                            (pulse.previous + (pulse.current - pulse.previous) * fraction) as u32;
                        (value << 16) | ((value / 2) << 8)
                    } else {
                        0x80808020
                    }
                } else {
                    0x80108040
                };
                (fill / f32::from(u16::MAX), color)
            }
            GaugeKind::Limit => {
                let limit = samples.current;
                let fill = f32::from(samples.previous)
                    + (f32::from(limit) - f32::from(samples.previous)) * fraction;
                let color = if limit == u8::MAX {
                    LIMIT_FULL_COLORS
                        .get(((age.mutations >> 1) & 7) as usize)
                        .map_or(0x80000080, |color| (color & 0x00ffffff) | 0x80000000)
                } else if displayed.detail.contains(&StatusEffect::Sadness) {
                    0x80000080
                } else if displayed.detail.contains(&StatusEffect::Fury) {
                    0x80800000
                } else {
                    0x80802050
                };
                (fill / f32::from(u8::MAX), color)
            }
            GaugeKind::Barrier | GaugeKind::MagicBarrier => {
                let (effect, color) = match gauge.kind {
                    GaugeKind::Barrier => (StatusEffect::Barrier, 0x80800000),
                    _ => (StatusEffect::MagicBarrier, 0x80804000),
                };
                let remaining = timers.map_or(0, |timers| timers.shown_for(&effect));
                // The panel stores twice the remaining units and draws a quarter of
                // that in 640-pixel-wide units: (2 * remaining) >> 2, halved again
                // for logical UI pixels. The full duration 127 gives 63 / 2 = 31.5.
                let width = f32::from((u16::from(remaining) * 2) >> 2) / 2.0;
                if fill.width != width || fill.argb != color {
                    fill.width = width;
                    fill.argb = color;
                }
                continue;
            }
        };
        let width = ratio.clamp(0.0, 1.0) * 31.5;
        if fill.width != width || fill.argb != color {
            fill.width = width;
            fill.argb = color;
        }
    }
}
