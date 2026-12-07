//! Measures frame times and their phases for performance runs.
//!
//! The executable inserts [`FrameStats`] from `--frame-stats`. From the start
//! tick on, every frame records its duration split into phases. When the app
//! exits, the run logs the frame time percentiles and the mean time per phase,
//! once over all frames and once over the slowest five percent.
//!
//! # Phases
//!
//! A frame lasts from the start of [`First`] to the start of the next
//! [`First`]. Render-world systems timestamp their phases into a static,
//! because the render world has no access to main-world resources.
//!
//! | Phase | Span |
//! | --- | --- |
//! | main | [`First`] through [`Last`] of the main world |
//! | extract | End of [`Last`] to the start of the [`Render`] schedule |
//! | prepare | Asset preparation and view creation before window acquisition |
//! | acquire | [`prepare_windows`], which waits for a swapchain image |
//! | queue | Queueing, sorting and preparing after acquisition |
//! | render | [`render_system`]: render graph, submission and presentation |
//! | tail | End of [`render_system`] to the next [`First`]: cleanup and window events |
//!
//! The cpu value sums all phases except acquire and tail, which wait on the
//! GPU and the compositor. Runs without vsync measure throughput.
//!
//! # Render passes
//!
//! The plugin also adds Bevy's render diagnostics. On exit the run logs every
//! render pass with its count per frame and its CPU and GPU time per frame,
//! summed over all cameras that run it. GPU times need the timestamp query
//! features that the executable requests together with `--frame-stats`.

use bevy::{
    diagnostic::DiagnosticsStore,
    prelude::*,
    render::{
        diagnostic::RenderDiagnosticsPlugin, renderer::render_system,
        view::window::prepare_windows, Render, RenderApp, RenderSystems,
    },
};
use log::{error, info};
use std::{
    collections::{BTreeMap, HashMap},
    mem,
    sync::Mutex,
    time::Instant,
};

/// Number of recorded frame phases.
const PHASES: usize = 7;
/// Phase names in log order.
const PHASE_NAMES: [&str; PHASES] = [
    "main", "extract", "prepare", "acquire", "queue", "render", "tail",
];

/// Render-world timestamps of the current frame: render start, window
/// acquisition start and end, and render system start and end.
static RENDER_MARKS: Mutex<[Option<Instant>; 5]> = Mutex::new([None; 5]);

/// Requests frame statistics from a fixed tick on.
///
/// The executable inserts it from `--frame-stats`; [`FrameStatsPlugin`] owns
/// the samples and logs them when [`AppExit`] is written.
#[derive(Resource)]
pub struct FrameStats {
    /// Fixed tick since startup from which frames are recorded.
    pub from: u32,
    /// Fixed ticks since startup.
    ticks: u32,
    /// Whether the current frame ran a fixed tick.
    ticked: bool,
    /// Start of the current frame.
    frame_start: Option<Instant>,
    /// End of the main schedule of the current frame.
    main_end: Option<Instant>,
    /// Recorded frames as phase durations in seconds and whether a fixed tick ran.
    frames: Vec<([f32; PHASES], bool)>,
}

impl FrameStats {
    /// Creates a request that records frames from the given fixed tick on.
    pub fn new(from: u32) -> Self {
        Self {
            from,
            ticks: 0,
            ticked: false,
            frame_start: None,
            main_end: None,
            frames: Vec::new(),
        }
    }
}

/// Accumulates render pass diagnostics over the recorded frames.
#[derive(Resource, Default)]
struct PassStats {
    /// Newest measurement time already counted, by diagnostic path.
    counted: HashMap<String, Instant>,
    /// Summed CPU milliseconds, GPU milliseconds and span count by pass path.
    totals: BTreeMap<String, (f64, f64, u64)>,
    /// Recorded frames.
    frames: u64,
}

/// Registers the frame timestamp systems in the main and render worlds.
///
/// Does nothing unless [`FrameStats`] exists when the plugin builds.
/// Orders render phases before recording their boundary timestamps.
pub struct FrameStatsPlugin;

