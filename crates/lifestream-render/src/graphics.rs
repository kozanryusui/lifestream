//! Applies the graphics preferences to the primary window and the window cameras.
//!
//! [`Preferences`] owns the settings; the Options menu edits them. This module
//! reads them and writes Bevy state:
//!
//! | Setting | Consumer | Timing |
//! | --- | --- | --- |
//! | Display mode, resolution and cursor visibility | [`Window`] and [`CursorOptions`] of the primary window | [`Last`], when the values differ from the last applied values |
//! | Aspect ratio | `GameArea` of `lifestream-ui` and the window camera viewports | [`PostUpdate`], every frame |
//! | Anti-aliasing | [`Msaa`] of every [`DisplayCompositing`] camera | [`CameraFinalize`], for changed preferences and new cameras |
//! | Frame rate | Wait of the main thread before the time update | [`First`], every frame while [`FrameRate::Original`] is selected |
//!
//! [`SupportedAntiAliasing`] lists the multisample counts that the GPU can
//! render. Unsupported selections fall back to 4x samples, which every GPU
//! supports. The cameras that share the window texture always get the same
//! count, because one system writes all of them in the same frame.

use crate::camera_passes::CameraFinalize;
use crate::layer::DisplayCompositing;
use lifestream_app::game::BattleFramePhase;
use lifestream_app::preferences::{
    AntiAliasing, AspectRatio, DisplayMode, FrameRate, GraphicsPreferences, Preferences, Resolution,
};
use lifestream_app::scene::Scene;

use bevy::{
    platform::time::Instant,
    prelude::*,
    render::{
        render_resource::TextureFormat,
        renderer::{RenderAdapter, RenderDevice},
        settings::WgpuFeatures,
    },
    time::{TimeSystems, TimeUpdateStrategy},
    window::{CursorOptions, MonitorSelection, PrimaryWindow, WindowMode},
};
use lifestream_types::FRAME;
use log::info;
use std::{hint, thread, time::Duration};

/// Texture formats that multisampled window cameras render into.
///
/// The window texture uses an 8-bit color format and 3D cameras add a depth
/// texture, so a sample count must be supported for each of them.
const MULTISAMPLED_FORMATS: [TextureFormat; 5] = [
    TextureFormat::Rgba8Unorm,
    TextureFormat::Rgba8UnormSrgb,
    TextureFormat::Bgra8Unorm,
    TextureFormat::Bgra8UnormSrgb,
    TextureFormat::Depth32Float,
];

/// Span before a frame deadline that the frame limit spins instead of sleeping.
///
/// A thread sleep can wake up to about a millisecond late, which would move
/// the drawn frame past the next fixed tick.
const SPIN: Duration = Duration::from_millis(1);

/// Lists the anti-aliasing levels that the GPU can render, in ascending sample count.
///
/// [`GraphicsPlugin`] inserts it at startup from the render adapter. It stays
/// constant until process exit. The Options menu offers only these levels.
#[derive(Resource, Debug, Clone)]
pub struct SupportedAntiAliasing {
    /// Supported levels; always contains [`AntiAliasing::Off`] and [`AntiAliasing::X4`].
    pub levels: Vec<AntiAliasing>,
}

impl SupportedAntiAliasing {
    /// Returns `wanted` when the GPU supports it, otherwise [`AntiAliasing::X4`].
    pub fn resolve(&self, wanted: &AntiAliasing) -> AntiAliasing {
        if self.levels.contains(wanted) {
            *wanted
        } else {
            AntiAliasing::X4
        }
    }
}

/// Keeps the window size from the command line until the display settings change.
///
/// The executable inserts it when the player passes a window size. While it
/// exists, the window keeps the size as created and the game area covers the
/// whole window. [`GraphicsPlugin`] removes it when Options changes the
/// display mode, aspect ratio or resolution.
#[derive(Resource, Debug)]
pub struct FixedStartupWindow;

