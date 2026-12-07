//! Declares the card effect scripts: their asset bindings and start states.
//!
//! Every script binds the `CARD1` mesh of its folder as mesh 0. Scripts with a
//! second, additive card descriptor bind it as mesh 1.
//! The finish assets follow; their identities live with the finish builders.

use super::{
    club2, dia1, dia2, host_quads, joker2, prelude::CARD, Card, Finish, FADING_CARD, ROCK,
};
use crate::magic::DejonStyle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{
        AtlasVariant, EffectAsset, MeshSource, ModelSource, PaletteCycle, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    recipe::{MeshAssetId, ModelAssetId, SoundPlacement, SpriteAssetId},
    schema::{EffectScript, EffectScriptEntry},
    table::{sprite, SpriteQuad},
};
use lifestream_render::model::ModelDepth;

/// Declares SPADE1's card and the dispatch entry of effect `0x2e`.
pub(crate) static SPADE1: EffectScript = EffectScript {
    name: "spade1",
    assets: &[card("ff7/data/battle/special/spade1/card1.rsd")],
    entries: &EffectScriptEntry::start(&SPADE1_START),
};

/// Declares HEART1's card descriptors, the sparkle atlas and the dispatch entry of effect `0x2f`.
pub(crate) static HEART1: EffectScript = EffectScript {
    name: "heart1",
    assets: &[
        opaque_card("ff7/data/battle/special/heart1/card1.rsd"),
        fading_card("ff7/data/battle/special/heart1/card1.rsd"),
        host_quads::atlas(&ROW_0, &[0]),
    ],
    entries: &EffectScriptEntry::start(&HEART1_START),
};

/// Declares CLUB1's card descriptors, the rock and the dispatch entry of effect `0x30`.
pub(crate) static CLUB1: EffectScript = EffectScript {
    name: "club1",
    assets: &[
        opaque_card("ff7/data/battle/special/club1/card1.rsd"),
        fading_card("ff7/data/battle/special/club1/card1.rsd"),
        // The descriptor draws the mesh opaque; multiplier 25.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            depth: ModelDepth::Automatic,
            ..MeshSource::new(
                ROCK.0,
                "ff7/data/battle/special/club1/queik.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&CLUB1_START),
};

/// Declares JOKER1's card descriptors, the `5DETHDAT` package and the dispatch entry of effect `0x32`.
pub(crate) static JOKER1: EffectScript = EffectScript {
    name: "joker1",
    assets: &[
        opaque_card("ff7/data/battle/special/joker1/card1.rsd"),
        fading_card("ff7/data/battle/special/joker1/card1.rsd"),
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/5dethdat",
        }),
    ],
    entries: &EffectScriptEntry::start(&JOKER1_START),
};

/// Declares SPADE2's card, the sparkle atlas and the dispatch entry of effect `0x33`.
pub(crate) static SPADE2: EffectScript = EffectScript {
    name: "spade2",
    assets: &[
        card("ff7/data/battle/special/spade2/card1.rsd"),
        host_quads::atlas(&ROW_64, &[5]),
    ],
    entries: &EffectScriptEntry::start(&SPADE2_START),
};

