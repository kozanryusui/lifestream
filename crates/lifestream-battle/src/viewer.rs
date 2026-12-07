//! Requests development formations and handles viewer return input.
//!
//! Preparation finishes before lifecycle accepts ownership. Arena construction
//! registers the accepted scene. Escape requests return through lifecycle.

use super::{
    catalog::{self, BattleCatalog, FormationId, FormationMode},
    checks::EnemyStatParameters,
    entry::{self, EntryOptions},
    state::{
        BattleDuration, BattleRequest, BattleReturn, BattleSceneRoot, BattleSession,
        BattleViewerReady,
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::ItemCatalog;
use lifestream_app::scene::Scene;
use lifestream_app::vfs::VFS;

use bevy::prelude::*;
use lifestream_app::game::encounter::EncounterRules;
use log::{error, info};

/// Requests development formation loading after startup field preparation.
///
/// The executable inserts this resource. The viewer consumes it once; failed
/// preparation leaves source ownership unchanged.
#[derive(Resource)]
pub struct BattleViewer {
    /// Logical formation ID supplied by the command line.
    pub formation: u16,
    /// Optional lifetime in battle frames; absence waits for Escape.
    pub ticks: Option<u32>,
    /// Optional split model package displayed at the battle origin.
    pub model: Option<u16>,
    /// Selected weapon mesh index in the development model package, from zero through fifteen.
    pub weapon: Option<u8>,
    /// Whether occupied enemy formation slots are displayed.
    pub actors: bool,
    /// Whether the persistent active party joins the development formation.
    pub party: bool,
    /// Base motion slot selected for model inspection, in package slot units.
    pub motion: u16,
    /// Gameplay random seed retained independently of render timing.
    pub seed: u64,
}

/// Prepares the requested formation in Last before emitting its ownership request.
pub(super) fn prepare(
    mut commands: Commands,
    request: Option<Res<BattleViewer>>,
    session: Option<Res<BattleSession>>,
    ready: Res<BattleViewerReady>,
    vfs: Res<VFS>,
    battle: Res<BattleCatalog>,
    memory: Res<GameMemory>,
    catalog: Res<ItemCatalog>,
    mut requests: MessageWriter<BattleRequest>,
) {
    let Some(request) = request else {
        return;
    };
    if session.is_some() || !ready.ready {
        return;
    }
    commands.remove_resource::<BattleViewer>();
    let id = FormationId {
        value: request.formation,
    };
    let options = EntryOptions {
        party: request.party,
        actors: request.actors,
        model: request.model,
        weapon: request.weapon,
        motion: request.motion,
        seed: request.seed,
    };
    let prepared = catalog::formation_view(
        &vfs,
        &battle,
        &id,
        &FormationMode::Ordinary,
        false,
        &EnemyStatParameters::default(),
    )
    .and_then(|view| {
        entry::prepare(
            &vfs,
            &battle,
            &memory,
            &catalog,
            &id,
            view,
            &options,
            EncounterRules::default(),
        )
    });
    match prepared {
        Ok(prepared) => {
            commands.insert_resource(prepared);
            info!("Prepared battle viewer formation {}", id.value);
            requests.write(BattleRequest {
                source: Scene::Field,
                duration: match request.ticks {
                    Some(ticks) => BattleDuration::Ticks { remaining: ticks },
                    None => BattleDuration::UntilExit,
                },
            });
        }
        Err(error) => error!(
            "Battle viewer formation {} preparation failed: {error:#}",
            id.value
        ),
    }
}

/// Requests viewer return in Update when Escape is pressed during an active scene.
pub(super) fn exit(
    keys: Res<ButtonInput<KeyCode>>,
    roots: Query<Entity, With<BattleSceneRoot>>,
    session: Option<Res<BattleSession>>,
    mut returns: MessageWriter<BattleReturn>,
) {
    if !keys.just_pressed(KeyCode::Escape) || roots.is_empty() {
        return;
    }
    if let Some(session) = session {
        returns.write(BattleReturn {
            session: session.id,
        });
    }
}
