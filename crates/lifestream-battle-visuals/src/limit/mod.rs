//! Groups the Limit attack definitions by character.

use lifestream_battle::authoring::recipe::{
    EffectAnchor, PointSelection, ScalarCurve, StageCoincident, StageFacing, StageFollow,
    StageHinge, StageOrigin, StagePhase, StageRecipe, StageSelection,
};
use lifestream_battle::authoring::schema::EffectScript;

use bevy::prelude::*;
use std::borrow::Cow;

pub(super) mod aerith;
pub(super) mod barret;
pub(super) mod cait_sith;
pub(super) mod cid;
pub(super) mod cloud;
pub(super) mod red_xiii;
pub(super) mod tifa;
pub(super) mod vincent;
pub(super) mod yuffie;

/// Returns `rotation` turned about world Y until its facing points along `direction`.
///
/// Actor facing is the rotated local +Z axis projected onto the ground plane, in
/// Bevy world axes. A vertical facing or direction returns `rotation` unchanged.
fn turn_toward(rotation: &Quat, direction: Vec3) -> Quat {
    let facing = (*rotation * Vec3::Z) * Vec3::new(1.0, 0.0, 1.0);
    let target = direction * Vec3::new(1.0, 0.0, 1.0);
    match (facing.try_normalize(), target.try_normalize()) {
        (Some(facing), Some(target)) => {
            let angle = facing.cross(target).y.atan2(facing.dot(target));
            Quat::from_rotation_y(angle) * *rotation
        }
        _ => *rotation,
    }
}

/// Returns a staging that moves the acting actor by `offset` and sets its world `rotation` for `ticks` frames.
///
/// `offset` is a horizontal displacement in Bevy world units. The hinge slides
/// along it. A zero offset returns no staging.
fn place_source(offset: Vec3, rotation: Quat, ticks: u16) -> Option<StageRecipe> {
    let distance = offset.length();
    let direction = offset.try_normalize()?;
    Some(StageRecipe {
        selection: StageSelection::Source,
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::source(PointSelection::Index(0)),
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            axis: Vec3::Y,
            slide_axis: direction,
            facing: StageFacing::Fixed(rotation),
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(vec![StagePhase {
            ticks,
            angle: ScalarCurve::ZERO,
            slide: ScalarCurve {
                start: distance,
                ..ScalarCurve::ZERO
            },
            ..StagePhase::HOLD
        }]),
    })
}

/// Resolves a Limit selector to the script that a character module defines.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x00 => &cloud::BRAVER,
        0x01 => &cloud::CROSS_SLASH,
        0x02 => &cloud::BLADE_BEAM,
        0x03 => &cloud::CLIMHAZZARD,
        0x04 => &cloud::METEORAIN,
        0x05 => &cloud::FINISHING_TOUCH,
        0x06 => &cloud::OMNISLASH,
        0x07 => &barret::BIG_SHOT,
        0x08 => &barret::GRENADE_BOMB,
        0x09 => &barret::MINDBLOW,
        0x0a => &barret::HAMMERBLOW,
        0x0b => &barret::SATELLITE_BEAM,
        0x0c => &barret::ANGERMAX,
        0x0d => &barret::CATASTROPHE,
        0x0e => &aerith::HEALING_WIND,
        0x0f => &aerith::SEAL_EVIL,
        0x10 => &aerith::BREATH_OF_THE_EARTH,
        0x11 => &aerith::FURY_BRAND,
        0x12 => &aerith::PLANET_PROTECTOR,
        0x13 => &aerith::PULSE_OF_LIFE,
        0x14 => &aerith::GREAT_GOSPEL,
        0x15 => &tifa::TIFA,
        0x1c => &cid::BOOST_JUMP,
        0x1d => &cid::DRAGON,
        0x1e => &cid::HYPER_JUMP,
        0x1f => &cid::DYNAMITE,
        0x20 => &cid::DRAGON_DIVE,
        0x21 => &cid::BIG_BRAWL,
        0x22 => &cid::HIGHWIND,
        0x23 => &red_xiii::SLED_FANG,
        0x24 => &red_xiii::HOWLING_MOON,
        0x25 => &red_xiii::BLOOD_FANG,
        0x26 => &red_xiii::STARDUST_RAY,
        0x27 => &red_xiii::LUNATIC_HIGH,
        0x28 => &red_xiii::EARTH_RAVE,
        0x29 => &red_xiii::COSMO_MEMORY,
        0x2a => &cait_sith::DICE,
        0x31 => &yuffie::GREASED_LIGHTNING,
        0x32 => &yuffie::CLEAR_TRANQUIL,
        0x33 => &yuffie::LANDSCAPER,
        0x34 => &yuffie::BLOODFEST,
        0x35 => &yuffie::GAUNTLET,
        0x36 => &yuffie::DOOM_OF_THE_LIVING,
        0x37 => &yuffie::ALL_CREATION,
        0x38 => &cait_sith::COMBINATION,
        0x39 => &cait_sith::MOG_DANCE,
        0x3a => &cait_sith::TOY_SOLDIER,
        0x3b => &cait_sith::LUCKY_GIRL,
        0x3f => &vincent::BEAST_FLARE,
        0x41 => &vincent::LIVEWIRE,
        0x43 => &vincent::NIGHTMARE,
        0x45 => &vincent::SATAN_SLAM,
        0x48 => &cait_sith::TOY_BOX_HATENA,
        0x49 => &cait_sith::TOY_BOX_HAMMER,
        0x4a => &cait_sith::TOY_BOX_DEBUC,
        0x4b => &cait_sith::TOY_BOX_HELLH,
        0x4d => &cloud::FINISHING_TOUCH_FOLLOW_UP,
        0x4e => &vincent::SATAN_SLAM_FINISH,
        0x4f => &cloud::BLADE_BEAM_FOLLOW_UP,
        _ => return None,
    })
}
