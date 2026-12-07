//! Advances the world fade and flash independently of field fade profiles.
//!
//! Late fixed updates publish overlay samples. Rendering consumes these samples
//! through the application's fullscreen material without advancing completion.

use crate::schedule::{WorldFixedUpdate, WorldPresent};
use crate::{
    lifecycle::WorldEnterSystems, session::WorldSimulation, vm::WorldRuntime, world_scene_active,
    WorldFrameSystems, WorldPhase, WorldSceneEntity,
};
use lifestream_render::layer::UiPlane;
use lifestream_ui::fade::{FadeOverlayBlendMode, FadeOverlayMaterial, FULL_REGION};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Registers fade timing, overlay creation, and presentation for world scenes.
pub(super) struct WorldFadePlugin;

/// Retains fade changes in script order until world fade accepts them.
pub(crate) enum FadeCommand {
    /// Changes opacity over subsequent 30 Hz ticks.
    Fade {
        /// Signed native fade rate in display-byte units per tick.
        rate: i32,
        /// Whether opacity approaches 255 instead of zero.
        toward_maximum: bool,
    },
    /// Displays the sound-associated white flash for two fixed samples.
    Flash,
}

impl Plugin for WorldFadePlugin {
    /// Registers state-scoped display and fixed fade systems.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Ready),
            spawn_scene.in_set(WorldEnterSystems::Display),
        )
        .add_systems(
            WorldFixedUpdate,
            apply_requests.in_set(WorldFrameSystems::VmActions),
        )
        .add_systems(
            WorldFixedUpdate,
            tick.in_set(WorldFrameSystems::Late)
                .run_if(in_state(WorldPhase::Ready)),
        )
        .add_systems(WorldPresent, present.run_if(world_scene_active));
    }
}

/// Creates the fade overlay after the accepted scene enters world gameplay.
fn spawn_scene(
    mut commands: Commands,
    mut runtime: ResMut<WorldRuntime>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FadeOverlayMaterial>>,
) {
    let mut fade = WorldFade::default();
    drain_requests(&mut runtime, &mut fade);
    fade.request(16, false);
    commands.insert_resource(fade);
    spawn(&mut commands, &mut meshes, &mut materials);
}

/// Applies script fade and flash requests before the late fade sample advances.
fn apply_requests(mut runtime: ResMut<WorldRuntime>, mut fade: ResMut<WorldFade>) {
    drain_requests(&mut runtime, &mut fade);
}

/// Consumes fade requests in script order.
fn drain_requests(runtime: &mut WorldRuntime, fade: &mut WorldFade) {
    for command in std::mem::take(&mut runtime.commands.fade) {
        match command {
            FadeCommand::Fade {
                rate,
                toward_maximum,
            } => fade.request(rate, toward_maximum),
            FadeCommand::Flash => fade.flash = 2,
        }
    }
}

/// Retains channel-zero intensity and flash duration for the accepted world scene.
/// The fade plugin creates it at scene entry; fixed phases advance it and rendering reads it.
#[derive(Resource)]
pub struct WorldFade {
    /// Current opacity in display-byte units, clamped to 0..=255.
    pub intensity: i32,
    /// Signed nonlinear rate in display-byte units per logical tick.
    pub rate: i64,
    /// Remaining visible flash samples, decremented only at nonzero intensity.
    pub flash: u8,
    /// Last fixed sample in normalized RGBA units consumed by rendering.
    pub color: Vec4,
}

impl Default for WorldFade {
    /// Starts covered for arrival; activation owns the initial fade-in request.
    fn default() -> Self {
        Self {
            intensity: 255,
            rate: 0,
            flash: 0,
            color: Vec4::new(0.0, 0.0, 0.0, 1.0),
        }
    }
}

impl WorldFade {
    /// Changes fade direction without resetting current intensity.
    pub fn request(&mut self, rate: i32, toward_maximum: bool) {
        self.rate = if toward_maximum && self.intensity < 255 {
            i64::from(rate)
        } else if !toward_maximum && self.intensity > 0 {
            -i64::from(rate)
        } else {
            0
        };
    }

    /// Advances intensity and publishes the sample used until the next logical tick.
    pub fn advance(&mut self) {
        let preceding = self.intensity;
        let step = (self.rate * (i64::from(self.intensity) + 0x80)) >> 8;
        self.intensity = (i64::from(self.intensity) + step).clamp(0, 255) as i32;
        if self.intensity == 0 || self.intensity == 255 {
            self.rate = 0;
        }
        self.color = if self.intensity == 0 {
            Vec4::ZERO
        } else if self.flash > 0 {
            self.flash -= 1;
            Vec3::splat(self.intensity as f32 / 255.0).extend(1.0)
        } else {
            Vec4::new(0.0, 0.0, 0.0, preceding as f32 / 255.0)
        };
    }
}

/// Associates a scene-owned overlay with its material until scene removal.
#[derive(Component)]
pub(super) struct WorldOverlay;

/// Creates an overlay below dialog windows using the registered fullscreen material.
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<FadeOverlayMaterial>,
) {
    let mesh = meshes.add(Rectangle::new(2.0, 2.0));
    let material = materials.add(FadeOverlayMaterial {
        color: Vec4::new(0.0, 0.0, 0.0, 1.0),
        region: FULL_REGION,
        blend_mode: FadeOverlayBlendMode::Alpha,
    });
    commands.spawn((
        WorldSceneEntity::new(),
        WorldOverlay,
        Mesh2d(mesh),
        MeshMaterial2d(material),
        Transform::from_xyz(0.0, 0.0, UiPlane::SCRIPT_FADE_Z),
        RenderLayers::layer(UiPlane::World.id()),
    ));
}

/// Advances the fade after scripts once per active world tick, including the
/// menu pause during the menu fades.
///
/// A suspended world holds its fade: a menu suspends the world when the fade
/// covers it and resumes it before the return fade.
pub(super) fn tick(simulation: Res<WorldSimulation>, mut fade: ResMut<WorldFade>) {
    if simulation.active && !simulation.suspended {
        fade.advance();
    }
}

/// Publishes the last fixed sample before render extraction without advancing flash lifetime.
pub(super) fn present(
    fade: Res<WorldFade>,
    overlays: Query<(&WorldOverlay, &MeshMaterial2d<FadeOverlayMaterial>)>,
    mut materials: ResMut<Assets<FadeOverlayMaterial>>,
) {
    for (_, handle) in &overlays {
        // Mutable asset access re-uploads the material, so an unchanged color skips it.
        if materials
            .get(&handle.0)
            .is_some_and(|material| material.color != fade.color)
        {
            if let Some(mut material) = materials.get_mut(&handle.0) {
                material.color = fade.color;
            }
        }
    }
}