impl Plugin for FrameStatsPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<FrameStats>() {
            return;
        }
        app.add_plugins(RenderDiagnosticsPlugin)
            .init_resource::<PassStats>()
            .add_systems(FixedFirst, count_tick)
            .add_systems(First, start_frame)
            .add_systems(Last, (log_scene, record_passes, end_main));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            error!("Frame stats need the render app");
            return;
        };
        // The mutex timestamps need phase order that ECS access tracking cannot infer.
        render_app.configure_sets(
            Render,
            (
                RenderSystems::ExtractCommands,
                RenderSystems::PrepareAssets,
                RenderSystems::PrepareMeshes,
                RenderSystems::CreateViews,
                RenderSystems::Specialize,
                RenderSystems::PrepareViews,
                RenderSystems::Queue,
                RenderSystems::PhaseSort,
                RenderSystems::Prepare,
                RenderSystems::Render,
                RenderSystems::Cleanup,
                RenderSystems::PostCleanup,
            )
                .chain(),
        );
        render_app.add_systems(
            Render,
            (
                mark::<0>.in_set(RenderSystems::ExtractCommands),
                mark::<1>
                    .in_set(RenderSystems::PrepareViews)
                    .before(prepare_windows),
                mark::<2>
                    .in_set(RenderSystems::PrepareViews)
                    .after(prepare_windows),
                mark::<3>
                    .in_set(RenderSystems::Render)
                    .before(render_system),
                mark::<4>.in_set(RenderSystems::Render).after(render_system),
            ),
        );
    }
}

/// Adds the render pass measurements of the newest render frame and logs the totals on exit.
///
/// All spans of a render frame share one measurement time, so the newest time
/// of each path selects that frame's spans.
fn record_passes(
    stats: Res<FrameStats>,
    store: Res<DiagnosticsStore>,
    mut passes: ResMut<PassStats>,
    mut exits: MessageReader<AppExit>,
) {
    if stats.ticks >= stats.from {
        passes.frames += 1;
        for diagnostic in store.iter() {
            let path = diagnostic.path().as_str();
            let Some(pass) = path.strip_prefix("render/") else {
                continue;
            };
            let (pass, gpu) = if let Some(pass) = pass.strip_suffix("/elapsed_cpu") {
                (pass, false)
            } else if let Some(pass) = pass.strip_suffix("/elapsed_gpu") {
                (pass, true)
            } else {
                continue;
            };
            let Some(newest) = diagnostic.measurements().map(|m| m.time).max() else {
                continue;
            };
            if passes.counted.get(path) == Some(&newest) {
                continue;
            }
            let frame: Vec<f64> = diagnostic
                .measurements()
                .filter(|m| m.time == newest)
                .map(|m| m.value)
                .collect();
            passes.counted.insert(path.to_owned(), newest);
            let entry = passes.totals.entry(pass.to_owned()).or_default();
            if gpu {
                entry.1 += frame.iter().sum::<f64>();
            } else {
                entry.0 += frame.iter().sum::<f64>();
                entry.2 += frame.len() as u64;
            }
        }
    }
    if exits.read().count() == 0 || passes.frames == 0 {
        return;
    }
    let frames = passes.frames as f64;
    let mut rows: Vec<_> = mem::take(&mut passes.totals).into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.total_cmp(&a.1 .0));
    for (pass, (cpu, gpu, count)) in rows {
        info!(
            "Frame pass {pass}: {:.2} per frame, cpu {:.3} ms, gpu {:.3} ms",
            count as f64 / frames,
            cpu / frames,
            gpu / frames,
        );
    }
}

/// Logs the active cameras and the mesh entities of the scene on exit.
fn log_scene(
    mut exits: MessageReader<AppExit>,
    entities: Query<()>,
    cameras: Query<(&Camera, Option<&Name>, Option<&Msaa>)>,
    meshes_2d: Query<&ViewVisibility, With<Mesh2d>>,
    meshes_3d: Query<&ViewVisibility, With<Mesh3d>>,
) {
    if exits.read().count() == 0 {
        return;
    }
    let active: Vec<String> = cameras
        .iter()
        .filter(|(camera, _, _)| camera.is_active)
        .map(|(camera, name, msaa)| {
            format!(
                "{}#{}{}",
                name.map_or("unnamed", |name| name.as_str()),
                camera.order,
                if msaa.is_some_and(|msaa| *msaa != Msaa::Off) {
                    "+msaa"
                } else {
                    ""
                }
            )
        })
        .collect();
    info!(
        "Frame scene: {} entities, 2d meshes {} ({} visible), 3d meshes {} ({} visible), {} active cameras: {}",
        entities.iter().count(),
        meshes_2d.iter().count(),
        meshes_2d.iter().filter(|visibility| visibility.get()).count(),
        meshes_3d.iter().count(),
        meshes_3d.iter().filter(|visibility| visibility.get()).count(),
        active.len(),
        active.join(", "),
    );
}

