//! Groups the Enemy Skill definitions.
//!
//! Selectors are the kernel attack number minus `0x48`. Party casts and enemy
//! scene attacks `0x48..=0x5f` dispatch to the same definitions.

mod beta;
mod big_guard;
mod breath_cloud;
mod chocobuckle;
mod death_force;
mod death_sentence;
mod dragon_force;
mod flamethrower;
mod frog_song;
mod goblin_punch;
mod hatena;
mod laser;
mod level_five_death;
mod level_four_suicide;
mod magic_breath;
mod magic_hammer;
mod matra;
mod pandoras_box;
mod projectile;
mod roulette;
mod shadow_flare;
mod trine;
mod tube;
mod white_wind;

/// Supplies the cloud behavior that AYASII plays.
pub(crate) use breath_cloud::BadBreath;
/// Supplies the particle direction table and its rotation for Flare.
pub(crate) use shadow_flare::{direction, ROTATIONS};

/// Supplies the native Euler conversion to the Enemy Skill definitions.
use lifestream_battle::authoring::schema::EffectScript;

/// Resolves an Enemy Skill selector to its script.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x00 => &frog_song::FROG_SONG,
        0x01 => &level_four_suicide::LEVEL_FOUR_SUICIDE,
        0x02 => &magic_hammer::MAGIC_HAMMER,
        0x03 => &white_wind::WHITE_WIND,
        0x04 => &big_guard::BIG_GUARD,
        0x06 => &dragon_force::DRAGON_FORCE,
        0x07 => &death_force::DEATH_FORCE,
        0x08 => &flamethrower::FLAMETHROWER,
        0x09 => &laser::LASER,
        0x0a => &matra::MATRA_MAGIC,
        0x0b => &breath_cloud::BAD_BREATH,
        0x0c => &beta::BETA,
        0x0d => &breath_cloud::AQUALUNG,
        0x0e => &trine::TRINE,
        0x0f => &magic_breath::MAGIC_BREATH,
        0x10 => &hatena::HATENA,
        0x11 => &goblin_punch::GOBLIN_PUNCH,
        0x12 => &chocobuckle::CHOCOBUCKLE,
        0x13 => &level_five_death::LEVEL_FIVE_DEATH,
        0x14 => &death_sentence::DEATH_SENTENCE,
        0x15 => &roulette::ROULETTE,
        0x16 => &shadow_flare::SHADOW_FLARE,
        0x17 => &pandoras_box::PANDORAS_BOX,
        _ => return None,
    })
}
