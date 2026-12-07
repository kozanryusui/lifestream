//! Feedback clocks advance independently of the menu's input repeat policy.
//!
//! Screens choose dismissal buttons and own geometry. This module owns the
//! 60 Hz opening, dwell, and closing intervals used by transient messages.

/// Describes the drawing work required after advancing a message clock.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FeedbackStep {
    /// Keeps the current message geometry.
    Unchanged,
    /// Replaces geometry at an opening or closing boundary.
    Redraw,
    /// Removes the message and releases input on the following update.
    Finished,
}

/// Names the drawing stage of a transient message at the current frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FeedbackFrame {
    /// Opening frames 0 and 1; `first` marks frame 0.
    Opening {
        /// Whether this is the first opening frame.
        first: bool,
    },
    /// Full-size dwell from frame 2 until the closing starts.
    Dwell,
    /// Closing frames 42 and 43; `first` marks frame 42.
    Closing {
        /// Whether this is the first closing frame.
        first: bool,
    },
}

/// Returns the drawing stage at `seconds`, or [`None`] when the message
/// finished at frame 44, the frame at which [`advance`] reports
/// [`FeedbackStep::Finished`].
pub(crate) fn frame(seconds: f32) -> Option<FeedbackFrame> {
    let frame = seconds / (1.0 / 60.0);
    if frame < 1.0 {
        Some(FeedbackFrame::Opening { first: true })
    } else if frame < 2.0 {
        Some(FeedbackFrame::Opening { first: false })
    } else if frame < 42.0 {
        Some(FeedbackFrame::Dwell)
    } else if frame < 43.0 {
        Some(FeedbackFrame::Closing { first: true })
    } else if frame < 44.0 {
        Some(FeedbackFrame::Closing { first: false })
    } else {
        None
    }
}

/// Advances elapsed seconds and accepts dismissal after frame 22.
pub(crate) fn advance(seconds: &mut f32, delta: f32, dismiss: bool) -> FeedbackStep {
    let previous = (*seconds * 60.0) as u32;
    *seconds += delta;
    // Dismissal begins when fewer than 0x14 dwell frames remain.
    if (23.0 / 60.0..42.0 / 60.0).contains(seconds) && dismiss {
        *seconds = 42.0 / 60.0;
    }
    let frame = (*seconds * 60.0) as u32;
    if frame >= 44 {
        FeedbackStep::Finished
    } else if previous != frame && (previous < 2 || frame >= 42) {
        FeedbackStep::Redraw
    } else {
        FeedbackStep::Unchanged
    }
}
