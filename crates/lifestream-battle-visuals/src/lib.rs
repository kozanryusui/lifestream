//! Declares indexed effect definitions grouped by family and their dispatch keys.
//!
//! Each script declares its assets and a behavior that starts operations from
//! Rust tick code. Definitions own timing, asset references and curves. The
//! `lifestream-battle` runtime owns model attachments, distribution draws and
//! animation sampling. Families group definitions by their primary command;
//! aliases from other command families resolve here.
//!
//! # Usage in lifestream
//!
//! Every app that runs battles adds [`BattleVisualsPlugin`] next to the battle
//! plugin. The plugin installs [`EffectDefinitions`], which indexed effect
//! dispatch reads. Definitions build against
//! [`lifestream_battle::authoring`] only.
//!
//! # Rotation conversion
//!
//! Native angles and rotation builders convert through
//! [`lifestream_battle::authoring::rotation`]. Each definition uses the builder
//! function of the routine it reproduces.
//!
//! # Formula notation
//!
//! Module docs write the original integer formulas. `sin(a)` and `cos(a)`
//! are the Q12 sine and cosine of an angle `a` in `0x1000` units per turn,
//! computed by the [`lifestream_fixed::Trig`] variant that the module uses.
//! `x * q >> 12` is the Q12 product that the code evaluates with
//! [`lifestream_fixed::Q12::mul`].
//!
//! # Recipient branches
//!
//! Most behaviors run a branch for each result recipient. A `SPACING`
//! constant sets the ticks between branch starts and a `BRANCH_TICKS`
//! constant sets the branch length; ticks are battle frames (15 per second).
//! These behaviors require at least one bound result recipient:
//! [`EffectContext::recipient_ages`] returns an error without one.
//!
//! [`EffectContext::recipient_ages`]: lifestream_battle::authoring::behavior::EffectContext::recipient_ages
//!
//! # Packed color
//!
//! Mesh draws mix their source colors toward the current packed color by
//! their control byte. Every battle frame sets the packed color to black
//! before the actor and effect workers run. A draw that sets no packed color
//! uses the last color that an earlier worker of the frame set, or black.
//! Control `128`, or inverse control `0`, keeps all source colors, so the
//! packed color has no effect. Module docs state which packed color their
//! meshes use.
//!
//! # Randomness
//!
//! Definitions draw random values from the effect's visual stream in a
//! different order than the original, so individual random values differ.
//! This is a randomness-details difference; module docs list only the
//! randomness differences that change more than the draw order.

mod enemy;
mod enemy_skill;
mod item;
mod limit;
mod magic;
mod native;
mod random;
mod selector;
mod summon;
mod throw;

use lifestream_battle::authoring::{
    schema::EffectScript, EffectDefinitions, EffectFamily, EffectKey,
};
use lifestream_fixed::Angle;

use bevy::prelude::*;

/// Installs the effect definitions for indexed effect dispatch.
///
/// Registers [`EffectDefinitions`] at startup. Apps that run battles add it
/// next to the battle plugin; without it every effect plays the placeholder.
pub struct BattleVisualsPlugin;

impl Plugin for BattleVisualsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(EffectDefinitions { find, find_grouped });
    }
}

