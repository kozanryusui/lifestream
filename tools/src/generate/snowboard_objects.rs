//! Writes the snowboard course object tables that only the executable holds.
//!
//! The course objects come from templates; step events of global course
//! steps spawn them from placement records. [`GOLD_EVENTS`] and [`STORY_EVENTS`] lists the spawns and
//! checks of each step event function, as the reverse engineering of the
//! step functions found them; the command reads the templates and the
//! placement records from the executable.

use super::image::ExecutableImage;
use super::snowboard_tables::rider_state;

use anyhow::{Context, Result};
use std::fmt::Write;

/// Names a placement record of a step event spawn.
enum Placement {
    /// No record.
    None,
    /// Record of `i16` values: address and count.
    Shorts(u32, usize),
    /// Record of `i32` values: address and count.
    Ints(u32, usize),
    /// Offset from the step origin in world units.
    Offset([i32; 3]),
}

/// Holds a spawn of a step event function.
struct Call {
    /// Spawner variant name.
    spawner: &'static str,
    /// Condition expression.
    condition: &'static str,
    /// Spawner arguments.
    args: [i32; 2],
    /// Placement record.
    placement: Placement,
}

/// Holds a step event function: its steps, spawns and check.
struct Event {
    /// Global steps that call the function.
    steps: &'static [u16],
    /// Spawns of the first call.
    calls: &'static [Call],
    /// Check expression.
    check: &'static str,
}

/// Object templates: item name, doc comment and address.
const TEMPLATES: [(&str, &str, u32); 43] = [
    (
        "BANNER",
        "Banner object; the spawner sets its behaviour",
        0x0096_2b60,
    ),
    ("SIGN", "Gold Saucer sign board", 0x0096_2ba8),
    ("FLAG", "Gold Saucer flag", 0x0096_2bf0),
    ("CROSSER", "Rider that crosses the course", 0x0096_2c38),
    (
        "CRASH_DEBRIS",
        "Debris of a crossing rider's crash",
        0x0096_2c80,
    ),
    ("CHASER", "Rider that chases the player", 0x0096_2cd0),
    ("SKATER", "Skater that crosses the course", 0x0096_2d18),
    ("SKATER_DEBRIS", "Debris of a skater hit", 0x0096_2d60),
    ("RACER", "Racer that chases the player", 0x0096_2da8),
    (
        "BREAKABLE",
        "Gold Saucer object that breaks into pieces",
        0x0096_2df0,
    ),
    (
        "BREAKABLE_PART",
        "Part of a broken object; the spawner sets its model and behaviour",
        0x0096_2e38,
    ),
    (
        "SKATER_THROWN",
        "Thrown skater of a broken object",
        0x0096_2e80,
    ),
    ("WADDLER", "Walker of a broken object", 0x0096_2ec8),
    (
        "ORBITER",
        "Object that turns around its center",
        0x0096_2f10,
    ),
    ("ORBITER_RIDER", "Rider of an orbiting object", 0x0096_2f58),
    ("BOUNCER", "Bouncing ball", 0x0096_2fb0),
    ("BALLOON", "Gold Saucer balloon", 0x0096_2ff8),
    ("TREE_BACK", "Tree that falls backward", 0x0096_3050),
    ("TREE_FRONT", "Tree that falls forward", 0x0096_3098),
    ("PROP", "Static prop", 0x0096_30e0),
    ("POST", "Gold Saucer post", 0x0096_3128),
    (
        "BARRIER",
        "Course barrier whose model and radius the spawner sets by width",
        0x0096_3170,
    ),
    ("POLE", "Pole that falls aside", 0x0096_31b8),
    (
        "FALLER",
        "Tree that falls when the rider comes near",
        0x0096_3200,
    ),
    ("CIRCLER", "Object that circles a point", 0x0096_3248),
    ("BOBBER", "Object that bobs up and down", 0x0096_3290),
    (
        "STORY_SIGN",
        "Story sign; the spawner sets its behaviour",
        0x0096_4ce8,
    ),
    (
        "STORY_FLAG",
        "Story flag whose model the spawner sets to `0xea` plus the record kind",
        0x0096_4d30,
    ),
    (
        "STORY_POLE",
        "Story pole whose model the spawner sets to `0xed` plus the record kind",
        0x0096_4d78,
    ),
    (
        "STORY_BREAKABLE",
        "Story object that breaks into pieces",
        0x0096_4dc0,
    ),
    (
        "SNOWMAN",
        "Story snowman whose model and turn the spawner takes from the record",
        0x0096_4e08,
    ),
    (
        "BUSH",
        "Story bush whose model and turn the spawner takes from the record",
        0x0096_4e50,
    ),
    (
        "STORY_MARKER",
        "Story marker whose model the spawner sets to `0x101` plus the record value",
        0x0096_4e98,
    ),
    (
        "STORY_POST",
        "Story post with model `0x103`, turned to `0x238` by the spawner",
        0x0096_4ee0,
    ),
    (
        "STORY_BALLOON",
        "Story balloon whose record kind sets its points and colors",
        0x0096_4f28,
    ),
    ("STORY_TREE", "Story tree of a tree row", 0x0096_4f80),
    (
        "PENGUIN",
        "Penguin that walks between two points",
        0x0096_4fc8,
    ),
    (
        "PENGUIN_WAIT",
        "Penguin that waits for the rider",
        0x0096_5020,
    ),
    (
        "SNOW_CHUNK",
        "Snow chunk of a broken story object",
        0x0096_5068,
    ),
    (
        "STORY_FALLER",
        "Story tree that falls when the rider comes near",
        0x0096_50b0,
    ),
    ("AVALANCHE", "Rolling snow lump", 0x0096_50f8),
    (
        "ICICLE",
        "Icicle that drops from a slope; the spawner sets its turn and velocity",
        0x0096_5148,
    ),
    ("STORY_PROP", "Static story prop", 0x0096_51d8),
];

/// Small `i16` tables of the behaviours: item name, doc comment, address
/// and count.
const SHORT_TABLES: [(&str, &str, u32, usize); 11] = [
    (
        "STORY_BALLOON_POINTS",
        "Points per story balloon type",
        0x0096_4f70,
        5,
    ),
    (
        "WADDLER_FRAMES",
        "Attachment frames of a walking waddler",
        0x0096_2fa0,
        6,
    ),
    (
        "DEBRIS_MODELS",
        "Model frames of spinning crash debris",
        0x0096_2cc8,
        4,
    ),
    (
        "PENGUIN_FRAMES",
        "Attachment frames of a walking penguin",
        0x0096_5010,
        6,
    ),
    (
        "ICICLE_TURNS",
        "Icicle heading per icicle kind",
        0x0096_51c0,
        4,
    ),
    (
        "ICICLE_DELAYS",
        "Icicle drop delay per pair of icicle kinds",
        0x0096_51c8,
        2,
    ),
    (
        "ICICLE_SPINS",
        "Icicle spin per tick per icicle kind",
        0x0096_51d0,
        4,
    ),
    (
        "STORY_PROP_MODELS",
        "Story prop model per prop kind",
        0x0096_5220,
        1,
    ),
    (
        "AVALANCHE_SPEEDS",
        "Avalanche speed per avalanche flags in world units per tick",
        0x0096_5140,
        4,
    ),
    (
        "DROP_HEIGHTS",
        "Drop height per triangle pair of a drop step in world units",
        0x0096_5ea8,
        12,
    ),
    (
        "TREE_ROW_OFFSETS",
        "Rotating X and Z offset of a tree row in world units",
        0x0096_54c8,
        4,
    ),
];

