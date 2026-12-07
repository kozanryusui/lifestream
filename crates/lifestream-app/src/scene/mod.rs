//! Scene state, the stack of suspended scenes and scene transition messages.
//!
//! [`SceneStack`] is a state that holds the scene owning the window, input
//! and gameplay, and the suspended scenes below it: a battle or a menu pushes,
//! returning pops. A suspended scene stops its gameplay. [`Scene`] is computed
//! from the stack and names the active scene. Only the scene director writes
//! the stack; scenes ask for transitions with [`SceneRequest`] and report their
//! load failures with [`SceneFailed`].
//!
//! The director writes the stack in [`Last`]. Bevy applies it in the next
//! state transition, before the fixed ticks of the next frame, so every system
//! of a frame sees the same stack and [`Scene`].

mod schedule;
mod suspension;

pub use schedule::run_scene_schedule;
pub use suspension::{SceneCamera, SceneCameraHold, SceneReentry, SceneTicks};

use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;

/// Names the scene that owns the window, input and gameplay.
///
/// It is computed from the active scene of the [`SceneStack`]. Systems read it
/// to decide whether their scene runs; a scene below it on the stack is
/// suspended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum Scene {
    /// Required resources load; no scene owns the window yet.
    #[default]
    Boot,
    /// Startup credit cards and logos that repeat until input opens the title choices.
    Attract,
    /// Title screen with New Game and Continue.
    Title,
    /// Field exploration and field scripts.
    Field,
    /// World map exploration and world scripts.
    World,
    /// Battle, pushed over the field or the world map.
    Battle,
    /// Party, shop, save and scripted menus, pushed over the field or the world map.
    Menu,
    /// Game over screen.
    GameOver,
    /// Minigame that replaces the field until it returns through [`FieldEntry`].
    Minigame(Minigame),
    /// Ending movies and credits; they replace the field and end at the title.
    Credits,
}

/// Names a minigame scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Minigame {
    /// Midgar highway chase and Gold Saucer G-Bike.
    Bike,
    /// Gold Saucer chocobo races and the Corel Prison escape race.
    ChocoboRace,
    /// Gold Saucer Speed Square shooting ride.
    SpeedSquare,
    /// Icicle Inn snowboard descent.
    SnowboardIcicle,
    /// Gold Saucer snowboard game.
    SnowboardGoldSaucer,
    /// Junon submarine chase and Gold Saucer submarine missions.
    Submarine,
    /// Fort Condor battles.
    FortCondor,
}

/// Holds the field that a minigame returns to.
///
/// The field inserts it before it requests [`Scene::Minigame`]. The minigame
/// reads it when it ends, writes a [`FieldEntry`] with this destination and
/// removes it.
#[derive(Resource, Debug, Clone)]
pub struct MinigameReturn {
    /// Field archive name in `ff7/data/field`, such as `blackbgb`.
    pub field: String,
    /// Player placement after the field init scripts.
    pub spawn: FieldSpawn,
}

impl MinigameReturn {
    /// Requests the return field and removes the stored destination.
    ///
    /// Minigame scenes call it once, when the run ends or when the assets do
    /// not load. The field load that the [`FieldEntry`] starts ends the
    /// minigame scene.
    pub fn send(&self, commands: &mut Commands, entries: &mut MessageWriter<FieldEntry>) {
        entries.write(FieldEntry {
            name: self.field.clone(),
            spawn: Some(self.spawn),
        });
        commands.remove_resource::<MinigameReturn>();
    }
}

/// Places the player-controlled field model after the field init scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldSpawn {
    /// X coordinate in field units.
    pub x: i16,
    /// Y coordinate in field units.
    pub y: i16,
    /// Walkmesh triangle id; Z is projected from X and Y on this triangle.
    pub walkmesh: u16,
    /// Facing direction in `0..=255` units per turn.
    pub direction: u8,
}

/// Holds the active scene and the suspended scenes below it, bottom first.
///
/// The scene director sets it in [`Last`]; it applies at the next state
/// transition. The director pushes the active scene when a battle or a menu
/// opens and pops it when that scene returns.
#[derive(States, Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SceneStack {
    /// Scene that owns the window.
    pub active: Scene,
    /// Suspended scenes in push order.
    pub suspended: Vec<Scene>,
}

impl ComputedStates for Scene {
    type SourceStates = SceneStack;

    // A stack change that keeps the value is no transition, so scene entities
    // and enter and exit systems stay untouched.
    const ALLOW_SAME_STATE_TRANSITIONS: bool = false;

    /// Returns the active scene of the stack.
    fn compute(stack: SceneStack) -> Option<Self> {
        Some(stack.active)
    }
}

/// Tells whether a scene on the [`SceneStack`] owns the window or waits below another scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SceneActivity {
    /// The scene is the active scene.
    Active,
    /// A battle or a menu is pushed over the scene; its gameplay stops.
    Suspended,
}

/// Exists while the title screen is on the [`SceneStack`].
///
/// The title's phase state is a sub-state of it, and title entities despawn
/// when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TitleScene;

impl ComputedStates for TitleScene {
    type SourceStates = SceneStack;

