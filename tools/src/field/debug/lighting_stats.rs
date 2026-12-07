//! Accumulates color-channel and normal-length statistics.

use super::lighting_math::vector_len;

use lifestream_formats::common::image::Color;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// Tracks per-channel color ranges and averages.
#[derive(Default)]
pub(super) struct ColorStats {
    /// Number of color samples.
    count: u64,
    /// Minimum RGB channel values.
    min: [u8; 3],
    /// Maximum RGB channel values.
    max: [u8; 3],
    /// Sum of RGB channel values.
    sum: [u64; 3],
}

impl ColorStats {
    /// Creates statistics from color entries.
    pub(super) fn from_colors(colors: &[Color]) -> Self {
        let mut stats = Self::default();
        for color in colors.iter() {
            stats.add_color(color);
        }
        stats
    }

    /// Adds a color sample.
    pub(super) fn add_color(&mut self, color: &Color) {
        self.add_channels(color.r, color.g, color.b);
    }

    /// Adds one RGB sample.
    pub(super) fn add_channels(&mut self, r: u8, g: u8, b: u8) {
        if self.count == 0 {
            self.min = [r, g, b];
            self.max = [r, g, b];
        } else {
            self.min[0] = self.min[0].min(r);
            self.min[1] = self.min[1].min(g);
            self.min[2] = self.min[2].min(b);
            self.max[0] = self.max[0].max(r);
            self.max[1] = self.max[1].max(g);
            self.max[2] = self.max[2].max(b);
        }
        self.count += 1;
        self.sum[0] += u64::from(r);
        self.sum[1] += u64::from(g);
        self.sum[2] += u64::from(b);
    }
}

impl Display for ColorStats {
    /// Formats accumulated samples and ranges.
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        if self.count == 0 {
            return write!(f, "count=0");
        }
        write!(
            f,
            "count={}, min=({},{},{}), avg=({:.1},{:.1},{:.1}), max=({},{},{})",
            self.count,
            self.min[0],
            self.min[1],
            self.min[2],
            self.sum[0] as f32 / self.count as f32,
            self.sum[1] as f32 / self.count as f32,
            self.sum[2] as f32 / self.count as f32,
            self.max[0],
            self.max[1],
            self.max[2]
        )
    }
}

/// Tracks normal-vector length ranges and averages.
#[derive(Default)]
pub(super) struct NormalStats {
    /// Number of normal samples.
    count: u64,
    /// Minimum vector length.
    min: f32,
    /// Maximum vector length.
    max: f32,
    /// Sum of vector lengths.
    sum: f32,
}

impl NormalStats {
    /// Creates statistics from normal vectors.
    pub(super) fn from_normals(normals: impl Iterator<Item = [f32; 3]>) -> Self {
        let mut stats = Self::default();
        for normal in normals {
            let len = vector_len(normal);
            if stats.count == 0 {
                stats.min = len;
                stats.max = len;
            } else {
                stats.min = stats.min.min(len);
                stats.max = stats.max.max(len);
            }
            stats.count += 1;
            stats.sum += len;
        }
        stats
    }
}

impl Display for NormalStats {
    /// Formats accumulated samples and ranges.
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        if self.count == 0 {
            return write!(f, "count=0");
        }
        write!(
            f,
            "count={}, len_min={:.4}, len_avg={:.4}, len_max={:.4}",
            self.count,
            self.min,
            self.sum / self.count as f32,
            self.max
        )
    }
}
