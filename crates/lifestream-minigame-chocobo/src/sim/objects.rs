//! Animates the course objects.
//!
//! Each course has a table of animated objects. A waypoint names the
//! object that draws while the waypoint lies in the drawn window; drawing
//! advances the object animation by its step. Waypoint triggers set the
//! step to `1` (forward) or `-1` (backward).

use crate::tables::CourseObject;

use lifestream_formats::minigame::chocobo::ObjectTrigger;

/// Holds the animation state of a course object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ObjectState {
    /// Frame step per drawn frame.
    pub step: i32,
    /// Animation frame shown next; drawing adds [`Self::step`] to it.
    pub frame: i32,
    /// Whether the animation restarts after the last frame.
    looped: bool,
    /// Frame count of the object animation.
    frames: i32,
}

/// Holds the course objects of a race.
#[derive(Debug, Clone, Default)]
pub(crate) struct Objects {
    /// Object states in table order.
    pub states: Vec<ObjectState>,
    /// Objects drawn in the current frame with the frame they show, in draw order.
    pub drawn: Vec<(usize, i32)>,
}

impl Objects {
    /// Builds the objects from the course table and the animation frame
    /// count of each object's model instance.
    pub(crate) fn new(table: &[CourseObject], frames: impl Fn(usize) -> i32) -> Self {
        Self {
            states: table
                .iter()
                .map(|object| ObjectState {
                    step: i32::from(object.step),
                    frame: i32::from(object.frame),
                    looped: object.looped,
                    frames: frames(usize::from(object.instance)),
                })
                .collect(),
            drawn: Vec::new(),
        }
    }

    /// Applies a waypoint object trigger (`FUN_007722f6`).
    ///
    /// The trigger sets the animation direction of its object state.
    pub(crate) fn trigger(&mut self, trigger: &ObjectTrigger) {
        if let Some(state) = self.states.get_mut(trigger.state) {
            state.step = if trigger.backward { -1 } else { 1 };
        }
    }

    /// Draws object `index` and advances its animation (`FUN_0077cd69`).
    pub(crate) fn draw(&mut self, index: usize) {
        let Some(state) = self.states.get_mut(index) else {
            return;
        };
        self.drawn.push((index, state.frame));
        state.frame += state.step;
        if state.frames <= state.frame {
            state.frame = if state.looped { 0 } else { state.frames };
        }
        if state.frame < 0 {
            state.frame = 0;
        }
    }
}
