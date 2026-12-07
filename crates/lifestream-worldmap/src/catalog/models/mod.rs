//! Catalogs logical world models and their skeletons, scales, and animation clips.
//!
//! Every resolved model is available in each world family. The alternate
//! Highwind appearance is selected when the scene starts.

use crate::model::WorldModel;

use lifestream_formats::world::model_registry::{self as resources, ModelResource};

/// Pairs every renderable model identity with its boot resource definition.
pub(crate) const RESOLVED_MODELS: &[(WorldModel, &ModelResource)] = &[
    (WorldModel::Cloud, &resources::CLOUD),
    (WorldModel::Tifa, &resources::TIFA),
    (WorldModel::Cid, &resources::CID),
    (WorldModel::Highwind, &resources::HIGHWIND),
    (WorldModel::AlternateHighwind, &resources::HIGHWIND02),
    (WorldModel::Chocobo, &resources::CHOKO),
    (WorldModel::TinyBronco, &resources::TYBRCO),
    (WorldModel::Buggy, &resources::BUGGY),
    (WorldModel::JunonCannon, &resources::CANON),
    (WorldModel::Warship, &resources::WARSHIP),
    (WorldModel::Tail, &resources::TAIL),
    (WorldModel::DiamondWeapon, &resources::DIAWEAPON),
    (WorldModel::UltimaWeapon, &resources::ULTIMA),
    (WorldModel::FortCondor, &resources::CONDOR),
    (WorldModel::Submarine, &resources::SBMRN),
    (WorldModel::GoldSaucer, &resources::GOLDSAUCER),
    (WorldModel::Rocket, &resources::ROCKET),
    (WorldModel::RocketBase, &resources::ROCKETBASE),
    (WorldModel::Gelnika, &resources::GERNIKA),
    (WorldModel::UnderwaterReactor, &resources::UNDERSEEMK),
    (WorldModel::RiddenChocobo, &resources::CHOKO),
    (WorldModel::MidgarCannon, &resources::MIDGULCANON),
    (WorldModel::SnowPoleA, &resources::SNOWPOLE),
    (WorldModel::SnowPoleB, &resources::SNOWPOLE),
    (WorldModel::SnowPoleC, &resources::SNOWPOLE),
    (WorldModel::Barrier, &resources::BARRIER),
    (WorldModel::Rock, &resources::ROCK),
    (WorldModel::CoralKey, &resources::CORALKEY),
    (WorldModel::UnderwaterObject, &resources::SEEOBJECT),
    (WorldModel::SubmarineVariant, &resources::SBMRN2),
    (WorldModel::RubyWeapon, &resources::RUBY),
    (WorldModel::EmeraldWeapon, &resources::EMERALD),
];
