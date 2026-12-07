//! Runs the short-lived spark effects of crashing enemies.
//!
//! A crashing enemy emits a spark every frame. A spark shows the hit spark
//! models `0xab`, `0xac` and `0xaa` in turn and disappears after three frames.

use super::math::Placement;

/// Model id of the first hit spark frame.
const SPARK_MODEL: u8 = 0xaa;
/// Lifetime of a spark in frames.
const SPARK_FRAMES: u8 = 3;
/// Most effects alive at the same time.
const POOL_SIZE: usize = 100;

/// Holds a spark effect.
#[derive(Debug, Clone)]
pub(crate) struct Spark {
    /// World placement.
    pub placement: Placement,
    /// Model id shown in the current frame.
    pub model: u8,
    /// Frames shown so far.
    age: u8,
}

/// Holds the active spark effects.
#[derive(Default)]
pub(crate) struct Effects {
    /// Active sparks in spawn order.
    pub sparks: Vec<Spark>,
}

impl Effects {
    /// Spawns a spark unless the pool is full.
    pub(crate) fn spawn(&mut self, placement: Placement) {
        if self.sparks.len() < POOL_SIZE {
            self.sparks.push(Spark {
                placement,
                model: SPARK_MODEL,
                age: 0,
            });
        }
    }

    /// Advances every spark by a frame and removes finished sparks.
    pub(crate) fn tick(&mut self) {
        for spark in &mut self.sparks {
            spark.age += 1;
            spark.model = SPARK_MODEL + spark.age % 3;
        }
        self.sparks.retain(|spark| spark.age <= SPARK_FRAMES);
    }
}
