//! Converts the original's stage fade requests to arena fade weights for enemy definitions.
//!
//! A stage fade request names a Q12 target and a duration in battle frames. It
//! starts a fade only when no fade runs: the Q16 accumulator restarts from the
//! current Q12 fade `f` and moves by `(target * 0x10000 - (f << 16)) / ticks`
//! on the request's age and the next `ticks - 1` frames. The Q12 fade maps to
//! the arena fade weight through [`color::stage_weight`].

use lifestream_battle::authoring::color;

/// Describes a stage fade request.
pub(super) struct FadeRequest {
    /// Invocation age of the request in battle frames.
    pub(super) age: u32,
    /// Q12 target fade; `0x1000` is full color.
    pub(super) target: i64,
    /// Positive fade duration in battle frames.
    pub(super) ticks: i64,
}

/// Returns the arena fade weights from invocation age 0 through the end of the last fade.
///
/// Requests with zero ticks are ignored.
pub(super) fn stage_fade(requests: &[FadeRequest]) -> Vec<f32> {
    let last = requests
        .iter()
        .map(|request| request.age + request.ticks.max(0) as u32)
        .max()
        .unwrap_or(0);
    let mut value = 0i64;
    let mut fade: Option<(i64, i64)> = None;
    (0..=last)
        .map(|age| {
            if fade.is_none() {
                if let Some(request) = requests
                    .iter()
                    .find(|request| request.age == age && request.ticks > 0)
                {
                    // A request restarts the accumulator from the current Q12 fade.
                    value = (value >> 16) << 16;
                    fade = Some((
                        (request.target * 0x10000 - value) / request.ticks,
                        request.ticks,
                    ));
                }
            }
            if let Some((step, remaining)) = fade {
                value += step;
                fade = (remaining > 1).then_some((step, remaining - 1));
            }
            // Clamping to 0..=0x1000 keeps the cast lossless and does not change the weight.
            color::stage_weight((value >> 16).clamp(0, 0x1000) as i32)
        })
        .collect()
}
