//! Groups the magic definitions.
//!
//! Restoration definitions also serve item commands through dispatch aliases.

use crate::native::{native, world_float};
use lifestream_battle::authoring::schema::EffectScript;

use bevy::prelude::*;

mod barrier;
mod berserk;
mod bio;
mod bio4;
mod bioga;
mod biora;
mod blizzaga;
mod blizzara;
mod break_spell;
mod brizag2;
mod bubble;
mod comet;
mod confu;
mod death;
mod debarrier;
mod dejon;
mod demi;
mod demi2;
mod despell;
mod elemental;
mod esuna;
mod faiga3;
mod firaga;
mod flare;
mod freeze;
mod full_cure;
mod grav5;
mod haste;
mod life;
mod life2;
mod mini_toad;
mod quake;
mod quake2;
mod quake3;
mod restoration;
mod screen_grid;
mod shield;
mod silence;
mod sleep;
mod slow;
mod stop;
mod thundaga;
mod thundara;
mod tornado;
mod ultima;

/// Supplies the Remove parts that the card effect HEART2 also plays.
pub(crate) use dejon::{Dejon, DejonShape, DejonStyle};
/// Supplies the `QUEIK` mesh clip that the card effect CLUB1 also plays.
pub(crate) use quake::rock;
/// Supplies the scripts that other families play without a Magic selector.
pub(crate) use {
    death::DEATH_LIMIT,
    life::LIFE_ENEMY,
    life2::ANGEL_WHISPER,
    restoration::{ETHER, HI_POTION, PHOENIX_DOWN, TURBO_ETHER},
};

/// Returns the integer native step `(to - from) / divisor` between two Bevy world points, in Bevy world units.
///
/// Both points convert to native `(x, -y, -z) / 0.01` and round to whole native
/// units. Each axis divides with truncation toward zero, so `divisor` steps can
/// stop short of `to`. The step converts back to Bevy axes at the battle scale.
/// `divisor` must be positive.
fn native_step(from: Vec3, to: Vec3, divisor: i32) -> Vec3 {
    let delta = (native(to) - native(from)) / divisor.max(1);
    world_float(delta)
}

/// Resolves a Magic selector to its script.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x00 => &restoration::CURE,
        0x01 => &restoration::CURE2,
        0x02 => &restoration::CURE3,
        0x03 => &restoration::REGEN,
        0x04 => &restoration::POISONA,
        0x05 => &esuna::ESUNA,
        0x06 => &esuna::RESIST,
        0x07 => &life::LIFE,
        0x08 => &life2::LIFE2,
        0x09 => &mini_toad::MINI,
        0x0a => &mini_toad::TOAD,
        0x0b => &sleep::SLEEP,
        0x0c => &confu::CONFU,
        0x0d => &silence::SILENCE,
        0x0e => &berserk::BERSERK,
        0x0f => &barrier::BARRIER,
        0x10 => &barrier::MBARRIER,
        0x11 => &barrier::REFLECT,
        0x12 => &barrier::WALL,
        0x13 => &haste::HASTE,
        0x14 => &slow::SLOW,
        0x15 => &stop::STOP,
        0x16 => &debarrier::DEBARRIER,
        0x17 => &despell::DESPELL,
        0x18 => &death::DEATH,
        0x19 => &screen_grid::SCREEN_GRID,
        0x1a => &dejon::DEJON,
        0x1b => &elemental::FIRE,
        0x1c => &elemental::FIRA,
        0x1d => &firaga::FIRAGA,
        0x1e => &elemental::BLIZZARD,
        0x1f => &blizzara::BLIZZARA,
        0x20 => &blizzaga::BLIZZAGA,
        0x21 => &elemental::BOLT,
        0x22 => &thundara::THUNDARA,
        0x23 => &thundaga::THUNDAGA,
        0x24 => &quake::QUAKE,
        0x25 => &quake2::QUAKE2,
        0x26 => &quake3::QUAKE3,
        0x27 => &bio::BIO,
        0x28 => &biora::BIORA,
        0x29 => &bioga::BIOGA,
        0x2a => &demi::DEMI,
        0x2b => &demi2::DEMI2,
        0x2c => &demi2::DEMI3,
        0x2d => &comet::COMET,
        0x2e => &comet::COMET2,
        0x2f => &freeze::FREEZE,
        0x30 => &break_spell::BREAK,
        0x31 => &tornado::TORNADO,
        0x32 => &flare::FLARE,
        0x33 => &full_cure::FULL_CURE,
        0x34 => &ultima::ULTIMA,
        0x35 => &shield::SHIELD,
        _ => return None,
    })
}

/// Resolves a Magic selector to the tree that replaces its script when a cast binds more than one result row.
pub(crate) fn grouped_script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x1d => &faiga3::FAIGA3,
        0x20 => &brizag2::BRIZAG2,
        0x23 => &thundaga::THUNDER4,
        0x29 => &bio4::BIO4,
        0x2c => &grav5::GRAV5,
        _ => return None,
    })
}