/// Behaviour per behaviour function address.
const BEHAVIOURS: [(u32, &str); 93] = [
    (0x0073_5400, "SignStand"),
    (0x0073_5482, "FadeOut"),
    (0x0073_54dd, "SignFly"),
    (0x0073_5593, "FlagStand"),
    (0x0073_55f8, "FlagShake"),
    (0x0073_56e5, "CrosserWait"),
    (0x0073_5785, "CrosserRide"),
    (0x0073_594a, "CrosserFall"),
    (0x0073_5c86, "Tumble"),
    (0x0073_5d46, "DebrisSpin"),
    (0x0073_5dcd, "CrosserLeave"),
    (0x0073_5eb3, "ChaserWait"),
    (0x0073_5f10, "ChaserRide"),
    (0x0073_6089, "ChaserJump"),
    (0x0073_6189, "SkaterWait"),
    (0x0073_6229, "SkaterRide"),
    (0x0073_6474, "ThrownFall"),
    (0x0073_6640, "DebrisFly"),
    (0x0073_66fe, "RacerWait"),
    (0x0073_675b, "RacerRide"),
    (0x0073_68d4, "RacerJump"),
    (0x0073_69d4, "BreakableStand"),
    (0x0073_6b85, "ShardFly"),
    (0x0073_6d95, "PartBlink"),
    (0x0073_6de1, "PartPop"),
    (0x0073_6ef8, "PartPopped"),
    (0x0073_6fe3, "PartFade"),
    (0x0073_7066, "PartHop"),
    (0x0073_715f, "PartSlide"),
    (0x0073_72d9, "WaddlerFall"),
    (0x0073_746b, "WaddlerWalk"),
    (0x0073_76dd, "OrbiterSpin"),
    (0x0073_7a27, "OrbiterFly"),
    (0x0073_7afb, "BouncerRest"),
    (0x0073_7b6e, "BouncerFall"),
    (0x0073_7c58, "BouncerFly"),
    (0x0073_7d18, "BalloonFloat"),
    (0x0073_7e6d, "BalloonRise"),
    (0x0073_7f6b, "TimeAttackBanner"),
    (0x0073_7fcb, "BoostBanner"),
    (0x0073_8008, "TreeBackStand"),
    (0x0073_8058, "TreeBackFall"),
    (0x0073_80c8, "TreeFrontStand"),
    (0x0073_8118, "TreeFrontFall"),
    (0x0073_8188, "PostStand"),
    (0x0073_81cc, "PoleStand"),
    (0x0073_8244, "PoleFallLeft"),
    (0x0073_82a6, "PoleFallRight"),
    (0x0073_8308, "CircleRide"),
    (0x0073_84e4, "KnockedFly"),
    (0x0073_857c, "BobRide"),
    (0x0073_a848, "FallerWait"),
    (0x0073_a949, "FallerFall"),
    (0x0073_aa64, "FallerRest"),
    (0x0073_bb60, "StoryFlagStand"),
    (0x0073_bbce, "StoryFlagShake"),
    (0x0073_bc60, "StoryFadeOut"),
    (0x0073_bd34, "StoryPoleStand"),
    (0x0073_bde0, "StoryBreakableStand"),
    (0x0073_bfdf, "StoryShardFly"),
    (0x0073_c084, "StoryShardFade"),
    (0x0073_c0df, "SnowmanStand"),
    (0x0073_c23b, "SnowmanFly"),
    (0x0073_c2e9, "SnowmanFade"),
    (0x0073_c3df, "BushStand"),
    (0x0073_c464, "StoryPostStand"),
    (0x0073_c4a8, "StoryPostFade"),
    (0x0073_c503, "StoryBalloonFloat"),
    (0x0073_c5cf, "StoryBalloonRise"),
    (0x0073_c68d, "StoryTreeStand"),
    (0x0073_c6dd, "StoryTreeFall"),
    (0x0073_c74d, "StoryTreeRest"),
    (0x0073_c7a8, "PenguinWalk"),
    (0x0073_c8c2, "PenguinTurn"),
    (0x0073_c952, "PenguinKicked"),
    (0x0073_ca51, "PenguinFade"),
    (0x0073_caac, "PenguinWaitStand"),
    (0x0073_caf3, "PenguinApproach"),
    (0x0073_cb8f, "PenguinFace"),
    (0x0073_cc38, "PenguinHop"),
    (0x0073_cd52, "PenguinIdle"),
    (0x0073_cd63, "PenguinSpin"),
    (0x0073_cf45, "StoryFallerWait"),
    (0x0073_d04a, "StoryFallerFall"),
    (0x0073_d15c, "StoryFallerRest"),
    (0x0073_d1f1, "AvalancheWait"),
    (0x0073_d2c1, "AvalancheRoll"),
    (0x0073_d4de, "IcicleWait"),
    (0x0073_d594, "IcicleFall"),
    (0x0073_d8dc, "StorySignStand"),
    (0x0073_d95e, "StorySignFly"),
    (0x0073_da14, "StorySignFade"),
    (0x0073_da6f, "StorySignHop"),
];

