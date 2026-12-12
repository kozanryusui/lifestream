//! Persistent game memory, world arrivals, entrance shuffles and battle requests live here.
//!
//! Required-resource loading constructs memory and menu definitions from the
//! same kernel input. Fields, menus, and saves borrow this state throughout the
//! application lifetime. [`lifestream_state::rules`] owns catalog-aware memory transactions.

pub mod cloud_loadout;
pub mod encounter;
pub mod entrance;
pub mod scene;

mod random;
mod startup;

/// Supplies the random generator seeded at boot.
pub use random::GameRandom;
/// Supplies the startup disc selection used by memory loading.
pub use startup::StartupDiscOverride;

use crate::language::{log_reload_failure, LanguageReload};
use crate::resource::{build_item_catalog, GrowthCatalog, ItemCatalog, KernelText};
use crate::state::{AppLoadSystems, AppState};
use crate::vfs::VFS;
use lifestream_localization::Localization;

use bevy::prelude::*;
use lifestream_formats::{Kernel1, Kernel2, Scene};
use lifestream_state::{catalog, CloudLoadoutSnapshot, FF7Memory};
use lifestream_types::FRAME;
use log::info;

/// Owns persistent memory consumed by fields, menus, and saves.
///
/// Required-resource loading initializes the value before startup saves apply.
/// Field changes preserve it; menu transactions update the same character records.
#[derive(Resource, Clone)]
pub struct GameMemory {
    /// Authoritative game state initialized from kernel records and save payloads.
    pub memory: FF7Memory,
    /// Kernel-initialized template with startup disc overrides, retained for New Game.
    pub initial_memory: FF7Memory,
    /// Pending demonstration capture, retained until restore or memory replacement.
    cloud_loadout: Option<CloudLoadoutSnapshot>,
    /// Count of [`Self::replace_memory`] calls since the start, wrapping.
    ///
    /// Caches of save data compare it to see that a load or a new game
    /// replaced [`Self::memory`]. The value is not saved.
    pub replacements: u32,
}

impl GameMemory {
    /// Starts persistent memory with its initial template and no pending loadout.
    pub fn new(memory: FF7Memory) -> Self {
        Self {
            initial_memory: memory.clone(),
            memory,
            cloud_loadout: None,
            replacements: 0,
        }
    }

    /// Installs new-game or loaded memory, discards pending demonstration state
    /// and counts the replacement in [`Self::replacements`].
    pub fn replace_memory(&mut self, memory: FF7Memory) {
        self.memory = memory;
        self.cloud_loadout = None;
        self.replacements = self.replacements.wrapping_add(1);
    }
}

/// Holds the party AI arena of the kernel until the battle catalog compiles it.
///
/// Game-data loading inserts it during [`AppLoadSystems::RequiredResources`].
/// The battle crate consumes and removes it during
/// [`AppLoadSystems::DerivedResources`].
#[derive(Resource)]
pub struct PartyAiArena {
    /// Party AI arena bytes with twelve root groups and their script data.
    pub bytes: [u8; 2048],
}

/// Stops the play clock and the countdown while the battle is paused.
///
/// The battle crate writes it each frame from its explicit pause; it is false
/// outside battles. Play-time advancement and the countdown tick read it, as
/// the original timer callback skips both while the battle pause flag is set.
#[derive(Resource, Default, Debug)]
pub struct GameClockHold {
    /// Whether the player paused the battle.
    pub battle_paused: bool,
}

/// Publishes the position of the latest fixed tick in the 15 Hz battle frame.
///
/// The battle plugin initializes it, and the battle clock writes it on every
/// fixed tick of a battle session. The
/// frame-rate limit reads it while [`Scene::Battle`](crate::scene::Scene::Battle)
/// is active, so drawn frames follow the battle frames until the result
/// screen opens. Outside battles the
/// value is stale and has no meaning.
#[derive(Resource, Default, Debug)]
pub struct BattleFramePhase {
    /// Fixed ticks since the latest battle frame; 0 on the tick that ran the battle frame.
    pub ticks_since_frame: u8,
    /// Fixed ticks per battle frame: 30 Hz / 15 Hz = 2.
    pub ticks_per_frame: u8,
    /// Whether the battle result screen is open; the frame-rate limit then draws at 30 Hz.
    pub result_screen: bool,
}

