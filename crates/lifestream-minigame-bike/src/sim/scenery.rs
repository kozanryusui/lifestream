//! Places scenery models next to new road slices.
//!
//! Ten lanes run in parallel. Each new slice advances every lane by one step
//! of its current pattern. A step with a model places that model at the lane
//! offset relative to the slice. Models stay until their slice leaves the
//! ring.

use super::{
    math::{Angles, Placement},
    road::Road,
};

use lifestream_formats::minigame::bike::{BikeCourse, SceneryRecord, SCENERY_LANE_COUNT};

/// Lanes below this index keep the models level instead of following the road roll.
const LEVEL_LANES: usize = 6;

/// Describes a scenery model next to a slice.
#[derive(Debug, Clone)]
pub(crate) struct SceneryModel {
    /// Model id in the RSD name table.
    pub model: u8,
    /// Placement in world units.
    pub placement: Placement,
}

/// Holds the progress of the ten lanes.
#[derive(Default)]
pub(crate) struct Scenery {
    /// Lane states in lane order.
    lanes: [Lane; SCENERY_LANE_COUNT],
}

/// Holds the progress of a lane.
#[derive(Default)]
struct Lane {
    /// Index of the next record to load.
    next_record: usize,
    /// Index of the current record in the lane; `None` loads the next record.
    record: Option<usize>,
    /// Pattern repetitions left.
    repeat: u16,
    /// Step in the current pattern; wraps at 256, so a pattern without steps
    /// lasts 256 steps.
    step: u8,
    /// Height of the last anchor step in world units.
    anchor_height: i32,
}

impl Scenery {
    /// Advances every lane for the slice in `slot` and returns the models to place.
    pub(crate) fn advance(
        &mut self,
        course: &BikeCourse,
        road: &Road,
        slot: usize,
    ) -> Vec<SceneryModel> {
        let distance = (slot as i32) << 8;
        let mut models = Vec::new();
        for (index, lane) in self.lanes.iter_mut().enumerate() {
            let Some((model, record)) = lane.step(course, index) else {
                continue;
            };
            let offset = i32::from(record.offset_x);
            let height = i32::from(record.height);
            match model {
                None => {
                    if record.stores_anchor {
                        lane.anchor_height = road.placement_level(distance, offset).position.y;
                    }
                }
                Some(model) => {
                    let mut placement = if index < LEVEL_LANES {
                        let level = road.placement_level(distance, offset);
                        Placement {
                            position: level.position,
                            angles: Angles {
                                pitch: 0,
                                yaw: level.angles.yaw,
                                roll: 0,
                            },
                        }
                    } else {
                        road.placement(distance, offset)
                    };
                    placement.angles.yaw += i32::from(record.yaw);
                    placement.position.y = if record.height_from_anchor {
                        lane.anchor_height - height
                    } else {
                        placement.position.y - height
                    };
                    models.push(SceneryModel { model, placement });
                }
            }
        }
        models
    }
}

impl Lane {
    /// Returns the model of the next step and the record that places it.
    ///
    /// Returns `None` after the last record of the lane.
    fn step<'a>(
        &mut self,
        course: &'a BikeCourse,
        lane: usize,
    ) -> Option<(Option<u8>, &'a SceneryRecord)> {
        let records = course.scenery_lanes.get(lane)?;
        let index = match self.record {
            Some(index) => index,
            None => {
                let index = self.next_record;
                let record = records.get(index)?;
                self.next_record += 1;
                self.repeat = record.repeat;
                self.step = 0;
                self.record = Some(index);
                index
            }
        };
        let record = records.get(index)?;
        let pattern = course.scenery_patterns.get(record.pattern)?;
        let model = pattern.get(usize::from(self.step)).copied().flatten();
        self.step = self.step.wrapping_add(1);
        if usize::from(self.step) == pattern.len() % 256 {
            self.step = 0;
            self.repeat = self.repeat.wrapping_sub(1);
            if self.repeat == 0 {
                self.record = None;
            }
        }
        Some((model, record))
    }
}