    // A stack change that keeps the value is no transition, so scene entities
    // and enter and exit systems stay untouched.
    const ALLOW_SAME_STATE_TRANSITIONS: bool = false;

    /// Returns the marker while the title is on the stack.
    fn compute(stack: SceneStack) -> Option<Self> {
        stack.activity(&Scene::Title).map(|_| Self)
    }
}

/// Exists while the field is on the [`SceneStack`], active or suspended.
///
/// The field's phase state is a sub-state of it, and field entities despawn
/// when it ends, also when the field leaves the stack while suspended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldScene;

impl ComputedStates for FieldScene {
    type SourceStates = SceneStack;

    // A stack change that keeps the value is no transition, so scene entities
    // and enter and exit systems stay untouched.
    const ALLOW_SAME_STATE_TRANSITIONS: bool = false;

    /// Returns the marker while the field is on the stack.
    fn compute(stack: SceneStack) -> Option<Self> {
        stack.activity(&Scene::Field).map(|_| Self)
    }
}

/// Exists while the world map is on the [`SceneStack`], active or suspended.
///
/// The world's phase state is a sub-state of it, and world entities despawn
/// when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WorldScene;

impl ComputedStates for WorldScene {
    type SourceStates = SceneStack;

    // A stack change that keeps the value is no transition, so scene entities
    // and enter and exit systems stay untouched.
    const ALLOW_SAME_STATE_TRANSITIONS: bool = false;

    /// Returns the marker while the world map is on the stack.
    fn compute(stack: SceneStack) -> Option<Self> {
        stack.activity(&Scene::World).map(|_| Self)
    }
}

/// Exists while a menu is on the [`SceneStack`].
///
/// The menu's phase state is a sub-state of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuScene;

impl ComputedStates for MenuScene {
    type SourceStates = SceneStack;

    // A stack change that keeps the value is no transition, so scene entities
    // and enter and exit systems stay untouched.
    const ALLOW_SAME_STATE_TRANSITIONS: bool = false;

    /// Returns the marker while a menu is on the stack.
    fn compute(stack: SceneStack) -> Option<Self> {
        stack.activity(&Scene::Menu).map(|_| Self)
    }
}

impl SceneStack {
    /// Returns the activity of `scene`, or `None` when it is not on the stack.
    pub fn activity(&self, scene: &Scene) -> Option<SceneActivity> {
        if self.active == *scene {
            Some(SceneActivity::Active)
        } else if self.suspended.contains(scene) {
            Some(SceneActivity::Suspended)
        } else {
            None
        }
    }

    /// Returns the scene whose state a save captures.
    ///
    /// Below a menu it is the suspended scene the menu was opened over, such
    /// as the field for the save menu. Otherwise it is the active scene.
    pub fn gameplay(&self) -> &Scene {
        match (&self.active, self.suspended.last()) {
            (Scene::Menu, Some(below)) => below,
            (active, _) => active,
        }
    }
}

/// Asks the scene director for a transition.
///
/// Scenes write it; the director applies it in [`Last`].
#[derive(Message, Debug, Clone)]
pub enum SceneRequest {
    /// Replaces the active scene and clears the stack.
    Goto(Scene),
    /// Suspends the active scene and starts the given scene over it.
    Push(Scene),
    /// Ends the active scene and resumes the scene below it.
    Pop,
}

/// Requests a field scene by field name from outside the field.
///
/// Scenes that start a field without depending on the field crate write it,
/// such as the title for a new game or a minigame that ends. The field loads
/// the named field without a transition effect and requests [`Scene::Field`]
/// when its load starts.
#[derive(Message, Debug, Clone)]
pub struct FieldEntry {
    /// Field archive name in `ff7/data/field`, such as `md1stin`.
    pub name: String,
    /// Player placement; `None` leaves the placement to the field init scripts.
    /// The placement applies only when the init scripts enable movement control.
    pub spawn: Option<FieldSpawn>,
}

/// Reports that a scene could not load.
///
/// The scene writes it when its load fails; the director returns to the
/// title screen.
#[derive(Message, Debug, Clone)]
pub struct SceneFailed(
    /// Scene that failed to load.
    pub Scene,
);

/// Orders the scene director in [`Last`].
///
/// Systems in [`Last`] that write [`SceneRequest`] run before this set, so the
/// director applies their requests in the same frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SceneDirectorSystems;

/// Registers [`SceneStack`], the states computed from it and the scene messages.
pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<SceneStack>()
            .add_computed_state::<Scene>()
            .add_computed_state::<TitleScene>()
            .add_computed_state::<FieldScene>()
            .add_computed_state::<WorldScene>()
            .add_computed_state::<MenuScene>()
            .add_message::<SceneRequest>()
            .add_message::<SceneFailed>()
            .add_message::<FieldEntry>()
            .init_resource::<SceneTicks>()
            .add_systems(FixedFirst, suspension::track_active_scene)
            .add_systems(FixedLast, suspension::count_scene_tick)
            .add_systems(
                PostUpdate,
                suspension::apply_scene_cameras.before(VisibilitySystems::CheckVisibility),
            )
            .add_systems(
                Last,
                suspension::apply_scene_cameras.after(SceneDirectorSystems),
            );
    }
}