/// Registers the 30 Hz simulation clock, the boot-seeded [`GameRandom`], game-data loading and play-clock advancement.
pub struct GamePlugin;

impl Plugin for GamePlugin {
    /// Installs [`Time<Fixed>`] with a [`FRAME`] step and initializes memory before startup loading.
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_duration(FRAME))
            .init_resource::<Localization>()
            .init_resource::<GameClockHold>()
            .init_resource::<GameRandom>()
            .add_systems(
                OnEnter(AppState::LoadRequiredResources),
                load_game_data.in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(
                LanguageReload,
                reload_game_data
                    .pipe(log_reload_failure)
                    .in_set(AppLoadSystems::RequiredResources),
            )
            .add_systems(Update, tick_play_time.run_if(in_state(AppState::Running)));
    }
}

/// Initializes memory and catalog together before startup save application.
fn load_game_data(
    mut commands: Commands,
    vfs: Res<VFS>,
    startup_disc: Option<Res<StartupDiscOverride>>,
    localization: Res<Localization>,
) -> Result {
    let memory = load_kernel_data(&mut commands, &vfs, startup_disc.as_deref(), &localization)?;
    commands.insert_resource(GameMemory::new(memory));
    Ok(())
}

/// Replaces the language-dependent kernel data in [`LanguageReload`].
///
/// The template that New Game and Continue clone takes the character names of the
/// new language. Live memory keeps its state, except that names and the location
/// reset through [`save::localize_loaded_save`] when the text encoding changes.
fn reload_game_data(
    mut commands: Commands,
    vfs: Res<VFS>,
    startup_disc: Option<Res<StartupDiscOverride>>,
    localization: Res<Localization>,
    mut game: ResMut<GameMemory>,
) -> Result {
    game.initial_memory =
        load_kernel_data(&mut commands, &vfs, startup_disc.as_deref(), &localization)?;
    let game = &mut *game;
    if save::localize_loaded_save(&mut game.memory, &game.initial_memory, &localization) {
        info!("Reset the names of live memory for another text encoding");
    }
    Ok(())
}

/// Inserts the catalogs and kernel text of the selected language and returns the initial memory.
fn load_kernel_data(
    commands: &mut Commands,
    vfs: &VFS,
    startup_disc: Option<&StartupDiscOverride>,
    localization: &Localization,
) -> Result<FF7Memory> {
    let kernel = vfs.get_parsed::<Kernel1>("ff7/data/lang/kernel/kernel.bin")?;
    let text = vfs.get_parsed::<Kernel2>("ff7/data/lang/kernel/kernel2.bin")?;
    let mut memory = FF7Memory::from_kernel(&kernel);
    if let Some(startup_disc) = startup_disc {
        memory.set_disk(startup_disc.disc);
    }
    commands.insert_resource(KernelText(catalog::KernelText::new(&text)));
    commands.insert_resource(GrowthCatalog(catalog::GrowthCatalog::new(&kernel)?));
    commands.insert_resource(PartyAiArena {
        bytes: kernel.character_ai_data,
    });
    let scene: Scene = vfs.get_parsed("ff7/data/lang/battle/scene.bin")?;
    let item_catalog =
        build_item_catalog(kernel, text, &localization.game.item.name_ranks, &scene)?;
    commands.insert_resource(ItemCatalog(item_catalog));
    Ok(memory)
}

/// Advances persistent play time by the real frame time while the application runs.
///
/// The clock stands still while [`GameClockHold`] is set. Runs each [`Update`], so
/// menus see the fraction that drives the blinking colon.
fn tick_play_time(time: Res<Time<Real>>, hold: Res<GameClockHold>, mut memory: ResMut<GameMemory>) {
    if hold.battle_paused {
        return;
    }
    // The fraction counts 1/0x10000 second.
    let units = (time.delta_secs_f64() * 65536.0).round() as u32;
    memory.memory.advance_play_time(units);
}

pub mod save;
