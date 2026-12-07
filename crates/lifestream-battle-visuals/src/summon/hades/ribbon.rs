//! Builds Hades's curved ring ribbons and the burst strips around the magic circle.
//!
//! [`super::Hades`] starts both families in the placement frame. Positions are frame-local:
//! native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01` in the frame's axes,
//! and a native yaw `y` turns by `-y` about Bevy Y. All quads are untextured,
//! Gouraud and additive.
//!
//! # Curved ribbons
//!
//! Two ribbons with base yaws `0x400` and `0xc00` start at age 25. Ribbon
//! frame `a` adds the point native `Ry(base + 0x50 * max(a - 1, 0)) * (0, 0, -3000)`
//! on the ground. Frames 1..=60 draw the window of points `0..=a` while
//! `a < 40`, then `2 * (a - 40)..=a`. A section spans its point and native
//! `(0, -1000, 0)` above it. The bottom edge mixes black toward raw RGB
//! `(0x68, 0x68, 0xa8)` with `f = min(trunc(0x1000 / (n - 1)) * i, 0x1000) / 0x1000`
//! over the `n` window points; the top edge stays black.
//!
//! # Burst strips
//!
//! Each strip stands on a circle around the frame at native radius `r` and yaw
//! `y`, 372 native units above the frame (the magic circle's lift). It has 13
//! points `P_k = Ry(y) * (0, 0, -r) + (0, k * dy, 0)` and its edges lie
//! `+-w / 2` along `Ry(y) * (1, 0, 0)`. Strip frame `a = 0..N` draws with the
//! width `w`, which starts at `v`, grows by `v` after each frame below `N / 2`
//! and shrinks by `v` afterwards. Point `k` has raw RGB mixed from
//! `(0x68, 0x68, 0x68)` toward `(2, 2, 0x30)` with `f = 341 * k / 0x1000`.

use lifestream_battle::authoring::recipe::{
    mix_raw, ramp_step, QuadTrailBuilder, QuadTrailFrame, TrailQuad, TrailVertex,
};
use lifestream_fixed::{Angle, Q12};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_battle::authoring::BATTLE_SCALE;

/// Converts a native yaw in units of `0x1000` per turn to a Bevy rotation about Y.
fn yaw(angle: i32) -> Quat {
    Quat::from_rotation_y(-Angle(angle).radians())
}

/// Defines the curved ribbon radius: native 3000 converts to 30 world units.
const CURVE_RADIUS: f32 = 30.0;

/// Defines the curved ribbon height: native 1000 converts to 10 world units.
const CURVE_HEIGHT: f32 = 10.0;

/// Defines the curved ribbon's bottom edge color at the newest point.
const CURVE_COLOR: [u8; 3] = [0x68, 0x68, 0xa8];

/// Defines the last curved ribbon frame that draws.
pub(super) const CURVE_LAST: u16 = 60;

/// Draws a curved ring ribbon around the placement frame.
///
/// The only anchor is the placement frame.
#[derive(Debug)]
pub(super) struct CurvedRibbon {
    /// Base yaw in native units of `0x1000` per turn.
    pub base: i32,
}

impl QuadTrailBuilder for CurvedRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let age = usize::from(frame.age);
        if frame.age > CURVE_LAST {
            return Ok(false);
        }
        let first = if age < 40 { 0 } else { 2 * (age - 40) };
        let count = age + 1 - first;
        let segments = count.saturating_sub(1);
        let sections: Vec<[TrailVertex; 2]> = (first..=age)
            .enumerate()
            .map(|(index, point)| {
                let turn = self.base + 0x50 * point.saturating_sub(1) as i32;
                let bottom = origin.position
                    + origin.rotation * (yaw(turn) * Vec3::new(0.0, 0.0, CURVE_RADIUS));
                let rgb = mix_raw([0, 0, 0], CURVE_COLOR, ramp_step(index, segments));
                [
                    TrailVertex::raw(bottom, rgb),
                    TrailVertex::raw(bottom + origin.rotation * (Vec3::Y * CURVE_HEIGHT), [0; 3]),
                ]
            })
            .collect();
        // Frame 0 only adds its point.
        if age > 0 {
            for pair in sections.windows(2) {
                let [older, newer] = pair else {
                    continue;
                };
                TrailQuad::strip(older, newer, false, quads);
            }
        }
        Ok(true)
    }
}

/// Defines the burst strip lift: the magic circle sits 372 native units above the placement frame.
const BURST_LIFT: f32 = 3.72;

/// Defines the burst strip's point count.
const BURST_POINTS: i32 = 13;

/// Lists the burst strip's bottom and top raw RGB.
const BURST_COLORS: [[u8; 3]; 2] = [[0x68, 0x68, 0x68], [2, 2, 0x30]];

/// Draws a burst strip that stands on the magic circle.
///
/// The only anchor is the placement frame.
#[derive(Debug)]
pub(super) struct BurstStrip {
    /// Yaw in native units of `0x1000` per turn.
    pub yaw: i32,
    /// Width step `v` in native units.
    pub step: i32,
    /// Radius `r` in native units.
    pub radius: i32,
    /// Vertical step `dy` in native units, negative upward.
    pub rise: i32,
    /// Number of drawn frames `N`, in `4..=7`.
    pub frames: u16,
}

impl QuadTrailBuilder for BurstStrip {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let Some(origin) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        if frame.age >= self.frames {
            return Ok(false);
        }
        // The width grows after the frames below N / 2 and shrinks after the others.
        let half = self.frames / 2;
        let grown = i32::from(frame.age.min(half));
        let shrunk = i32::from(frame.age.saturating_sub(half));
        let width = self.step * (1 + grown - shrunk);
        let turn = yaw(self.yaw);
        let side = origin.rotation * (turn * Vec3::new(width as f32 * 0.005, 0.0, 0.0));
        let sections: Vec<[TrailVertex; 2]> = (0..BURST_POINTS)
            .map(|index| {
                // Native (0, k * dy, 0) with negative dy rises; Bevy negates Y.
                let local = turn * Vec3::new(0.0, 0.0, self.radius as f32 * BATTLE_SCALE)
                    + Vec3::Y * (BURST_LIFT - (index * self.rise) as f32 * BATTLE_SCALE);
                let center = origin.position + origin.rotation * local;
                let rgb = mix_raw(BURST_COLORS[0], BURST_COLORS[1], Q12(341 * index).to_f32());
                [
                    TrailVertex::raw(center - side, rgb),
                    TrailVertex::raw(center + side, rgb),
                ]
            })
            .collect();
        for pair in sections.windows(2) {
            let [older, newer] = pair else {
                continue;
            };
            TrailQuad::strip(older, newer, false, quads);
        }
        Ok(true)
    }
}