/// Registers the graphics preference consumers.
///
/// Inserts [`SupportedAntiAliasing`] in [`Startup`], limits the frame rate in
/// [`First`], applies the window settings in [`Last`] and the camera
/// multisampling in [`CameraFinalize`]. These systems run only while
/// [`Preferences`] exists. Requires
/// [`CameraPassPlugin`](crate::camera_passes::CameraPassPlugin), which creates
/// [`CameraFinalize`].
pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    /// Adds the detection and apply systems.
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, detect_anti_aliasing)
            .add_systems(
                First,
                limit_frame_rate
                    .before(TimeSystems)
                    .run_if(resource_exists::<Preferences>),
            )
            .add_systems(Last, apply_window.run_if(resource_exists::<Preferences>))
            .add_systems(
                CameraFinalize,
                apply_anti_aliasing
                    .run_if(resource_exists::<Preferences>)
                    .run_if(resource_exists::<SupportedAntiAliasing>),
            );
    }
}

/// Inserts the anti-aliasing levels that the render adapter supports for every window format.
fn detect_anti_aliasing(
    mut commands: Commands,
    adapter: Option<Res<RenderAdapter>>,
    device: Option<Res<RenderDevice>>,
) {
    // Without adapter-specific format features, wgpu allows only the counts
    // that it guarantees for every renderable format: 1 and 4.
    let specific = device.is_some_and(|device| {
        device
            .features()
            .contains(WgpuFeatures::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES)
    });
    let levels: Vec<AntiAliasing> = AntiAliasing::ALL
        .into_iter()
        .filter(|level| {
            let samples = level.samples();
            if samples == 1 || samples == 4 {
                return true;
            }
            let Some(adapter) = &adapter else {
                return false;
            };
            specific
                && MULTISAMPLED_FORMATS.iter().all(|format| {
                    adapter
                        .get_texture_format_features(*format)
                        .flags
                        .sample_count_supported(samples)
                })
        })
        .collect();
    info!("Supported anti-aliasing levels: {levels:?}");
    commands.insert_resource(SupportedAntiAliasing { levels });
}

/// Waits at the start of a frame until the next drawn frame is due under [`FrameRate::Original`].
///
/// Runs in [`First`] before [`TimeSystems`]. The clocks still hold the values
/// of the previous frame, and the time update after the wait gives the fixed
/// ticks of the new frame. A drawn frame is due when the fixed clock reaches
/// the tick that starts it:
///
/// - In [`Scene::Battle`] before the result screen, every tick that runs a 15 Hz battle frame, read from [`BattleFramePhase`].
/// - On the battle result screen and in other scenes, every tick that lies 1/30 second after the previous drawn frame.
///   Scenes with a 30 Hz fixed clock draw on every tick.
///
/// The deadline follows the fixed clock instead of the previous wake-up, so
/// each drawn frame shows the same number of logic steps and the limit does
/// not drift against the game logic. A frame that is already late does not wait.
///
/// While the limit is on, the system sets [`TimeUpdateStrategy::ManualInstant`]
/// to the end of the wait. The automatic strategy takes the instant at which
/// the render world finished the previous frame, which lies before the wait,
/// so the fixed ticks of the wait would run one frame late. With
/// [`FrameRate::Unlimited`] it restores [`TimeUpdateStrategy::Automatic`].
fn limit_frame_rate(
    preferences: Res<Preferences>,
    scene: Option<Res<State<Scene>>>,
    battle: Option<Res<BattleFramePhase>>,
    real: Res<Time<Real>>,
    fixed: Res<Time<Fixed>>,
    mut strategy: ResMut<TimeUpdateStrategy>,
) {
    if preferences.graphics.frame_rate != FrameRate::Original {
        if !matches!(*strategy, TimeUpdateStrategy::Automatic) {
            *strategy = TimeUpdateStrategy::Automatic;
        }
        return;
    }
    let step = fixed.timestep();
    let Some(last_update) = real.last_update().filter(|_| !step.is_zero()) else {
        // The manual instant of an earlier frame would stop the clocks.
        *strategy = TimeUpdateStrategy::ManualInstant(Instant::now());
        return;
    };
    let in_battle = scene.is_some_and(|scene| *scene.get() == Scene::Battle);
    let ticks = match battle {
        Some(phase) if in_battle && !phase.result_screen && phase.ticks_per_frame > 0 => phase
            .ticks_per_frame
            .saturating_sub(phase.ticks_since_frame)
            .max(1),
        // Rounding keeps a 60 Hz minigame clock at two ticks per drawn frame,
        // although FRAME is not an exact multiple of its step.
        _ => (FRAME.as_secs_f64() / step.as_secs_f64()).round().max(1.0) as u8,
    };
    // The overstep is the part of the next tick that already passed at the
    // previous time update.
    let wait = (step * u32::from(ticks)).saturating_sub(fixed.overstep());
    let deadline = last_update + wait;
    if let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        thread::sleep(remaining.saturating_sub(SPIN));
    }
    let mut now = Instant::now();
    while now < deadline {
        hint::spin_loop();
        now = Instant::now();
    }
    *strategy = TimeUpdateStrategy::ManualInstant(now);
}