/// Timestamps render phase boundary `INDEX` of the current frame.
fn mark<const INDEX: usize>() {
    if let Ok(mut marks) = RENDER_MARKS.lock() {
        if let Some(mark) = marks.get_mut(INDEX) {
            *mark = Some(Instant::now());
        }
    }
}

/// Counts fixed ticks and flags the frame that runs one.
fn count_tick(mut stats: ResMut<FrameStats>) {
    stats.ticks = stats.ticks.saturating_add(1);
    stats.ticked = true;
}

/// Closes the previous frame and records its phases once the start tick has passed.
fn start_frame(mut stats: ResMut<FrameStats>) {
    let now = Instant::now();
    let marks = match RENDER_MARKS.lock() {
        Ok(mut marks) => std::mem::take(&mut *marks),
        Err(_) => [None; 5],
    };
    let start = stats.frame_start.replace(now);
    let main_end = stats.main_end.take();
    let ticked = mem::take(&mut stats.ticked);
    if stats.ticks < stats.from {
        return;
    }
    // Frames without a full set of timestamps, such as the first one, are skipped.
    let (Some(start), Some(main_end), [Some(r0), Some(r1), Some(r2), Some(r3), Some(r4)]) =
        (start, main_end, marks)
    else {
        return;
    };
    let points = [start, main_end, r0, r1, r2, r3, r4, now];
    let mut phases = [0.0; PHASES];
    for (phase, pair) in phases.iter_mut().zip(points.windows(2)) {
        if let [from, to] = pair {
            *phase = to.saturating_duration_since(*from).as_secs_f32();
        }
    }
    stats.frames.push((phases, ticked));
}

/// Stores the end of the main schedule and logs the statistics on exit.
fn end_main(mut stats: ResMut<FrameStats>, mut exits: MessageReader<AppExit>) {
    stats.main_end = Some(Instant::now());
    if exits.read().count() == 0 {
        return;
    }
    // Taking the samples logs the statistics once even if exit repeats.
    let mut frames = mem::take(&mut stats.frames);
    if frames.is_empty() {
        return;
    }
    let total = |phases: &[f32; PHASES]| phases.iter().sum::<f32>();
    frames.sort_by(|a, b| total(&a.0).total_cmp(&total(&b.0)));
    let count = frames.len();
    let percentile = |fraction: f32| {
        let index = ((count - 1) as f32 * fraction).round() as usize;
        frames
            .get(index)
            .map_or(0.0, |(phases, _)| total(phases) * 1000.0)
    };
    let mean = frames.iter().map(|(phases, _)| total(phases)).sum::<f32>() / count as f32;
    let fixed = frames.iter().filter(|(_, ticked)| *ticked).count();
    info!(
        "Frame stats: {count} frames ({fixed} with fixed tick), mean {:.3} ms, p50 {:.3} ms, p95 {:.3} ms, p99 {:.3} ms, max {:.3} ms",
        mean * 1000.0,
        percentile(0.5),
        percentile(0.95),
        percentile(0.99),
        percentile(1.0),
    );
    let slow_start = count - count.div_ceil(20);
    for (label, slice) in [("all", &frames[..]), ("slowest 5%", &frames[slow_start..])] {
        let mut sums = [0.0; PHASES];
        for (phases, _) in slice {
            for (sum, phase) in sums.iter_mut().zip(phases) {
                *sum += phase;
            }
        }
        let parts: Vec<String> = PHASE_NAMES
            .iter()
            .zip(sums)
            .map(|(name, sum)| format!("{name} {:.3}", sum / slice.len() as f32 * 1000.0))
            .collect();
        // Acquisition and the tail wait on the GPU and the compositor, so the
        // remaining phases give the CPU work of the frame.
        let cpu = (sums.iter().sum::<f32>() - sums[3] - sums[6]) / slice.len() as f32 * 1000.0;
        info!(
            "Frame phases ({label}, ms): cpu {cpu:.3}, {}",
            parts.join(", ")
        );
    }
}