/// Step events of the gold run.
const GOLD_EVENTS: &[Event] = &[
    Event {
        steps: &[3],
        calls: &[Call {
            spawner: "Balloon",
            condition: "BestScoreAbove(2, 0x45)",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_32d8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[12],
        calls: &[
            Call {
                spawner: "Prop",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_32e8, 6),
            },
            Call {
                spawner: "Balloon",
                condition: "FastRecord(0, 0x0105_0000)",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_32f8, 5),
            },
        ],
        check: "CourseStart(1)",
    },
    Event {
        steps: &[18],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3308, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[22],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3318, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[29],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3328, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[35],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3338, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[40],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3348, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[48],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3358, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[53],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3368, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[56],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3378, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[59],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3388, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[66],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3398, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[70],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33a8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[76],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33b8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[82],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33c8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[90],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33d8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[99],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33e8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[106],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_33f8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[108],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3408, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[112],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3418, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[113],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3440, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3428, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3432, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[119],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3450, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[125],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3460, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[137],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3470, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[140],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3480, 5),
        }],
        check: "JumpCrash",
    },
    Event {
        steps: &[142, 144, 146, 155, 161],
        calls: &[
            Call {
                spawner: "Crosser",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3490, 4),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3498, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[143, 145, 147, 158, 163],
        calls: &[
            Call {
                spawner: "Crosser",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_34a8, 4),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_34b0, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[148],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_34c0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[149],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_34d0, 5),
            },
            Call {
                spawner: "Chaser",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_34e0, 6),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[150],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_34f0, 5),
            },
            Call {
                spawner: "Chaser",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3500, 6),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[154],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3510, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[159],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3520, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[167],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3530, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[168],
        calls: &[
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3540, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_354a, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3554, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_355e, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3568, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[169],
        calls: &[
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3578, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3582, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_358c, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3596, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35a0, 5),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35aa, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[172, 175],
        calls: &[
            Call {
                spawner: "Skater",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35b8, 4),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35c0, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[173, 176],
        calls: &[
            Call {
                spawner: "Skater",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35d0, 4),
            },
            Call {
                spawner: "TreeBack",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_35d8, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[174],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_35e8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[178],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_35f8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[179],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3608, 5),
            },
            Call {
                spawner: "Racer",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3618, 6),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[180],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3628, 5),
            },
            Call {
                spawner: "Racer",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3638, 6),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[181],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3648, 5),
            },
            Call {
                spawner: "Racer",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3658, 6),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[184],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3668, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[194],
        calls: &[Call {
            spawner: "Breakable",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3678, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[195],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3688, 5),
            },
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3692, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[196],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_36a0, 5),
            },
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_36aa, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[197],
        calls: &[
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_36b8, 5),
            },
            Call {
                spawner: "Breakable",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_36c2, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[200],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_36d0, 5),
        }],
        check: "JumpCrash",
    },
    Event {
        steps: &[204],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_36e0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[205],
        calls: &[Call {
            spawner: "Prop",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_36f0, 6),
        }],
        check: "None",
    },
    Event {
        steps: &[206],
        calls: &[Call {
            spawner: "Prop",
            condition: "Locked(2)",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3700, 6),
        }],
        check: "None",
    },
    Event {
        steps: &[219],
        calls: &[
            Call {
                spawner: "Prop",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3710, 6),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3720, 5),
            },
            Call {
                spawner: "Post",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3730, 4),
            },
            Call {
                spawner: "Balloon",
                condition: "FastRecord(1, 0x0120_0000)",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3738, 5),
            },
        ],
        check: "CourseStart(2)",
    },
    Event {
        steps: &[221],
        calls: &[
            Call {
                spawner: "Post",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3748, 4),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3750, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[222],
        calls: &[Call {
            spawner: "Post",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3760, 4),
        }],
        check: "None",
    },
    Event {
        steps: &[224],
        calls: &[Call {
            spawner: "Post",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3768, 4),
        }],
        check: "None",
    },
    Event {
        steps: &[225],
        calls: &[Call {
            spawner: "Post",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3770, 4),
        }],
        check: "None",
    },
    Event {
        steps: &[226],
        calls: &[
            Call {
                spawner: "Post",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3778, 4),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3780, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[227],
        calls: &[Call {
            spawner: "Post",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3790, 4),
        }],
        check: "None",
    },
    Event {
        steps: &[228],
        calls: &[Call {
            spawner: "Post",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3798, 4),
        }],
        check: "None",
    },
    Event {
        steps: &[229],
        calls: &[
            Call {
                spawner: "Post",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_37a0, 4),
            },
            Call {
                spawner: "Post",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_37a8, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[233],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37b0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[237],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37c0, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[238],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37c8, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[239],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37d0, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[240],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37d8, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[241],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_37e0, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[242],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_37f8, 4),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_37e8, 5),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[243],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3800, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[244],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3808, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[245],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3810, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[248],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3818, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[252],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3828, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[253],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3830, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3838, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[254],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3840, 5),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[255],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3850, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3858, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[256],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3860, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[257],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3868, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3870, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[258],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3878, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3880, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[259],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3888, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[260],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3890, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3898, 4),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_38a0, 5),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[261],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_38b0, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[262],
        calls: &[Call {
            spawner: "Pole",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_38b8, 4),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[265],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_38c0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[269],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_38d0, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_38d8, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_38e0, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[270],
        calls: &[],
        check: "GoldDrop",
    },
    Event {
        steps: &[271],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_38e8, 5),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[272],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_38f8, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3900, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3908, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[273],
        calls: &[],
        check: "GoldDrop",
    },
    Event {
        steps: &[274],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3910, 5),
        }],
        check: "GoldDrop",
    },
    Event {
        steps: &[275],
        calls: &[
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3920, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3928, 4),
            },
            Call {
                spawner: "Pole",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3930, 4),
            },
        ],
        check: "GoldDrop",
    },
    Event {
        steps: &[281],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3938, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[286],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3948, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[295],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3958, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[301],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3968, 5),
            },
            Call {
                spawner: "Circler",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3978, 5),
            },
            Call {
                spawner: "Circler",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3982, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[302],
        calls: &[
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3990, 7),
            },
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_399e, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[303],
        calls: &[
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39b0, 7),
            },
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39be, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[304],
        calls: &[
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39d0, 7),
            },
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39de, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[305],
        calls: &[
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39f0, 7),
            },
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_39fe, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[306],
        calls: &[Call {
            spawner: "Bobber",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3a10, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[307],
        calls: &[
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a20, 7),
            },
            Call {
                spawner: "Bobber",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a2e, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[309],
        calls: &[
            Call {
                spawner: "Bouncer",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a40, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a50, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a60, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3a6a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[314],
        calls: &[Call {
            spawner: "Flag",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3a78, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[317],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3a88, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[318],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3a98, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[319],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3aa8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[323],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3ab8, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3ac8, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[326],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ad8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[328],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3ae8, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3af8, 5),
            },
            Call {
                spawner: "Sign",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3b02, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[332],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b10, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[333],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b20, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[334],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b30, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[335],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b40, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[336],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b50, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[337],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b60, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[338],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3b70, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[339],
        calls: &[
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3b80, 5),
            },
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3b8a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[340],
        calls: &[
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3b98, 5),
            },
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3ba2, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3bb0, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[341],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3bc0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[342],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3bd0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[343],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3be0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[344],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3bf0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[345],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c00, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[346],
        calls: &[
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3c10, 5),
            },
            Call {
                spawner: "TreeFront",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3c1a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[347],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c28, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[348],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c38, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[349],
        calls: &[Call {
            spawner: "TreeFront",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c48, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[350],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3c58, 5),
            },
            Call {
                spawner: "Flag",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3c68, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[355],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c78, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[356],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c88, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[360],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3c98, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[361],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ca8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[364],
        calls: &[Call {
            spawner: "Flag",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3cb8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[366],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3cc8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[371],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3cd8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[373],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ce8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[378],
        calls: &[Call {
            spawner: "Flag",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3cf8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[380],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d08, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[384],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d18, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[385],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d28, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[390],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d38, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[393],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d48, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[396],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d58, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[402],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d68, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[407],
        calls: &[Call {
            spawner: "Bouncer",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d78, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[410],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3d88, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[416],
        calls: &[
            Call {
                spawner: "Flag",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3d98, 5),
            },
            Call {
                spawner: "Flag",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3da2, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[418],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3db0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[420],
        calls: &[Call {
            spawner: "Prop",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3dc0, 6),
        }],
        check: "None",
    },
    Event {
        steps: &[421],
        calls: &[Call {
            spawner: "Prop",
            condition: "Locked(4)",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3dd0, 6),
        }],
        check: "None",
    },
    Event {
        steps: &[425],
        calls: &[
            Call {
                spawner: "Prop",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3de0, 6),
            },
            Call {
                spawner: "Balloon",
                condition: "FastRecord(2, 0x0135_0000)",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3df0, 5),
            },
        ],
        check: "CourseStart(3)",
    },
    Event {
        steps: &[431],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e00, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e0a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[432],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e18, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e22, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[433],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e30, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e3a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[434],
        calls: &[
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e48, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3e52, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[437],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3e60, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[454],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3e70, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[459],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3e80, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[463],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3e90, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[467],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ea0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[473],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3eb0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[488],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ec0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[493],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ed0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[494],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ee0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[495],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3ef0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[496],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f00, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[497],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f10, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[498],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f20, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[499],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f30, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[500],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f40, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[501],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f50, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[502],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f60, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[503],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f70, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[504],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f80, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[505],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3f90, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[506],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3fa0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[507],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3fb0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[508],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3fc0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[509],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3fd0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[510],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_3fe0, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[513],
        calls: &[
            Call {
                spawner: "Faller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_3ff0, 7),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4000, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[514],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4010, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[515],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4020, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[516],
        calls: &[Call {
            spawner: "Faller",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4030, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[519],
        calls: &[
            Call {
                spawner: "Faller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4040, 7),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4050, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[532],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4060, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[537],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4070, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[539],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[540],
        calls: &[
            Call {
                spawner: "Barrier",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4080, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4090, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[543],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40a0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[544],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40b0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[545],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40c0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[546],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40d0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[547],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[548],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[549],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40e0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[550],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[551],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[552],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_40f0, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[553],
        calls: &[
            Call {
                spawner: "Barrier",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4100, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4110, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[554],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[557],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[560],
        calls: &[Call {
            spawner: "Barrier",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4120, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[561],
        calls: &[
            Call {
                spawner: "Barrier",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4130, 5),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4140, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[563],
        calls: &[
            Call {
                spawner: "Barrier",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4150, 5),
            },
            Call {
                spawner: "Barrier",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_415a, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[574],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4168, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[575],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4178, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[576],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4188, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[577],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4198, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[578],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41a8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[579],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41b8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[580],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41c8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[581],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41d8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[582],
        calls: &[Call {
            spawner: "Sign",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41e8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[589],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_41f8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[603],
        calls: &[
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4208, 8),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4218, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[607],
        calls: &[Call {
            spawner: "Orbiter",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4228, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[611],
        calls: &[
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4238, 8),
            },
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4248, 8),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4258, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[616],
        calls: &[Call {
            spawner: "Orbiter",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_4268, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[620],
        calls: &[
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4278, 8),
            },
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4288, 8),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_4298, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[627],
        calls: &[
            Call {
                spawner: "Orbiter",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_42a8, 8),
            },
            Call {
                spawner: "Balloon",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Shorts(0x0096_42b8, 5),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[631],
        calls: &[Call {
            spawner: "Orbiter",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_42c8, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[634],
        calls: &[Call {
            spawner: "Balloon",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_42d8, 5),
        }],
        check: "None",
    },
    Event {
        steps: &[635],
        calls: &[Call {
            spawner: "Prop",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Shorts(0x0096_42e8, 6),
        }],
        check: "None",
    },
];

/// Step events of the story run.
const STORY_EVENTS: &[Event] = &[
    Event {
        steps: &[8],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2048, 0],
            placement: Placement::Ints(0x0096_5228, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[15],
        calls: &[Call {
            spawner: "StoryPole",
            condition: "Always",
            args: [2780, 0],
            placement: Placement::Ints(0x0096_5238, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[16],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2882, 0],
            placement: Placement::Ints(0x0096_5248, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[20],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2931, 0],
            placement: Placement::Ints(0x0096_5258, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[26],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [1906, 0],
            placement: Placement::Ints(0x0096_5268, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[31],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1082, 0],
                placement: Placement::Ints(0x0096_5278, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1082, 0],
                placement: Placement::Ints(0x0096_5284, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[32],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [1052, 0],
            placement: Placement::Ints(0x0096_5290, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[40],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1053, 0],
                placement: Placement::Ints(0x0096_52b8, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1053, 0],
                placement: Placement::Ints(0x0096_52c4, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1053, 0],
                placement: Placement::Ints(0x0096_52d0, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[48],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1165, 0],
                placement: Placement::Ints(0x0096_52e0, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [1165, 0],
                placement: Placement::Ints(0x0096_52ec, 3),
            },
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1165, 0],
                placement: Placement::Ints(0x0096_52f8, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[50],
        calls: &[Call {
            spawner: "StoryFlag",
            condition: "Always",
            args: [1830, 0],
            placement: Placement::Ints(0x0096_5308, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[56],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2244, 0],
            placement: Placement::Ints(0x0096_5318, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[58],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [3072, 0],
            placement: Placement::Ints(0x0096_5328, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[61],
        calls: &[Call {
            spawner: "StoryPole",
            condition: "Always",
            args: [3870, 0],
            placement: Placement::Ints(0x0096_5338, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[62],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[63],
        calls: &[Call {
            spawner: "StoryPole",
            condition: "Always",
            args: [2960, 2],
            placement: Placement::Ints(0x0096_5348, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[66],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2136, 0],
            placement: Placement::Ints(0x0096_5358, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[73],
        calls: &[Call {
            spawner: "StorySign",
            condition: "Always",
            args: [3642, 1],
            placement: Placement::Ints(0x0096_5368, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[74],
        calls: &[Call {
            spawner: "StorySign",
            condition: "Always",
            args: [3356, 1],
            placement: Placement::Ints(0x0096_5378, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[75],
        calls: &[Call {
            spawner: "StorySign",
            condition: "Always",
            args: [3072, 1],
            placement: Placement::Ints(0x0096_5388, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[76],
        calls: &[Call {
            spawner: "StorySign",
            condition: "Always",
            args: [2789, 1],
            placement: Placement::Ints(0x0096_5398, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[79],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2106, 0],
            placement: Placement::Ints(0x0096_53a8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[85],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [3813, 0],
            placement: Placement::Ints(0x0096_53b8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[91],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[115],
        calls: &[Call {
            spawner: "StoryFlag",
            condition: "Always",
            args: [3584, 0],
            placement: Placement::Ints(0x0096_53c8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[132],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [2560, 0],
                placement: Placement::Ints(0x0096_53d8, 3),
            },
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [2560, 1],
                placement: Placement::Ints(0x0096_53e4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[133],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 2],
            placement: Placement::Ints(0x0096_53f0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[138],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Ints(0x0096_5400, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[146],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Ints(0x0096_5410, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[148],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 1],
            placement: Placement::Ints(0x0096_5420, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[156],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Ints(0x0096_5430, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[161],
        calls: &[
            Call {
                spawner: "StoryProp",
                condition: "Always",
                args: [2560, 0],
                placement: Placement::Ints(0x0096_5440, 3),
            },
            Call {
                spawner: "StoryProp",
                condition: "Always",
                args: [2560, 0],
                placement: Placement::Ints(0x0096_544c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[163],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 2],
            placement: Placement::Ints(0x0096_5458, 3),
        }],
        check: "StoryJumpCrash",
    },
    Event {
        steps: &[173, 181, 189, 197, 205, 213],
        calls: &[Call {
            spawner: "StoryProp",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Offset([-602, 2, -442]),
        }],
        check: "None",
    },
    Event {
        steps: &[177, 185, 193, 201, 209, 217],
        calls: &[Call {
            spawner: "StoryProp",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Offset([1729, 2, -2779]),
        }],
        check: "None",
    },
    Event {
        steps: &[174, 182, 190, 198],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Offset([15, -317, -712]),
        }],
        check: "None",
    },
    Event {
        steps: &[178, 186, 194, 202],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 0],
            placement: Placement::Offset([1463, -317, -2160]),
        }],
        check: "None",
    },
    Event {
        steps: &[206, 214],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 1],
            placement: Placement::Offset([-161, -378, -887]),
        }],
        check: "None",
    },
    Event {
        steps: &[210, 218],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "Always",
            args: [2560, 1],
            placement: Placement::Offset([1287, -378, -2335]),
        }],
        check: "None",
    },
    Event {
        steps: &[175, 179, 183, 187, 191, 195],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [2560, 1],
                placement: Placement::Offset([208, -307, -1964]),
            },
            Call {
                spawner: "StoryFlag",
                condition: "Always",
                args: [2560, 1],
                placement: Placement::Offset([208, 333, -1964]),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[199, 203, 207, 211, 215, 219],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [2560, 2],
                placement: Placement::Offset([208, -371, -1964]),
            },
            Call {
                spawner: "StoryFlag",
                condition: "Always",
                args: [2560, 1],
                placement: Placement::Offset([208, 333, -1964]),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[230],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[231],
        calls: &[],
        check: "None",
    },
    Event {
        steps: &[
            233, 234, 235, 237, 238, 240, 241, 242, 244, 245, 246, 247, 249, 250, 251, 253, 254,
            255, 257, 258, 259,
        ],
        calls: &[Call {
            spawner: "TreeRow",
            condition: "Always",
            args: [0, 0],
            placement: Placement::None,
        }],
        check: "None",
    },
    Event {
        steps: &[236],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_54d8, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[239],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_54e8, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[243],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_54f8, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[248],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5508, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[252],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5518, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[256],
        calls: &[
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5528, 3),
            },
            Call {
                spawner: "TreeRow",
                condition: "Always",
                args: [0, 0],
                placement: Placement::None,
            },
        ],
        check: "None",
    },
    Event {
        steps: &[265],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [2560, 2],
                placement: Placement::Ints(0x0096_5538, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [2560, 2],
                placement: Placement::Ints(0x0096_5544, 3),
            },
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [2560, 0],
                placement: Placement::Ints(0x0096_5550, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[269],
        calls: &[Call {
            spawner: "StorySign",
            condition: "Always",
            args: [3525, 2],
            placement: Placement::Ints(0x0096_5560, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[270],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [3653, 2],
                placement: Placement::Ints(0x0096_5570, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [3653, 2],
                placement: Placement::Ints(0x0096_557c, 3),
            },
            Call {
                spawner: "StoryBalloon",
                condition: "Always",
                args: [3624, 1],
                placement: Placement::Ints(0x0096_5588, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[277],
        calls: &[Call {
            spawner: "StoryFlag",
            condition: "Always",
            args: [3925, 2],
            placement: Placement::Ints(0x0096_5598, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[301],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "TotalScoreAbove(0x3c)",
            args: [3043, 3],
            placement: Placement::Ints(0x0096_55a8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[316],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_55b8, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_55c4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[317],
        calls: &[Call {
            spawner: "StoryPost",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Ints(0x0096_55d0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[318],
        calls: &[
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_55f0, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_55e0, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[319],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5600, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5610, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[320],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5620, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5630, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[321],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5640, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5650, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[322],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5660, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5670, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[323],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5680, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5690, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[324],
        calls: &[Call {
            spawner: "Icicle",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Ints(0x0096_56a0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[325],
        calls: &[Call {
            spawner: "StoryPost",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Ints(0x0096_56b0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[326],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56c0, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56cc, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[327],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56d8, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56e4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[329],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56f0, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_56fc, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[330],
        calls: &[Call {
            spawner: "Icicle",
            condition: "Always",
            args: [2, 0],
            placement: Placement::Ints(0x0096_5708, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[331],
        calls: &[
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [3, 0],
                placement: Placement::Ints(0x0096_5730, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5718, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5724, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[332],
        calls: &[
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [3, 0],
                placement: Placement::Ints(0x0096_5740, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_574c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[333],
        calls: &[Call {
            spawner: "StoryPost",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Ints(0x0096_5758, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[334],
        calls: &[
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5778, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5768, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[335],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5798, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5788, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[336],
        calls: &[
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [2, 0],
                placement: Placement::Ints(0x0096_57a8, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_57b4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[337],
        calls: &[Call {
            spawner: "StoryPost",
            condition: "Always",
            args: [0, 0],
            placement: Placement::Ints(0x0096_57c0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[338],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_57d0, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_57dc, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[340],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_57e8, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_57f4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[342],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5800, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [3, 0],
                placement: Placement::Ints(0x0096_5810, 3),
            },
            Call {
                spawner: "Icicle",
                condition: "Always",
                args: [2, 0],
                placement: Placement::Ints(0x0096_581c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[344],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5828, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5834, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[346],
        calls: &[
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5840, 3),
            },
            Call {
                spawner: "StoryPost",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_584c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[358],
        calls: &[Call {
            spawner: "Penguin",
            condition: "Always",
            args: [2616, 0],
            placement: Placement::Ints(0x0096_5858, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[359],
        calls: &[Call {
            spawner: "Penguin",
            condition: "Always",
            args: [4664, 0],
            placement: Placement::Ints(0x0096_5878, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[360],
        calls: &[Call {
            spawner: "Penguin",
            condition: "Always",
            args: [2616, 0],
            placement: Placement::Ints(0x0096_5898, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[361],
        calls: &[Call {
            spawner: "Penguin",
            condition: "Always",
            args: [4664, 0],
            placement: Placement::Ints(0x0096_58b8, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[362],
        calls: &[Call {
            spawner: "Penguin",
            condition: "Always",
            args: [2616, 0],
            placement: Placement::Ints(0x0096_58d8, 8),
        }],
        check: "None",
    },
    Event {
        steps: &[363],
        calls: &[
            Call {
                spawner: "Penguin",
                condition: "Always",
                args: [2616, 0],
                placement: Placement::Ints(0x0096_58f8, 8),
            },
            Call {
                spawner: "Penguin",
                condition: "Always",
                args: [4664, 0],
                placement: Placement::Ints(0x0096_5918, 8),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[371],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5938, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[373],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5948, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[374],
        calls: &[Call {
            spawner: "PenguinWait",
            condition: "Always",
            args: [3470, 0],
            placement: Placement::Ints(0x0096_5958, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[375],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5978, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[376],
        calls: &[Call {
            spawner: "PenguinWait",
            condition: "Always",
            args: [1422, 0],
            placement: Placement::Ints(0x0096_5988, 7),
        }],
        check: "None",
    },
    Event {
        steps: &[377],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_59a8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[379],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_59b8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[380],
        calls: &[
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [3470, 0],
                placement: Placement::Ints(0x0096_59c8, 7),
            },
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [3470, 0],
                placement: Placement::Ints(0x0096_59e8, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[381],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5a08, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[383],
        calls: &[
            Call {
                spawner: "StoryBreakable",
                condition: "Always",
                args: [2446, 0],
                placement: Placement::Ints(0x0096_5a18, 3),
            },
            Call {
                spawner: "StoryBreakable",
                condition: "Always",
                args: [2446, 0],
                placement: Placement::Ints(0x0096_5a24, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[384],
        calls: &[
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [1422, 0],
                placement: Placement::Ints(0x0096_5a30, 7),
            },
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [3470, 0],
                placement: Placement::Ints(0x0096_5a50, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[385],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5a70, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[387],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5a80, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[389],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5a90, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[391],
        calls: &[Call {
            spawner: "StoryBreakable",
            condition: "Always",
            args: [2446, 0],
            placement: Placement::Ints(0x0096_5aa0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[393],
        calls: &[
            Call {
                spawner: "StoryBreakable",
                condition: "Always",
                args: [2446, 0],
                placement: Placement::Ints(0x0096_5ab0, 3),
            },
            Call {
                spawner: "StoryBreakable",
                condition: "Always",
                args: [2446, 0],
                placement: Placement::Ints(0x0096_5abc, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[394],
        calls: &[
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [3470, 0],
                placement: Placement::Ints(0x0096_5ac8, 7),
            },
            Call {
                spawner: "PenguinWait",
                condition: "Always",
                args: [1422, 0],
                placement: Placement::Ints(0x0096_5ae8, 7),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[401],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "TotalScoreAbove(0x50)",
            args: [2389, 3],
            placement: Placement::Ints(0x0096_5b08, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[415],
        calls: &[Call {
            spawner: "Snowman",
            condition: "Always",
            args: [3356, 0],
            placement: Placement::Ints(0x0096_5b18, 3),
        }],
        check: "StoryDrop",
    },
    Event {
        steps: &[416],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 1],
                placement: Placement::Ints(0x0096_5b28, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 2],
                placement: Placement::Ints(0x0096_5b34, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[417],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 0],
                placement: Placement::Ints(0x0096_5b40, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 249],
                placement: Placement::Ints(0x0096_5b4c, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [5404, 252],
                placement: Placement::Ints(0x0096_5b58, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[424],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 1],
                placement: Placement::Ints(0x0096_5b68, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 2],
                placement: Placement::Ints(0x0096_5b74, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[425],
        calls: &[Call {
            spawner: "Snowman",
            condition: "Always",
            args: [1308, 0],
            placement: Placement::Ints(0x0096_5b80, 3),
        }],
        check: "StoryDrop",
    },
    Event {
        steps: &[426],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 1],
                placement: Placement::Ints(0x0096_5b90, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 2],
                placement: Placement::Ints(0x0096_5b9c, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[427],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 0],
                placement: Placement::Ints(0x0096_5ba8, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [1308, 255],
                placement: Placement::Ints(0x0096_5bb4, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 249],
                placement: Placement::Ints(0x0096_5bc0, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[428],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 1],
                placement: Placement::Ints(0x0096_5bd0, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 2],
                placement: Placement::Ints(0x0096_5bdc, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[429],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 0],
                placement: Placement::Ints(0x0096_5be8, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [1308, 252],
                placement: Placement::Ints(0x0096_5bf4, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 255],
                placement: Placement::Ints(0x0096_5c00, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[430],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 1],
                placement: Placement::Ints(0x0096_5c10, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 2],
                placement: Placement::Ints(0x0096_5c1c, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[431],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 0],
                placement: Placement::Ints(0x0096_5c28, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [1308, 252],
                placement: Placement::Ints(0x0096_5c34, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 255],
                placement: Placement::Ints(0x0096_5c40, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[432],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 1],
                placement: Placement::Ints(0x0096_5c50, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [1308, 2],
                placement: Placement::Ints(0x0096_5c5c, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [1308, 249],
                placement: Placement::Ints(0x0096_5c68, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 252],
                placement: Placement::Ints(0x0096_5c74, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[439],
        calls: &[Call {
            spawner: "Snowman",
            condition: "Always",
            args: [3356, 0],
            placement: Placement::Ints(0x0096_5c80, 3),
        }],
        check: "StoryDrop",
    },
    Event {
        steps: &[440],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 1],
                placement: Placement::Ints(0x0096_5c90, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 2],
                placement: Placement::Ints(0x0096_5c9c, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[441],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 0],
                placement: Placement::Ints(0x0096_5ca8, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [5404, 255],
                placement: Placement::Ints(0x0096_5cb4, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [5404, 252],
                placement: Placement::Ints(0x0096_5cc0, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 252],
                placement: Placement::Ints(0x0096_5ccc, 3),
            },
            Call {
                spawner: "Bush",
                condition: "Always",
                args: [3356, 255],
                placement: Placement::Ints(0x0096_5cd8, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[442],
        calls: &[
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 1],
                placement: Placement::Ints(0x0096_5ce8, 3),
            },
            Call {
                spawner: "Snowman",
                condition: "Always",
                args: [3356, 2],
                placement: Placement::Ints(0x0096_5cf4, 3),
            },
        ],
        check: "StoryDrop",
    },
    Event {
        steps: &[465],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5d00, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d0c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[467],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d18, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5d24, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[468],
        calls: &[
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5d30, 3),
            },
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 1],
                placement: Placement::Ints(0x0096_5d3c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[469],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d48, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5d54, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[470],
        calls: &[
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5d60, 3),
            },
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 1],
                placement: Placement::Ints(0x0096_5d6c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[473],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d78, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d84, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[474],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5d90, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5d9c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[475],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5da8, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5db4, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[477],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 3],
            placement: Placement::Ints(0x0096_5dc0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[478],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 2],
            placement: Placement::Ints(0x0096_5dd0, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[479],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5de0, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5dec, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[480],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5df8, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5e04, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[483],
        calls: &[
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 1],
                placement: Placement::Ints(0x0096_5e10, 3),
            },
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 0],
                placement: Placement::Ints(0x0096_5e1c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[484],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 3],
            placement: Placement::Ints(0x0096_5e28, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[485],
        calls: &[
            Call {
                spawner: "Avalanche",
                condition: "Always",
                args: [1536, 2],
                placement: Placement::Ints(0x0096_5e38, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5e48, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5e54, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[486],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 3],
            placement: Placement::Ints(0x0096_5e60, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[487],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 2],
            placement: Placement::Ints(0x0096_5e70, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[488],
        calls: &[Call {
            spawner: "Avalanche",
            condition: "Always",
            args: [1536, 1],
            placement: Placement::Ints(0x0096_5e80, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[489],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5e90, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5e9c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[491],
        calls: &[],
        check: "TableDrop(0x3c)",
    },
    Event {
        steps: &[492, 493, 494, 495, 496, 497, 498],
        calls: &[],
        check: "TableDrop(0x30)",
    },
    Event {
        steps: &[490],
        calls: &[
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5ec0, 3),
            },
            Call {
                spawner: "StoryMarker",
                condition: "Always",
                args: [1, 0],
                placement: Placement::Ints(0x0096_5ecc, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[501],
        calls: &[Call {
            spawner: "StoryBalloon",
            condition: "TotalScoreAbove(0x50)",
            args: [1925, 3],
            placement: Placement::Ints(0x0096_5ed8, 3),
        }],
        check: "None",
    },
    Event {
        steps: &[518],
        calls: &[Call {
            spawner: "Sound",
            condition: "Always",
            args: [4, 205],
            placement: Placement::None,
        }],
        check: "None",
    },
    Event {
        steps: &[519],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_5ee8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [2560, 2],
                placement: Placement::Ints(0x0096_5ef8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1024, 3],
                placement: Placement::Ints(0x0096_5f08, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[520],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [2048, 0],
                placement: Placement::Ints(0x0096_5f18, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [768, 2],
                placement: Placement::Ints(0x0096_5f28, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[525],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3072, 2],
                placement: Placement::Ints(0x0096_5f38, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 1],
                placement: Placement::Ints(0x0096_5f48, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1792, 2],
                placement: Placement::Ints(0x0096_5f58, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[526],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1536, 2],
                placement: Placement::Ints(0x0096_5f68, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3072, 2],
                placement: Placement::Ints(0x0096_5f78, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[527],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1536, 2],
                placement: Placement::Ints(0x0096_5f88, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3072, 2],
                placement: Placement::Ints(0x0096_5f98, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[528],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3584, 0],
                placement: Placement::Ints(0x0096_5fa8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1792, 0],
                placement: Placement::Ints(0x0096_5fb8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [256, 0],
                placement: Placement::Ints(0x0096_5fc0, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [768, 0],
                placement: Placement::Ints(0x0096_5fc8, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[529],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 2],
                placement: Placement::Ints(0x0096_5fe8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [2048, 2],
                placement: Placement::Ints(0x0096_5ff8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1024, 3],
                placement: Placement::Ints(0x0096_6008, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[530],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_6018, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [256, 2],
                placement: Placement::Ints(0x0096_6028, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[531],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_6038, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1280, 2],
                placement: Placement::Ints(0x0096_6048, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[532],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_6058, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 3],
                placement: Placement::Ints(0x0096_6068, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[533],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 2],
                placement: Placement::Ints(0x0096_6078, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3072, 0],
                placement: Placement::Ints(0x0096_6088, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[534],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [768, 2],
                placement: Placement::Ints(0x0096_6098, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3840, 3],
                placement: Placement::Ints(0x0096_60a8, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[535],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 0],
                placement: Placement::Ints(0x0096_60b8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [1024, 0],
                placement: Placement::Ints(0x0096_60c8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [2048, 2],
                placement: Placement::Ints(0x0096_60d8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [3072, 2],
                placement: Placement::Ints(0x0096_60e8, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[536],
        calls: &[
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [0, 1],
                placement: Placement::Ints(0x0096_60f8, 4),
            },
            Call {
                spawner: "StoryFaller",
                condition: "Always",
                args: [512, 2],
                placement: Placement::Ints(0x0096_6108, 4),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[557],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6118, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6124, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6130, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[558],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6140, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_614c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[559],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6158, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6164, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6170, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[560],
        calls: &[
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_6180, 3),
            },
            Call {
                spawner: "StorySign",
                condition: "Always",
                args: [4779, 2],
                placement: Placement::Ints(0x0096_618c, 3),
            },
        ],
        check: "None",
    },
    Event {
        steps: &[561],
        calls: &[
            Call {
                spawner: "StoryFlag",
                condition: "Always",
                args: [683, 2],
                placement: Placement::Ints(0x0096_6198, 3),
            },
            Call {
                spawner: "StoryFlag",
                condition: "Always",
                args: [683, 2],
                placement: Placement::Ints(0x0096_61a4, 3),
            },
        ],
        check: "None",
    },
];

/// Writes the object tables.
pub(crate) fn write(image: &ExecutableImage, out: &mut String) -> Result<()> {
    for (item, doc, address) in TEMPLATES {
        write_template(image, item, doc, address, out)?;
    }
    for (item, doc, address, count) in SHORT_TABLES {
        let values = (0..count as u32)
            .map(|index| image.i16(address + 2 * index))
            .collect::<Result<Vec<_>>>()?;
        writeln!(
            out,
            "/// {doc}.\npub(crate) static {item}: [i16; {count}] = {values:?};\n"
        )?;
    }
    let velocities = (0..4u32)
        .map(|kind| {
            (0..3u32)
                .map(|axis| image.i32(ICICLE_VELOCITIES + 12 * kind + 4 * axis))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Icicle velocity per icicle kind in Q12 world units per tick.\npub(crate) static ICICLE_VELOCITIES: [[i32; 3]; 4] = {velocities:?};\n"
    )?;
    let rows = (0..4u32)
        .map(|set| {
            (0..4u32)
                .map(|row| {
                    (0..3u32)
                        .map(|axis| image.i16(TREE_ROWS + 0x18 * set + 6 * row + 2 * axis))
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Tree offsets of a tree row from the step origin in world units, by step modulo 4.\npub(crate) static TREE_ROWS: [[[i16; 3]; 4]; 4] = {rows:?};\n"
    )?;
    let stamps = (0..3u32)
        .map(|course| {
            (0..8u32)
                .map(|index| image.u32(STAMP_TIMES + 0x20 * course + 4 * index))
                .collect::<Result<Vec<_>>>()
        })
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// Time attack stamp limits per course in milliseconds: the stamp counts the limits at or below the time.\npub(crate) static STAMP_TIMES: [[u32; 8]; 3] = {stamps:?};\n"
    )?;
    write_events(image, "GOLD", "Gold Saucer", GOLD_EVENTS, 640, out)?;
    write_events(image, "STORY", "story", STORY_EVENTS, 601, out)?;
    Ok(())
}

/// Icicle velocities: three `i32` per icicle kind.
const ICICLE_VELOCITIES: u32 = 0x0096_5190;
/// Tree row offsets: four rows of three `i16` per set.
const TREE_ROWS: u32 = 0x0096_5468;
/// Stamp time limits: eight `u32` per course.
const STAMP_TIMES: u32 = 0x0092_6470;

/// Writes an object template.
fn write_template(
    image: &ExecutableImage,
    item: &str,
    doc: &str,
    address: u32,
    out: &mut String,
) -> Result<()> {
    let bytes = image.bytes(address, 0x48)?;
    let byte = |offset: usize| bytes.get(offset).copied().unwrap_or(0);
    let result = |offset: usize| match byte(offset) {
        0xff => Ok("HitResult::Pass".to_string()),
        0 => Ok("HitResult::Stop".to_string()),
        0x80 => Ok("HitResult::CrashBySpeed".to_string()),
        0x81 => Ok("HitResult::SlowCrash".to_string()),
        state => Ok::<_, anyhow::Error>(format!("HitResult::State({})", rider_state(state)?)),
    };
    let behaviour = image.u32(address + 0x34)?;
    let behaviour = if behaviour == 0 {
        "None".to_string()
    } else {
        let name = BEHAVIOURS
            .iter()
            .find(|(function, _)| *function == behaviour)
            .map(|(_, name)| *name)
            .with_context(|| format!("template {item} uses behaviour {behaviour:#x}"))?;
        format!("Some(Behaviour::{name})")
    };
    let params = (0..4u32)
        .map(|index| image.i32(address + 0x38 + 4 * index))
        .collect::<Result<Vec<_>>>()?;
    writeln!(
        out,
        "/// {doc}.\npub(crate) static {item}: Template = Template {{\n    model: {:#x},\n    attachment: {:#x},\n    shift: {},\n    draw_kind: {},\n    draw_param: {:#x},\n    radius: {},\n    height: {},\n    split: {},\n    results: [{}, {}, {}, {}],\n    rotation: [{}, {}, {}],\n    position: [{}, {}, {}],\n    rest: {},\n    behaviour: {behaviour},\n    params: {params:?},\n}};\n",
        image.u16(address)?,
        image.u16(address + 2)?,
        image.i16(address + 4)?,
        image.u32(address + 8)?,
        image.u32(address + 0xc)?,
        image.i16(address + 0x10)?,
        image.i16(address + 0x12)?,
        image.i16(address + 0x14)?,
        result(0x16)?,
        result(0x17)?,
        result(0x18)?,
        result(0x19)?,
        image.i16(address + 0x1a)?,
        image.i16(address + 0x1c)?,
        image.i16(address + 0x1e)?,
        image.i32(address + 0x22)?,
        image.i32(address + 0x26)?,
        image.i32(address + 0x2a)?,
        image.i32(address + 0x2e)?,
    )?;
    Ok(())
}

/// Writes the step events of a run and the event index per global step.
fn write_events(
    image: &ExecutableImage,
    prefix: &str,
    name: &str,
    events: &[Event],
    steps: usize,
    out: &mut String,
) -> Result<()> {
    let mut index = vec![0xffu8; steps];
    writeln!(
        out,
        "/// Step events of the {name} run.\npub(crate) static {prefix}_EVENTS: [StepEvent; {}] = [",
        events.len()
    )?;
    for (number, event) in events.iter().enumerate() {
        for step in event.steps {
            if let Some(slot) = index.get_mut(usize::from(*step)) {
                *slot = u8::try_from(number)?;
            }
        }
        writeln!(
            out,
            "    // Global steps {:?}.\n    StepEvent {{\n        spawns: &[",
            event.steps
        )?;
        for call in event.calls {
            let placement = match call.placement {
                Placement::None => "Placement::None".to_string(),
                Placement::Shorts(address, count) => {
                    let values = (0..count as u32)
                        .map(|index| image.i16(address + 2 * index))
                        .collect::<Result<Vec<_>>>()?;
                    format!("Placement::Shorts(&{values:?})")
                }
                Placement::Ints(address, count) => {
                    let values = (0..count as u32)
                        .map(|index| image.i32(address + 4 * index))
                        .collect::<Result<Vec<_>>>()?;
                    format!("Placement::Ints(&{values:?})")
                }
                Placement::Offset(offset) => format!("Placement::Offset({offset:?})"),
            };
            writeln!(
                out,
                "            Spawn {{\n                spawner: Spawner::{},\n                condition: Condition::{},\n                args: {:?},\n                placement: {placement},\n            }},",
                call.spawner, call.condition, call.args
            )?;
        }
        writeln!(
            out,
            "        ],\n        check: StepCheck::{},\n    }},",
            event.check
        )?;
    }
    writeln!(out, "];\n")?;
    writeln!(
        out,
        "/// Index into [`{prefix}_EVENTS`] per global step of the {name} run, `0xff` for none.\npub(crate) static {prefix}_EVENT_INDEX: [u8; {steps}] = {index:?};\n"
    )?;
    Ok(())
}