/// Resolves command dispatch aliases to their script declarations.
pub(crate) fn find(key: &EffectKey) -> Option<&'static EffectScript> {
    match (&key.family, key.selector) {
        (EffectFamily::Coin, selector::coin::COIN) => Some(&throw::COIN),
        (EffectFamily::Throw, selector) => throw::script(selector),
        // Cross-family aliases resolve through the defining family's selector.
        (EffectFamily::Item, selector::item::INK) => enemy::script(selector::enemy::SUMI),
        (EffectFamily::Item, selector::item::VAMPIRE_FANG) => enemy::script(selector::enemy::KYUU),
        (EffectFamily::Item, selector::item::DAZERS) => enemy::script(selector::enemy::HARI),
        (EffectFamily::Limit, selector::limit::RAKU) => enemy::script(selector::enemy::RAKU),
        (EffectFamily::Item, selector::item::SOFT) => enemy::script(selector::enemy::KEMU1),
        (EffectFamily::Item, selector::item::GHOST_HAND) => enemy::script(selector::enemy::KYUU2),
        (EffectFamily::Limit, selector::limit::TURARA) => enemy::script(selector::enemy::TURARA),
        (EffectFamily::Item, selector::item::BIRD_WING) => enemy::script(selector::enemy::DAISENP),
        (EffectFamily::Item, selector::item::S_MINE) => enemy::script(selector::enemy::HAKUGEK2),
        (EffectFamily::Item, selector::item::HYPER) => enemy::script(selector::enemy::HAKAI),
        (EffectFamily::Item, selector::item::RIGHT_ARM) => enemy::script(selector::enemy::ZENBAKU),
        (EffectFamily::Item, selector::item::DRAGON_FANG) => {
            enemy::script(selector::enemy::S_BLESS)
        }
        (EffectFamily::Item, selector::item::EIGHT_INCH_CANNON) => {
            enemy::script(selector::enemy::NAPARM)
        }
        (EffectFamily::Item, selector::item::TRANQUILIZER) => {
            enemy::script(selector::enemy::HOST_RAIN)
        }
        (EffectFamily::Item, selector::item::SHRAPNEL) => enemy::script(selector::enemy::RENBAKU),
        (EffectFamily::Item, selector::item::HERO_DRINK) => {
            enemy_skill::script(selector::enemy_skill::BIG_GUARD)
        }
        (EffectFamily::Enemy, selector::enemy::RIGHT_BREATH) => {
            enemy_skill::script(selector::enemy_skill::FLAMETHROWER)
        }
        (EffectFamily::Item, selector::item::CAULDRON) => {
            enemy_skill::script(selector::enemy_skill::BAD_BREATH)
        }
        (EffectFamily::Item, selector::item::DRAGON_SCALES) => {
            enemy_skill::script(selector::enemy_skill::AQUALUNG)
        }
        (EffectFamily::Limit, selector::limit::LEVEL_FIVE_DEATH) => {
            enemy_skill::script(selector::enemy_skill::LEVEL_FIVE_DEATH)
        }
        (EffectFamily::EnemySkill, selector::enemy_skill::ANGEL_WHISPER) => {
            Some(&magic::ANGEL_WHISPER)
        }
        (EffectFamily::Limit, selector::limit::DEATH) => Some(&magic::DEATH_LIMIT),
        (EffectFamily::Item, selector::item::ETHER) => Some(&magic::ETHER),
        (EffectFamily::Item, selector::item::HI_POTION) => Some(&magic::HI_POTION),
        (EffectFamily::Enemy, selector::enemy::HEARTLESS_ANGEL) => Some(&magic::LIFE_ENEMY),
        (EffectFamily::Item, selector::item::PHOENIX_DOWN) => Some(&magic::PHOENIX_DOWN),
        (EffectFamily::Item, selector::item::TURBO_ETHER) => Some(&magic::TURBO_ETHER),
        (EffectFamily::Item, selector::item::FIRE_VEIL) => {
            magic::grouped_script(selector::magic::FIRAGA)
        }
        (EffectFamily::Item, selector::item::SWIFT_BOLT) => {
            magic::grouped_script(selector::magic::THUNDAGA)
        }
        (EffectFamily::Item, selector::item::M_TENTACLES) => {
            magic::grouped_script(selector::magic::BIOGA)
        }
        (EffectFamily::Item, selector::item::POTION) => magic::script(selector::magic::CURE),
        (EffectFamily::Item, selector::item::X_POTION) => magic::script(selector::magic::CURE2),
        (EffectFamily::Item, selector::item::ELIXIR | selector::item::MEGALIXIR)
        | (EffectFamily::Enemy, selector::enemy::BIZARRO_ENERGY) => {
            magic::script(selector::magic::CURE3)
        }
        (EffectFamily::Item, selector::item::ANTIDOTE) => magic::script(selector::magic::POISONA),
        (EffectFamily::Item, selector::item::EYE_DROP) => magic::script(selector::magic::ESUNA),
        (EffectFamily::Item, selector::item::VACCINE) => magic::script(selector::magic::RESIST),
        (EffectFamily::Item, selector::item::CORNUCOPIA | selector::item::SHRIVEL) => {
            magic::script(selector::magic::MINI)
        }
        (EffectFamily::Item, selector::item::MAIDENS_KISS | selector::item::IMPALER) => {
            magic::script(selector::magic::TOAD)
        }
        (EffectFamily::Item, selector::item::DREAM_POWDER) => magic::script(selector::magic::SLEEP),
        (EffectFamily::Item, selector::item::LOCO_WEED) => magic::script(selector::magic::CONFU),
        (EffectFamily::Item, selector::item::MUTE_MASK) => magic::script(selector::magic::SILENCE),
        (EffectFamily::Item, selector::item::WAR_GONG) => magic::script(selector::magic::BERSERK),
        (EffectFamily::Item, selector::item::LIGHT_CURTAIN) => {
            magic::script(selector::magic::BARRIER)
        }
        (EffectFamily::Item, selector::item::LUNAR_CURTAIN) => {
            magic::script(selector::magic::MBARRIER)
        }
        (EffectFamily::Item, selector::item::MIRROR) => magic::script(selector::magic::REFLECT),
        (EffectFamily::Item, selector::item::SPEED_DRINK) => magic::script(selector::magic::HASTE),
        (EffectFamily::Item, selector::item::SPIDER_WEB) => magic::script(selector::magic::SLOW),
        (EffectFamily::Item, selector::item::HOURGLASS) => magic::script(selector::magic::STOP),
        (EffectFamily::Item, selector::item::HOLY_TORCH) => magic::script(selector::magic::DESPELL),
        (EffectFamily::Item, selector::item::KISS_OF_DEATH) => {
            magic::script(selector::magic::DEATH)
        }
        (EffectFamily::Item, selector::item::MOLOTOV)
        | (
            EffectFamily::Enemy,
            selector::enemy::FIRE_1E | selector::enemy::FIRE_29 | selector::enemy::FIRE_2D,
        ) => magic::script(selector::magic::FIRE),
        (EffectFamily::Item, selector::item::FIRE_FANG) => magic::script(selector::magic::FIRA),
        (EffectFamily::Item, selector::item::ANTARCTIC_WIND) => {
            magic::script(selector::magic::BLIZZARA)
        }
        // Item 0x21 prepares the BRIZAG2 bundle but plays the ordinary Blizzaga start.
        (EffectFamily::Item, selector::item::ICE_CRYSTAL) => {
            magic::script(selector::magic::BLIZZAGA)
        }
        (EffectFamily::Item, selector::item::BOLT_PLUME)
        | (EffectFamily::Enemy, selector::enemy::THUNDERBOLT) => {
            magic::script(selector::magic::THUNDARA)
        }
        (EffectFamily::Enemy, selector::enemy::GRAND_PUNCH) => {
            magic::script(selector::magic::QUAKE)
        }
        (EffectFamily::Item, selector::item::EARTH_DRUM)
        | (EffectFamily::Enemy, selector::enemy::IRON_ATTACK) => {
            magic::script(selector::magic::QUAKE2)
        }
        (EffectFamily::Item, selector::item::EARTH_MALLET)
        | (EffectFamily::Enemy, selector::enemy::EARTHQUAKE) => {
            magic::script(selector::magic::QUAKE3)
        }
        (EffectFamily::Item, selector::item::DEADLY_WASTE) => magic::script(selector::magic::BIORA),
        (EffectFamily::Item, selector::item::GRAVIBALL) => magic::script(selector::magic::DEMI),
        (EffectFamily::Item, selector::item::TS_BOMB) => magic::script(selector::magic::DEMI2),
        // Toy Box variant 6 starts Comet2 with the same targets and acting actor.
        (EffectFamily::Item, selector::item::STARDUST)
        | (EffectFamily::Limit, selector::limit::COMET2) => magic::script(selector::magic::COMET2),
        (EffectFamily::Item, selector::item::VAGYRISK_CLAW) => {
            magic::script(selector::magic::BREAK)
        }
        (EffectFamily::Summon, selector) => summon::script(selector),
        (EffectFamily::EnemySkill, selector) => enemy_skill::script(selector),
        (EffectFamily::Enemy, selector) => enemy::script(selector),
        (EffectFamily::Magic, selector) => magic::script(selector),
        (EffectFamily::Item, selector) => item::script(selector),
        (EffectFamily::Limit, selector) => limit::script(selector),
        _ => None,
    }
}