/// Applies the display mode and resolution to the primary window when they change.
///
/// Borderless mode hides the mouse cursor while it is over the window.
/// The first run applies the loaded preferences unless [`FixedStartupWindow`]
/// exists. Later runs apply only values that differ from the last applied
/// values and remove [`FixedStartupWindow`], so the anti-aliasing setting
/// keeps the window as it is.
fn apply_window(
    mut commands: Commands,
    preferences: Res<Preferences>,
    fixed: Option<Res<FixedStartupWindow>>,
    mut applied: Local<Option<(DisplayMode, AspectRatio, Resolution)>>,
    mut windows: Query<(&mut Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    if !preferences.is_changed() {
        return;
    }
    let graphics: &GraphicsPreferences = &preferences.graphics;
    let current = (graphics.display, graphics.aspect_ratio, graphics.resolution);
    let first = applied.is_none();
    if applied.as_ref() == Some(&current) {
        return;
    }
    *applied = Some(current);
    if fixed.is_some() {
        if first {
            return;
        }
        commands.remove_resource::<FixedStartupWindow>();
    }
    // The window manager can still choose another size, for example when it tiles windows.
    info!(
        "Requesting {:?} display at {:?} physical pixels",
        graphics.display, graphics.resolution
    );
    for (mut window, mut cursor) in &mut windows {
        // The game has no pointer input, so borderless mode hides the cursor over the window.
        cursor.visible = graphics.display == DisplayMode::Windowed;
        match graphics.display {
            DisplayMode::Windowed => {
                window.mode = WindowMode::Windowed;
                window
                    .resolution
                    .set_physical_resolution(graphics.resolution.width, graphics.resolution.height);
            }
            DisplayMode::Borderless => {
                window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
            }
        }
    }
}

/// Sets the multisample count of the window cameras after every frame system ran.
///
/// Runs in [`CameraFinalize`], after the systems of [`Last`] spawned their
/// cameras, so new cameras render their first frame with the selected count.
/// A preference change updates every camera; otherwise only new cameras change.
fn apply_anti_aliasing(
    preferences: Res<Preferences>,
    supported: Res<SupportedAntiAliasing>,
    mut cameras: Query<(Ref<DisplayCompositing>, &mut Msaa)>,
) {
    let changed = preferences.is_changed();
    let level = supported.resolve(&preferences.graphics.anti_aliasing);
    let msaa = Msaa::from_samples(level.samples());
    for (marker, mut current) in &mut cameras {
        if (changed || marker.is_added()) && *current != msaa {
            *current = msaa;
        }
    }
}