/// Declares DIA1's card descriptors, sprite banks, coins and the dispatch entry of effect `0x31`.
pub(crate) static DIA1: EffectScript = EffectScript {
    name: "dia1",
    assets: &[
        opaque_card("ff7/data/battle/special/dia1/card1.rsd"),
        fading_card("ff7/data/battle/special/dia1/card1.rsd"),
        EffectAsset::Sprite(SpriteSource {
            palette: dia1::GLOW_PALETTE,
            ..SpriteSource::new(
                dia1::GLOW.0,
                "ff7/data/battle/special/dia1/hikari1.s",
                SpriteTextures::Single("ff7/data/battle/special/dia1/hikari1.tex"),
                SpriteFrames::Range { start: 0, end: 3 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: dia1::HIT_PALETTE,
            ..SpriteSource::new(
                dia1::HIT.0,
                "ff7/data/battle/special/dia1/hit1.s",
                SpriteTextures::Single("ff7/data/battle/special/dia1/hit1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        // The descriptor draws the mesh opaque; multiplier 100.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            ..MeshSource::new(
                dia1::COIN.0,
                "ff7/data/battle/koin.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // The descriptor blends additively; multiplier 100.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            ..MeshSource::new(
                dia1::FADING_COIN.0,
                "ff7/data/battle/koin.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DIA1_START),
};

/// Declares DIA2's card, the `SAILESS` descriptors and the dispatch entry of effect `0x36`.
pub(crate) static DIA2: EffectScript = EffectScript {
    name: "dia2",
    assets: &[
        card("ff7/data/battle/special/dia2/card1.rsd"),
        // The descriptor draws the mesh opaque; multiplier 25.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            depth: ModelDepth::Automatic,
            ..MeshSource::new(
                dia2::SAIL.0,
                "ff7/data/battle/special/dia2/sailess.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // The descriptor blends additively; multiplier 25.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            depth: ModelDepth::Automatic,
            ..MeshSource::new(
                dia2::FADING_SAIL.0,
                "ff7/data/battle/special/dia2/sailess.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DIA2_START),
};

/// Declares JOKER2's card, the `HARI_1` and `STOP` descriptors and the dispatch entry of effect `0x37`.
pub(crate) static JOKER2: EffectScript = EffectScript {
    name: "joker2",
    assets: &[
        card("ff7/data/battle/special/joker2/card1.rsd"),
        // The opaque descriptors draw the meshes opaque and the others additively; multiplier 100.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                joker2::HAND.0,
                "ff7/data/battle/special/joker2/hari_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                joker2::HAND_COPY.0,
                "ff7/data/battle/special/joker2/hari_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                joker2::SIGN.0,
                "ff7/data/battle/special/joker2/stop_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                joker2::SIGN_PAIR.0,
                "ff7/data/battle/special/joker2/stop_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&JOKER2_START),
};

/// Declares HEART2's card, the Remove parts and the dispatch entry of effect `0x34`.
pub(crate) static HEART2: EffectScript = EffectScript {
    name: "heart2",
    assets: &[
        card("ff7/data/battle/special/heart2/card1.rsd"),
        // Descriptor flags 0x6a3c draw by source alpha.
        EffectAsset::Sprite(SpriteSource {
            // Packed palette 0x7808 selects (0x7808 >> 6) - 480 = row 0 as the cycle base.
            cycle: Some(PaletteCycle {
                first: 2,
                count: 14,
                cleared: &[0],
            }),
            ..SpriteSource::new(
                0,
                "ff7/data/battle/special/heart2/dejon_1.s",
                SpriteTextures::Single("ff7/data/battle/dejon_1.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Opaque,
            )
        }),
        // Packed palette 0x78c8 selects (0x78c8 >> 6) - 483 = row 0 of DEJON_2.
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/special/heart2/dejon_2.s",
            SpriteTextures::Single("ff7/data/battle/dejon_2.tex"),
            SpriteFrames::Indices(&[0]),
            EffectBlend::Additive,
        )),
        // The quad's packed palette 0x7888 selects (0x7888 >> 6) - 481 = row 1 of HEART22.
        EffectAsset::Sprite(SpriteSource {
            palette: HEART_STYLE.quad_palette,
            ..SpriteSource::table(
                2,
                &[&[HEART_QUAD]],
                SpriteTextures::Single("ff7/data/battle/heart22.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Additive,
            )
        }),
        // The descriptor blends additively; multiplier 100.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                DEJON_MESH.0,
                "ff7/data/battle/special/heart2/dejon_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&HEART2_START),
};

/// Identifies HEART2's rotating `DEJON_2` mesh.
const DEJON_MESH: MeshAssetId = MeshAssetId(2);

/// Defines HEART2's converging quad: corner `(-16, -16)`, extent `(31, 31)` and texture rectangle `(128, 0)`.
const HEART_QUAD: SpriteQuad = sprite!(0; [-16, -16] [31, 31]; [128, 0]);

/// Selects HEART2's Remove assets: misses reveal with a visual result, sound `0x4f` pans to the recipients' center.
pub(super) static HEART_STYLE: DejonStyle = DejonStyle {
    mesh: DEJON_MESH,
    ring_palette: 0,
    quad_palette: 1,
    sound: SoundPlacement::Recipients,
    reveal_misses: true,
};

/// Supplies HEART2's start state, cloned at each start.
static HEART2_START: Card = Card::new(Finish::Heart2(None));

/// Declares CLUB2's card, beam and spark banks, source meshes, stones, bursts and the dispatch entry of effect `0x35`.
pub(crate) static CLUB2: EffectScript = EffectScript {
    name: "club2",
    assets: &[
        card("ff7/data/battle/special/club2/card1.rsd"),
        // Packed palette 0x7888 selects (0x7888 >> 6) - 482 = row 0 of BIMU1.
        EffectAsset::Sprite(SpriteSource::new(
            club2::BIMU1.0,
            "ff7/data/battle/special/club2/bimu1.s",
            SpriteTextures::Single("ff7/data/battle/bimu1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x78c8 selects (0x78c8 >> 6) - 483 = row 0 of BIMU2.
        EffectAsset::Sprite(SpriteSource::new(
            club2::BIMU2.0,
            "ff7/data/battle/special/club2/bimu2.s",
            SpriteTextures::Single("ff7/data/battle/bimu2.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        // The spark table has no texture of its own and draws from the hitmark page.
        EffectAsset::Sprite(SpriteSource {
            palette: club2::SPARK_PALETTE,
            ..SpriteSource::new(
                club2::SPARK.0,
                "ff7/data/battle/special/club2/jo_c04.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 4 },
                EffectBlend::Additive,
            )
        }),
        // The additive descriptors blend additively and the opaque ones draw opaque; multiplier 25.
        club2_mesh(
            club2::ELEC.0,
            "ff7/data/battle/special/club2/elec1.rsd",
            false,
        ),
        club2_mesh(
            club2::KUEISA.0,
            "ff7/data/battle/special/club2/kueisa.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO,
            "ff7/data/battle/special/club2/soto1.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 1,
            "ff7/data/battle/special/club2/soto2.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 2,
            "ff7/data/battle/special/club2/soto3.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 3,
            "ff7/data/battle/special/club2/soto4.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 4,
            "ff7/data/battle/special/club2/soto5.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 5,
            "ff7/data/battle/special/club2/soto6.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 6,
            "ff7/data/battle/special/club2/soto7.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 7,
            "ff7/data/battle/special/club2/soto8.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 8,
            "ff7/data/battle/special/club2/soto9.rsd",
            false,
        ),
        club2_mesh(
            club2::SOTO + 9,
            "ff7/data/battle/special/club2/soto10.rsd",
            false,
        ),
        club2_mesh(club2::ISI, "ff7/data/battle/special/club2/isi1.rsd", true),
        club2_mesh(
            club2::ISI + 1,
            "ff7/data/battle/special/club2/isi2.rsd",
            true,
        ),
        club2_mesh(
            club2::ISI + 2,
            "ff7/data/battle/special/club2/isi3.rsd",
            true,
        ),
        club2_mesh(
            club2::ISI + 3,
            "ff7/data/battle/special/club2/isi4.rsd",
            true,
        ),
        club2_mesh(
            club2::ISI + 4,
            "ff7/data/battle/special/club2/isi5.rsd",
            true,
        ),
        club2_mesh(
            club2::ISI + 5,
            "ff7/data/battle/special/club2/isi6.rsd",
            true,
        ),
        // Descriptor flags 0x40b1 draw additively, with multiplier 50.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                club2::BAKU.0,
                "ff7/data/battle/special/club2/baku1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&CLUB2_START),
};

/// Declares a CLUB2 mesh with multiplier 25, opaque or additive.
const fn club2_mesh(asset: usize, descriptor: &'static str, opaque: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        blend: if opaque {
            MeshBlend::Fixed(EffectBlend::Opaque)
        } else {
            MeshBlend::Fixed(EffectBlend::Additive)
        },
        depth: ModelDepth::Automatic,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Supplies CLUB2's start state, cloned at each start.
static CLUB2_START: Card = Card::new(Finish::Club2(club2::Club2::START));

/// Supplies DIA1's start state, cloned at each start.
static DIA1_START: Card = Card::new(Finish::Dia1(dia1::Dia1::START));

/// Supplies DIA2's start state, cloned at each start.
static DIA2_START: Card = Card::new(Finish::Dia2);

/// Supplies JOKER2's start state, cloned at each start.
static JOKER2_START: Card = Card::new(Finish::Joker2);

/// Supplies SPADE1's start state, cloned at each start.
static SPADE1_START: Card = Card::new(Finish::Spade1);

/// Supplies HEART1's start state, cloned at each start.
static HEART1_START: Card = Card::new(Finish::Sparkle {
    sound: 0x06,
    palette: 0,
    cursor: 0,
    paired: true,
});

/// Supplies CLUB1's start state, cloned at each start.
static CLUB1_START: Card = Card::new(Finish::Club1);

/// Supplies JOKER1's start state, cloned at each start.
static JOKER1_START: Card = Card::new(Finish::Joker1);

/// Supplies SPADE2's start state, cloned at each start.
static SPADE2_START: Card = Card::new(Finish::Sparkle {
    sound: 0x08,
    palette: 5,
    cursor: 0,
    paired: false,
});

/// Declares the card of a script with one card descriptor.
///
/// Every card culls back faces, so its front group shows only from the front
/// and its back group only from the back.
///
/// Each group draws with its own material blend. The descriptor multiplier is 25.
const fn card(descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(CARD.0, descriptor, MeshBlend::Source)
    })
}

/// Declares the first card descriptor of a script with two: opaque, multiplier 25.
const fn opaque_card(descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(CARD.0, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares the second card descriptor of a script with two: additive, multiplier 25.
const fn fading_card(descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(
            FADING_CARD.0,
            descriptor,
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })
}

/// Lists the sparkle frames of atlas row V 0: U advances by 32 texels per age and returns to zero on age 8.
static ROW_0: [AtlasVariant; 1] = [AtlasVariant {
    asset: SpriteAssetId(0),
    frames: &[
        [0, 0],
        [32, 0],
        [64, 0],
        [96, 0],
        [128, 0],
        [160, 0],
        [192, 0],
        [224, 0],
        [0, 0],
    ],
}];

/// Lists the sparkle frames of atlas row V 64: U advances by 32 texels per age and returns to zero on age 8.
static ROW_64: [AtlasVariant; 1] = [AtlasVariant {
    asset: SpriteAssetId(0),
    frames: &[
        [0, 64],
        [32, 64],
        [64, 64],
        [96, 64],
        [128, 64],
        [160, 64],
        [192, 64],
        [224, 64],
        [0, 64],
    ],
}];