/// Resolves the grouped tree that replaces a key's script when its cast binds more than one result row.
///
/// The grouped tree runs instead of the script from [`find`]; keys without a
/// grouped tree return `None` and play their ordinary tree for every cast.
pub(crate) fn find_grouped(key: &EffectKey) -> Option<&'static EffectScript> {
    match (&key.family, key.selector) {
        (EffectFamily::Magic, selector) => magic::grouped_script(selector),
        _ => None,
    }
}

/// Converts native Euler angles in units of `0x1000` per turn to Bevy sprite Euler radians.
///
/// The result feeds [`lifestream_battle::authoring::recipe::SpriteOrientation::Euler`], which composes `Ry * Rx * Rz`
/// around Bevy axes. Native Y and Z point opposite to Bevy Y and Z, so their
/// angles and angle rates change sign.
fn sprite_euler(angles: Vec3) -> Vec3 {
    Vec3::new(angles.x, -angles.y, -angles.z) * Angle::RADIANS_PER_UNIT
}

/// Builds the native direction basis of a native direction vector.
///
/// The columns are the horizontal X axis `(d.z, 0, -d.x)`, the Y axis `Z x X`
/// and the direction as Z, each normalized, in native axes. Effects that aim
/// along a source-to-target line use this basis, so the X axis stays
/// horizontal and the Y axis tilts with the height difference. Returns `None`
/// for a vertical or zero direction: the original's normalizer gives zero
/// columns there, which collapse the drawn geometry.
fn direction_basis(direction: Vec3) -> Option<Mat3> {
    let forward = direction.try_normalize()?;
    let right = Vec3::new(forward.z, 0.0, -forward.x).try_normalize()?;
    let up = forward.cross(right).try_normalize()?;
    Some(Mat3::from_cols(right, up, forward))
}
