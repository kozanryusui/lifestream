//! Defines HAKUGEK1, twin launch blasts at the acting enemy and two ground impacts beside each recipient.
//!
//! Big Bomber plays [`HAKUGEK1`](crate::enemy::hakugek1::HAKUGEK1) (enemy effect `0x58`). It runs
//! the [`HAKUGEK2`](super::HAKUGEK2) timeline with its own meshes and textures and these changes:
//!
//! - Two `DOKKAN` blasts start at the acting enemy's attachment selectors 11
//!   and 12.
//! - Two impact centers replace the single one. They sit on a native X/Z
//!   circle of radius 800 around the recipient point at angles `0x200` and
//!   `0xa00`: center `(x + (cos * 800 >> 12), 0, z + (sin * 800 >> 12))`.
//!   Each center starts 24 fragments, the four ground meshes and five `IMP`
//!   sheets.
//! - The meshes mix toward black, which the original requests explicitly
//!   before each impact draw.

use super::hakugek2::{
    mesh, sprite, Hakugek, BALL, BALL_PALETTE, DOKKAN, DOKKAN_PALETTE, KAKERA, KAKERA_PALETTE,
};

use lifestream_battle::authoring::schema::{EffectScript, EffectScriptEntry};

/// Defines the VFS path of the fragment texture.
const FRAGMENT_TEXTURE: &str = "ff7/data/battle/special/hakugek1/geki01.tex";

/// Declares HAKUGEK1's meshes, sprite banks and its dispatch entry.
pub(crate) static HAKUGEK1: EffectScript = EffectScript {
    name: "hakugek1",
    assets: &[
        mesh(0, "ff7/data/battle/special/hakugek1/bom.rsd", false),
        mesh(1, "ff7/data/battle/special/hakugek1/cover.rsd", false),
        mesh(2, "ff7/data/battle/special/hakugek1/wakka.rsd", false),
        mesh(3, "ff7/data/battle/special/hakugek1/imp.rsd", false),
        mesh(4, "ff7/data/battle/special/hakugek1/impact.rsd", false),
        // Packed palette rows 483, 482 and 481 on textures with palette origin 481 give rows 2, 1 and 0.
        sprite(
            &KAKERA,
            "ff7/data/battle/special/hakugek1/kakera.s",
            FRAGMENT_TEXTURE,
            3,
            KAKERA_PALETTE,
        ),
        sprite(
            &BALL,
            "ff7/data/battle/special/hakugek1/ball.s",
            FRAGMENT_TEXTURE,
            3,
            BALL_PALETTE,
        ),
        sprite(
            &DOKKAN,
            "ff7/data/battle/special/hakugek1/dokkan.s",
            "ff7/data/battle/special/hakugek1/geki00.tex",
            8,
            DOKKAN_PALETTE,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Hakugek = Hakugek {
    sources: &[11, 12],
    radius: 800,
    angles: &[0x200, 0xa00],
    targets: Vec::new(),
};
