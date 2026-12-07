//! Defines item effects that no spell or enemy attack shares.
//!
//! Items reuse spell and enemy trees through dispatch aliases in
//! [`crate::find`]; this module holds the trees that only the Item
//! command starts.
//!
//! | Script | Item effect | Items |
//! | --- | --- | --- |
//! | [`ECHO_SCREEN`](crate::item::echo_screen::ECHO_SCREEN) | `0x0c` | Echo Screen |
//! | [`REMEDY`](crate::item::remedy::REMEDY) | `0x0f` | Remedy |
//! | [`SMOKE_BALL`](crate::item::smoke_ball::SMOKE_BALL) | `0x10` | Smoke Bomb |
//! | [`GRENADE`](crate::item::grenade::GRENADE) | `0x14` | Grenade |
//! | [`greens`] scripts | `0x3e..=0x45` | Sylkis, Reagan, Mimett, Curiel, Pahsana, Tantal, Krakka and Gysahl Greens |

mod echo_screen;
pub(crate) mod greens;
mod grenade;
mod remedy;
mod smoke_ball;

use crate::native::world;

use lifestream_battle::authoring::schema::EffectScript;

/// Resolves an Item selector to the script that this module defines.
pub(crate) fn script(selector: u8) -> Option<&'static EffectScript> {
    Some(match selector {
        0x0c => &echo_screen::ECHO_SCREEN,
        0x0f => &remedy::REMEDY,
        0x10 => &smoke_ball::SMOKE_BALL,
        0x14 => &grenade::GRENADE,
        0x3e => &greens::SYLKIS,
        0x3f => &greens::REAGAN,
        0x40 => &greens::MIMETT,
        0x41 => &greens::CURIEL,
        0x42 => &greens::PAHSANA,
        0x43 => &greens::TANTAL,
        0x44 => &greens::KRAKKA,
        0x45 => &greens::GYSAHL,
        _ => return None,
    })
}
