//! Maps native field instructions to commands and their arguments.
//!
//! Each [`Spec`] binds a mnemonic to a command name and lists its
//! arguments. An argument reads one native field; a variable-capable
//! argument also names the bank selector nibble that marks a variable (see
//! [`super::memory`]). Several mnemonics can share a command name; the
//! `fixed` arguments of a spec select it, such as `wait=false` for `ANIME2`.
//! The decompiler writes a fixed argument always and leaves out an argument
//! whose value is its default. The `select` values of a spec are native
//! field values that select it when several forms share a mnemonic, such as
//! the operation of `AKAO`.
//!
//! A composite argument ([`Kind::Tuple`], [`Kind::Record`], [`Kind::Rgb8`],
//! [`Kind::Wide`]) reads several native fields; its `parts` are the
//! arguments of the fields.

/// Selects the nibble of a bank selector field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nibble {
    /// Bits 4 to 7.
    High,
    /// Bits 0 to 3.
    Low,
}

/// Lists the value kinds of arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An unsigned integer.
    Unsigned,
    /// A signed 16-bit integer.
    Signed,
    /// `true` (1) or `false` (0); other values stay integers.
    Bool,
    /// `true` (0) or `false` (1); other values stay integers.
    Inverted,
    /// One of the listed names, or an integer.
    Choice(&'static [(&'static str, u16)]),
    /// An entity name of the field.
    Entity,
    /// A text name of the field.
    Text,
    /// A model name of the field.
    Model,
    /// A clip of the entity's model: `model.clip`.
    Clip,
    /// A music slot of the field, by its `field.toml` name.
    Track,
    /// A party character, or `empty` for `0xff`.
    Character,
    /// A catalog asset ID of the named kind; the decompiler comments it with the asset name.
    Asset(&'static str),
    /// A 256-step angle; the argument is in degrees when exact, else `<twin>=` in steps.
    Angle(&'static str),
    /// Memory that the command writes; must be a variable.
    Destination,
    /// A field-local resource without configuration yet: `<prefix>N`.
    Generated(&'static str),
    /// A tuple `(a, b, ...)` of the parts.
    Tuple,
    /// A record `(name=value, ...)` of the parts.
    Record,
    /// A color `rgb8(r, g, b)` of three parts.
    Rgb8,
    /// A `u32` of two word parts or a `u24` of three byte parts, least significant first.
    Wide,
    /// `true` when the bits of the mask are set; the default is 1 for `true`.
    Bit(u16),
    /// `true` when the bits of the mask are clear; the default is 1 for `true`.
    NotBit(u16),
}

/// Describes an argument.
#[derive(Clone, Copy, Debug)]
pub struct Arg {
    /// Argument name.
    pub name: &'static str,
    /// Native field.
    pub field: &'static str,
    /// How the source writes the value and maps it to the native field.
    pub kind: Kind,
    /// Bank selector field and nibble of a variable-capable argument.
    pub bank: Option<(&'static str, Nibble)>,
    /// Native value that the source can leave out.
    pub default: Option<u16>,
    /// Arguments of the native fields of a composite argument; empty otherwise.
    pub parts: &'static [Arg],
}

/// Describes a command form.
pub struct Spec {
    /// Native mnemonic.
    pub mnemonic: &'static str,
    /// Dotted command name.
    pub name: &'static str,
    /// Arguments in source order.
    pub args: &'static [Arg],
    /// Arguments with a fixed source value that select this form.
    pub fixed: &'static [(&'static str, &'static str)],
    /// Native field values that select this form; the compiler writes them.
    pub select: &'static [(&'static str, u16)],
    /// Native fields that the game does not read in this form; the compiler writes 0.
    pub unread: &'static [&'static str],
    /// Inclusive ranges of native field values that select this form; the compiler checks them.
    pub within: &'static [(&'static str, u16, u16)],
}

impl Spec {
    /// Returns the form with native fields that the game does not read.
    const fn ignoring(self, unread: &'static [&'static str]) -> Self {
        Spec { unread, ..self }
    }

    /// Returns the form that native field values select.
    const fn selecting(self, select: &'static [(&'static str, u16)]) -> Self {
        Spec { select, ..self }
    }

    /// Returns the form for native field values in the inclusive ranges.
    const fn bounded(self, within: &'static [(&'static str, u16, u16)]) -> Self {
        Spec { within, ..self }
    }
}

/// Returns a literal argument.
const fn lit(name: &'static str, field: &'static str, kind: Kind) -> Arg {
    Arg {
        name,
        field,
        kind,
        bank: None,
        default: None,
        parts: &[],
    }
}

/// Returns a literal argument with a default.
const fn opt(name: &'static str, field: &'static str, kind: Kind, default: u16) -> Arg {
    Arg {
        name,
        field,
        kind,
        bank: None,
        default: Some(default),
        parts: &[],
    }
}

/// Returns a variable-capable argument.
const fn var(
    name: &'static str,
    field: &'static str,
    kind: Kind,
    bank: &'static str,
    nibble: Nibble,
) -> Arg {
    Arg {
        name,
        field,
        kind,
        bank: Some((bank, nibble)),
        default: None,
        parts: &[],
    }
}

/// Returns a variable-capable argument with a default.
const fn var_opt(
    name: &'static str,
    field: &'static str,
    kind: Kind,
    bank: &'static str,
    nibble: Nibble,
    default: u16,
) -> Arg {
    Arg {
        name,
        field,
        kind,
        bank: Some((bank, nibble)),
        default: Some(default),
        parts: &[],
    }
}

/// Returns a composite argument of the parts.
const fn group(name: &'static str, kind: Kind, parts: &'static [Arg]) -> Arg {
    Arg {
        name,
        field: "",
        kind,
        bank: None,
        default: None,
        parts,
    }
}

/// Returns a command form.
const fn spec(mnemonic: &'static str, name: &'static str, args: &'static [Arg]) -> Spec {
    Spec {
        mnemonic,
        name,
        args,
        fixed: &[],
        select: &[],
        unread: &[],
        within: &[],
    }
}

/// Returns a command form with fixed arguments.
const fn form(
    mnemonic: &'static str,
    name: &'static str,
    args: &'static [Arg],
    fixed: &'static [(&'static str, &'static str)],
) -> Spec {
    Spec {
        mnemonic,
        name,
        args,
        fixed,
        select: &[],
        unread: &[],
        within: &[],
    }
}

/// Returns a command form that native field values select.
const fn pick(
    mnemonic: &'static str,
    name: &'static str,
    args: &'static [Arg],
    select: &'static [(&'static str, u16)],
) -> Spec {
    Spec {
        mnemonic,
        name,
        args,
        fixed: &[],
        select,
        unread: &[],
        within: &[],
    }
}

use Kind::{
    Angle, Asset, Bit, Bool, Character, Choice, Clip, Destination, Entity, Generated, Inverted,
    Model, NotBit, Record, Rgb8, Signed, Text, Track, Tuple, Unsigned, Wide,
};
use Nibble::{High, Low};

/// Lists the parts of a gil amount: the low and the high word.
const GIL_AMOUNT: &[Arg] = &[
    var("low", "low", Unsigned, "banks", High),
    var("high", "high", Unsigned, "banks", Low),
];

/// Lists the parts of a materia AP value: the low, middle, and high byte.
const MATERIA_AP: &[Arg] = &[
    var("low", "ap_low", Unsigned, "banks1", Low),
    var("middle", "ap_middle", Unsigned, "banks2", High),
    var("high", "ap_high", Unsigned, "banks2", Low),
];

/// Lists the party member values of `party.set`: the characters, `empty` (`0xfe`), and `keep` (`0xff`).
const MEMBERS: &[(&str, u16)] = &[
    ("Cloud", 0),
    ("Barret", 1),
    ("Tifa", 2),
    ("Aerith", 3),
    ("RedXIII", 4),
    ("Yuffie", 5),
    ("CaitSith", 6),
    ("Vincent", 7),
    ("Cid", 8),
    ("YoungCloud", 9),
    ("Sephiroth", 10),
    ("empty", 0xfe),
    ("keep", 0xff),
];

/// Lists the fade modes by native fade type.
const FADE_MODE: &[(&str, u16)] = &[
    ("reveal", 1),
    ("cover", 2),
    ("reveal_add", 5),
    ("cover_add", 6),
    ("reveal_inverse", 7),
    ("cover_inverse", 8),
    ("reveal_inverse_add", 9),
    ("cover_inverse_add", 10),
];

/// Lists the tint blends by native fade type.
const TINT_BLEND: &[(&str, u16)] = &[("subtract", 11), ("multiply", 12)];

/// Lists the parts of a fade color.
const FADE_COLOR: &[Arg] = &[
    var("r", "r", Unsigned, "banks1", High),
    var("g", "g", Unsigned, "banks1", Low),
    var("b", "b", Unsigned, "banks2", Low),
];

/// Lists the parts of a tint color.
const TINT_COLOR: &[Arg] = &[
    var("r", "r", Unsigned, "banks1", High),
    var("g", "g", Unsigned, "banks1", Low),
    var("b", "b", Unsigned, "banks2", High),
];

/// Lists the X axis arguments of a screen shake.
const SHAKE_X: [Arg; 2] = [
    var("x_amplitude", "x_amplitude", Unsigned, "banks1", High),
    var("x_frames", "x_frames", Unsigned, "banks1", Low),
];

/// Lists the Y axis arguments of a screen shake.
const SHAKE_Y: [Arg; 2] = [
    var("y_amplitude", "y_amplitude", Unsigned, "banks2", High),
    var("y_frames", "y_frames", Unsigned, "banks2", Low),
];

/// Lists the native fields of the X axis of a screen shake.
const SHAKE_X_FIELDS: &[&str] = &["banks1", "x_amplitude", "x_frames"];

/// Lists the native fields of the Y axis of a screen shake.
const SHAKE_Y_FIELDS: &[&str] = &["banks2", "y_amplitude", "y_frames"];

/// Lists the battle mode switches of the low byte of the mode word.
///
/// Bits `0x02` timer, `0x04` preemptive, `0x08` no escape, `0x20` no
/// victory music, `0x40` arena, `0x80` no rewards.
const BATTLE_MODE: [Arg; 6] = [
    opt("preemptive", "flags1", Bit(0x04), 0),
    opt("escape", "flags1", NotBit(0x08), 1),
    opt("rewards", "flags1", NotBit(0x80), 1),
    opt("victory_music", "flags1", NotBit(0x20), 1),
    opt("arena", "flags1", Bit(0x40), 0),
    opt("timer", "flags1", Bit(0x02), 0),
];

/// Lists the minigames by native game type.
const MINIGAME: &[(&str, u16)] = &[
    ("bike", 0),
    ("chocobo_race", 1),
    ("snowboard", 2),
    ("condor", 3),
    ("submarine", 4),
    ("speed_square", 5),
    ("snowboard_saucer", 6),
];

/// Lists the name entry targets: the characters and `chocobo` (`0x64`).
const NAME_TARGET: &[(&str, u16)] = &[
    ("Cloud", 0),
    ("Barret", 1),
    ("Tifa", 2),
    ("Aerith", 3),
    ("RedXIII", 4),
    ("Yuffie", 5),
    ("CaitSith", 6),
    ("Vincent", 7),
    ("Cid", 8),
    ("YoungCloud", 9),
    ("Sephiroth", 10),
    ("chocobo", 0x64),
];

/// Lists the mastered materia categories.
const MATERIA_CATEGORY: &[(&str, u16)] =
    &[("magic", 0), ("summon", 1), ("command", 2), ("bahamut", 3)];

/// Lists the easing choices of camera and offset commands.
const EASING: &[(&str, u16)] = &[("instant", 0), ("linear", 1), ("cosine", 2)];

/// Lists the turn directions.
const DIRECTION: &[(&str, u16)] = &[("clockwise", 0), ("counterclockwise", 1), ("closest", 2)];

/// Lists the turn easings.
const TURN_EASING: &[(&str, u16)] = &[("linear", 1), ("cosine", 2)];

/// Lists the window styles.
const WINDOW_STYLE: &[(&str, u16)] = &[("normal", 0), ("borderless", 1), ("transparent", 2)];

/// Lists the window corners.
const CORNER: &[(&str, u16)] = &[
    ("top_left", 0),
    ("top_right", 1),
    ("bottom_left", 2),
    ("bottom_right", 3),
];

/// Lists the window special modes.
const SPECIAL_MODE: &[(&str, u16)] = &[("none", 0), ("clock", 1), ("number", 2)];

/// Lists the ladder directions.
const ADVANCE: &[(&str, u16)] = &[("down", 0), ("up", 1), ("left", 2), ("right", 3)];

/// Lists the movie camera switch values.
const MOVIE_CAMERA: &[(&str, u16)] = &[("true", 0), ("false", 1)];

/// Lists the sound pans.
const PAN: &[(&str, u16)] = &[("left", 0), ("center", 64), ("right", 127)];

/// Lists the animation actions of `CCANM`.
const ACTION: &[(&str, u16)] = &[("stand", 0), ("walk", 1), ("run", 2)];

/// Lists the background layers of `BGPDH` and `BGSCR`.
const LAYER: &[(&str, u16)] = &[("2", 2), ("3", 3)];

/// Lists the command forms.
pub const SPECS: &[Spec] = &[
    // Scheduling and values.
    spec("WAIT", "wait", &[lit("frames", "frames", Unsigned)]),
    spec(
        "RANDOM",
        "random.byte",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec("SIGNAL", "host.signal", &[lit("id", "id", Unsigned)]),
    spec(
        "QUERY",
        "host.query",
        &[
            lit("query", "query", Unsigned),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    spec(
        "RDMSD",
        "random.seed",
        &[var("value", "seed", Unsigned, "bank", Low)],
    ),
    spec(
        "2BYTE",
        "word.compose",
        &[
            var("into", "address", Destination, "banks1", High),
            var("low", "low", Unsigned, "banks1", Low),
            var("high", "high", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "SIN",
        "sine",
        &[
            var("angle", "angle", Signed, "banks1", High),
            var("scale", "scale", Signed, "banks1", Low),
            var("offset", "offset", Signed, "banks2", High),
            var("into", "into", Destination, "banks2", Low),
        ],
    ),
    spec(
        "COS",
        "cosine",
        &[
            var("angle", "angle", Signed, "banks1", High),
            var("scale", "scale", Signed, "banks1", Low),
            var("offset", "offset", Signed, "banks2", High),
            var("into", "into", Destination, "banks2", Low),
        ],
    ),
    // Models, interaction, and control.
    spec("CHAR", "model.bind", &[lit("model", "model", Model)]),
    spec(
        "PC",
        "character.bind",
        &[lit("character", "character", Character)],
    ),
    spec("VISI", "model.visible", &[lit("value", "value", Bool)]),
    spec(
        "SOLID",
        "collision.enabled",
        &[lit("value", "value", Inverted)],
    ),
    spec(
        "TLKON",
        "interaction.enabled",
        &[lit("value", "value", Inverted)],
    ),
    spec(
        "TALKR",
        "interaction.radius",
        &[var("value", "radius", Unsigned, "bank", Low)],
    ),
    form(
        "TLKR2",
        "interaction.radius",
        &[var("value", "radius", Unsigned, "bank", Low)],
        &[("width", "u16")],
    ),
    spec(
        "SLIDR",
        "collision.radius",
        &[var("value", "radius", Unsigned, "bank", Low)],
    ),
    spec("CC", "player.control", &[lit("entity", "entity", Entity)]),
    spec("UC", "player.enabled", &[lit("value", "value", Inverted)]),
    spec("SLIP", "movement.slip", &[lit("value", "value", Bool)]),
    spec("FCFIX", "facing.lock", &[lit("value", "value", Inverted)]),
    // Party and roster.
    spec(
        "PRTYE",
        "party.set",
        &[group(
            "members",
            Tuple,
            &[
                lit("first", "first", Choice(MEMBERS)),
                lit("second", "second", Choice(MEMBERS)),
                lit("third", "third", Choice(MEMBERS)),
            ],
        )],
    ),
    spec(
        "SPTYE",
        "party.set",
        &[group(
            "members",
            Tuple,
            &[
                var("first", "first", Choice(MEMBERS), "banks1", High),
                var("second", "second", Choice(MEMBERS), "banks1", Low),
                var("third", "third", Choice(MEMBERS), "banks2", High),
            ],
        )],
    ),
    spec(
        "GTPYE",
        "party.read",
        &[group(
            "into",
            Tuple,
            &[
                var("first", "first", Destination, "banks1", High),
                var("second", "second", Destination, "banks1", Low),
                var("third", "third", Destination, "banks2", High),
            ],
        )],
    ),
    spec(
        "SPLIT",
        "party.split",
        &[
            group(
                "first",
                Record,
                &[
                    var("x", "x1", Signed, "banks1", High),
                    var("y", "y1", Signed, "banks1", Low),
                    var("facing", "d1", Angle("facing_steps"), "banks2", High),
                ],
            ),
            group(
                "second",
                Record,
                &[
                    var("x", "x2", Signed, "banks2", Low),
                    var("y", "y2", Signed, "banks3", High),
                    var("facing", "d2", Angle("facing_steps"), "banks3", Low),
                ],
            ),
            lit("frames", "speed", Unsigned),
        ],
    ),
    spec(
        "PRTYP",
        "party.add",
        &[lit("character", "character", Character)],
    ),
    spec(
        "PRTYM",
        "party.remove",
        &[lit("character", "character", Character)],
    ),
    spec(
        "GETPC",
        "party.member.read",
        &[
            lit("party_slot", "party", Unsigned),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    spec(
        "MMBUD",
        "roster.available",
        &[
            lit("character", "character", Character),
            lit("value", "value", Bool),
        ],
    ),
    spec(
        "MMBLK",
        "roster.lock",
        &[lit("character", "character", Character)],
    ),
    spec(
        "MMBUK",
        "roster.unlock",
        &[lit("character", "character", Character)],
    ),
    spec("JOIN", "party.join", &[lit("frames", "speed", Unsigned)]),
    // Position and movement.
    spec(
        "XYZI",
        "place",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("z", "z", Signed, "banks2", High),
            var("triangle", "triangle", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "XYI",
        "place",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("triangle", "triangle", Unsigned, "banks2", High),
        ],
    ),
    spec(
        "XYZ",
        "place",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("z", "z", Signed, "banks2", High),
        ],
    ),
    spec(
        "AXYZI",
        "position.read",
        &[
            lit("entity", "entity", Entity),
            var("x", "x", Destination, "banks1", High),
            var("y", "y", Destination, "banks1", Low),
            var("z", "z", Destination, "banks2", High),
            var("triangle", "triangle", Destination, "banks2", Low),
        ],
    ),
    spec(
        "PXYZI",
        "position.read",
        &[
            lit("party_slot", "party", Unsigned),
            var("x", "x", Destination, "banks1", High),
            var("y", "y", Destination, "banks1", Low),
            var("z", "z", Destination, "banks2", High),
            var("triangle", "triangle", Destination, "banks2", Low),
        ],
    ),
    spec(
        "GETAXY",
        "position.read",
        &[
            lit("entity", "entity", Entity),
            var("x", "x", Destination, "banks", High),
            var("y", "y", Destination, "banks", Low),
        ],
    ),
    spec(
        "GETAI",
        "triangle.read",
        &[
            lit("entity", "entity", Entity),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    spec(
        "MOVE",
        "move",
        &[
            var("x", "x", Signed, "banks", High),
            var("y", "y", Signed, "banks", Low),
        ],
    ),
    form(
        "FMOVE",
        "move",
        &[
            var("x", "x", Signed, "banks", High),
            var("y", "y", Signed, "banks", Low),
        ],
        &[("animation", "keep")],
    ),
    form(
        "CMOVE",
        "move",
        &[
            var("x", "x", Signed, "banks", High),
            var("y", "y", Signed, "banks", Low),
        ],
        &[("animation", "keep"), ("facing", "keep")],
    ),
    spec("MOVA", "move", &[lit("entity", "entity", Entity)]),
    spec("PMOVA", "move", &[lit("party_slot", "party", Unsigned)]),
    spec(
        "MSPED",
        "move.speed",
        &[var("per_256_frames", "speed", Unsigned, "bank", Low)],
    ),
    spec(
        "JUMP",
        "jump",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("triangle", "triangle", Signed, "banks2", High),
            var("frames", "frames", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "LADER",
        "ladder",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("z", "z", Signed, "banks2", High),
            var("triangle", "triangle", Unsigned, "banks2", Low),
            lit("clip", "clip", Clip),
            lit("facing", "facing", Angle("facing_steps")),
            lit("advance", "advance", Choice(ADVANCE)),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
    ),
    spec(
        "OFST",
        "offset",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("z", "z", Signed, "banks2", High),
            lit("easing", "easing", Choice(EASING)),
            var("frames", "frames", Unsigned, "banks2", Low),
        ],
    ),
    spec("OFSTW", "offset.wait", &[]),
    // Facing.
    spec(
        "DIR",
        "face",
        &[var("angle", "facing", Angle("steps"), "bank", Low)],
    ),
    spec("DIRA", "face", &[lit("entity", "entity", Entity)]),
    spec("PDIRA", "face", &[lit("character", "character", Character)]),
    spec(
        "TURNGEN",
        "turn",
        &[
            var("angle", "facing", Angle("steps"), "bank", Low),
            lit("easing", "easing", Choice(TURN_EASING)),
            lit("frames", "frames", Unsigned),
            lit("direction", "direction", Choice(DIRECTION)),
        ],
    ),
    spec(
        "TURA",
        "turn",
        &[
            lit("entity", "entity", Entity),
            lit("frames", "frames", Unsigned),
            lit("direction", "direction", Choice(DIRECTION)),
        ],
    ),
    spec(
        "PTURA",
        "turn",
        &[
            lit("party_slot", "party", Unsigned),
            lit("frames", "frames", Unsigned),
            lit("direction", "direction", Choice(DIRECTION)),
        ],
    ),
    spec(
        "TURN",
        "turn.unwrapped",
        &[
            var("target", "target", Signed, "bank", Low),
            lit("frames", "frames", Unsigned),
            lit("easing", "easing", Choice(TURN_EASING)),
        ],
    ),
    spec("TURNW", "turn.wait", &[]),
    spec(
        "GETDIR",
        "facing.read",
        &[
            lit("entity", "entity", Entity),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    spec(
        "PGTDR",
        "facing.read",
        &[
            lit("party_slot", "party", Unsigned),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    // Animation.
    spec(
        "DFANM",
        "animation.loop",
        &[
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
    ),
    spec(
        "ANIME1",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
    ),
    form(
        "ANIME2",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("wait", "false")],
    ),
    form(
        "ANIM!1",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("completion", "hold")],
    ),
    form(
        "ANIM!2",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("completion", "hold"), ("wait", "false")],
    ),
    spec(
        "CANIM1",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            lit("first", "first", Unsigned),
            lit("last", "last", Unsigned),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
    ),
    form(
        "CANIM2",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            lit("first", "first", Unsigned),
            lit("last", "last", Unsigned),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("wait", "false")],
    ),
    form(
        "CANM!1",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            lit("first", "first", Unsigned),
            lit("last", "last", Unsigned),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("completion", "hold")],
    ),
    form(
        "CANM!2",
        "animation.play",
        &[
            lit("clip", "clip", Clip),
            lit("first", "first", Unsigned),
            lit("last", "last", Unsigned),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
        &[("completion", "hold"), ("wait", "false")],
    ),
    spec("ANIMW", "animation.wait", &[]),
    spec("ANIMB", "animation.stop", &[]),
    spec(
        "ASPED",
        "animation.base_rate",
        &[var("per_16_frames", "rate", Unsigned, "bank", Low)],
    ),
    spec(
        "CCANM",
        "animation.action",
        &[
            lit("action", "action", Choice(ACTION)),
            lit("clip", "clip", Clip),
            opt("slowdown", "slowdown", Unsigned, 1),
        ],
    ),
    // Dialogue and windows.
    spec(
        "WINDOW",
        "window.layout",
        &[
            lit("window", "window", Unsigned),
            lit("x", "x", Signed),
            lit("y", "y", Signed),
            lit("width", "width", Unsigned),
            lit("height", "height", Unsigned),
        ],
    ),
    spec(
        "WSIZW",
        "window.resize",
        &[
            lit("window", "window", Unsigned),
            lit("x", "x", Signed),
            lit("y", "y", Signed),
            lit("width", "width", Unsigned),
            lit("height", "height", Unsigned),
        ],
    ),
    spec(
        "WMOVE",
        "window.move",
        &[
            lit("window", "window", Unsigned),
            lit("x", "x", Signed),
            lit("y", "y", Signed),
        ],
    ),
    spec(
        "WMODE",
        "window.style",
        &[
            lit("window", "window", Unsigned),
            lit("style", "mode", Choice(WINDOW_STYLE)),
            opt("confirm", "closing", Inverted, 0),
        ],
    ),
    spec(
        "WREST",
        "window.reset",
        &[lit("window", "window", Unsigned)],
    ),
    spec(
        "WROW",
        "window.rows",
        &[
            lit("window", "window", Unsigned),
            lit("count", "rows", Unsigned),
        ],
    ),
    spec("WCLS", "window.close", &[lit("window", "window", Unsigned)]),
    form(
        "WCLSE",
        "window.close",
        &[lit("window", "window", Unsigned)],
        &[("wait", "false")],
    ),
    spec(
        "MESSAGE",
        "dialog.show",
        &[lit("window", "window", Unsigned), lit("text", "text", Text)],
    ),
    spec(
        "ASK",
        "dialog.choice",
        &[
            lit("window", "window", Unsigned),
            lit("text", "text", Text),
            lit("first", "first", Unsigned),
            lit("last", "last", Unsigned),
            var("into", "address", Destination, "bank", Low),
        ],
    ),
    spec(
        "MPARA",
        "dialog.parameter",
        &[
            lit("window", "window", Unsigned),
            var("index", "index", Unsigned, "banks", High),
            var("value", "value", Unsigned, "banks", Low),
        ],
    ),
    form(
        "MPRA2",
        "dialog.parameter",
        &[
            lit("window", "window", Unsigned),
            var("index", "index", Unsigned, "banks", High),
            var("value", "value", Unsigned, "banks", Low),
        ],
        &[("width", "u16")],
    ),
    spec(
        "WNUMB",
        "window.number",
        &[
            lit("window", "window", Unsigned),
            group(
                "value",
                Wide,
                &[
                    var("low", "low", Unsigned, "banks", High),
                    var("high", "high", Unsigned, "banks", Low),
                ],
            ),
            lit("digits", "digits", Unsigned),
        ],
    ),
    spec(
        "WSPCL",
        "window.special",
        &[
            lit("window", "window", Unsigned),
            lit("mode", "mode", Choice(SPECIAL_MODE)),
            lit("x", "x", Unsigned),
            lit("y", "y", Unsigned),
        ],
    ),
    spec(
        "STTIM",
        "timer.set",
        &[
            var("hours", "hours", Unsigned, "banks1", High),
            var("minutes", "minutes", Unsigned, "banks1", Low),
            var("seconds", "seconds", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "SWCOL",
        "window.color",
        &[
            var("corner", "corner", Choice(CORNER), "banks1", High),
            group(
                "color",
                Rgb8,
                &[
                    var("r", "r", Unsigned, "banks1", Low),
                    var("g", "g", Unsigned, "banks2", High),
                    var("b", "b", Unsigned, "banks2", Low),
                ],
            ),
        ],
    ),
    spec(
        "GWCOL",
        "window.color.read",
        &[
            var("corner", "corner", Choice(CORNER), "banks1", High),
            group(
                "into",
                Tuple,
                &[
                    var("r", "r", Destination, "banks1", Low),
                    var("g", "g", Destination, "banks2", High),
                    var("b", "b", Destination, "banks2", Low),
                ],
            ),
        ],
    ),
    // Inventory, gil, materia, and HP.
    spec(
        "STITM",
        "inventory.add",
        &[
            var("item", "item", Asset("item"), "banks", High),
            var("count", "count", Unsigned, "banks", Low),
        ],
    ),
    spec(
        "DLITM",
        "inventory.remove",
        &[
            var("item", "item", Asset("item"), "banks", High),
            var("count", "count", Unsigned, "banks", Low),
        ],
    ),
    spec(
        "CKITM",
        "inventory.count",
        &[
            var("item", "item", Asset("item"), "banks", High),
            var("into", "address", Destination, "banks", Low),
        ],
    ),
    spec(
        "SMTRA",
        "materia.add",
        &[
            var("materia", "materia", Asset("materia"), "banks1", High),
            group("ap", Wide, MATERIA_AP),
        ],
    ),
    spec(
        "DMTRA",
        "materia.remove",
        &[
            var("materia", "materia", Asset("materia"), "banks1", High),
            group("ap", Wide, MATERIA_AP),
            lit("count", "count", Unsigned),
        ],
    ),
    spec("GOLDU", "gil.add", &[group("amount", Wide, GIL_AMOUNT)]),
    spec("GOLDD", "gil.remove", &[group("amount", Wide, GIL_AMOUNT)]),
    spec(
        "CHGLD",
        "gil.read",
        &[group(
            "into",
            Wide,
            &[
                var("low", "low", Destination, "banks", High),
                var("high", "high", Destination, "banks", Low),
            ],
        )],
    ),
    spec(
        "HPUP",
        "party.hp.add",
        &[
            lit("party_slot", "party", Unsigned),
            var("amount", "amount", Unsigned, "bank", Low),
        ],
    ),
    spec(
        "HPDWN",
        "party.hp.remove",
        &[
            lit("party_slot", "party", Unsigned),
            var("amount", "amount", Unsigned, "bank", Low),
        ],
    ),
    spec(
        "MPUP",
        "party.mp.add",
        &[
            lit("party_slot", "party", Unsigned),
            var("amount", "amount", Unsigned, "bank", Low),
        ],
    ),
    spec(
        "MPDWN",
        "party.mp.remove",
        &[
            lit("party_slot", "party", Unsigned),
            var("amount", "amount", Unsigned, "bank", Low),
        ],
    ),
    spec("HMPMAX1", "party.restore", &[]),
    form("HMPMAX2", "party.restore", &[], &[("form", "2")]),
    form("HMPMAX3", "party.restore", &[], &[("form", "3")]),
    spec("MHMMX", "characters.restore", &[]),
    // Camera and screen.
    spec("SCRCC", "camera.player", &[]),
    pick("SHAKE", "camera.shake.stop", &[], &[("type", 0)]).ignoring(&[
        "banks1",
        "x_amplitude",
        "x_frames",
        "banks2",
        "y_amplitude",
        "y_frames",
    ]),
    pick("SHAKE", "camera.shake", &SHAKE_X, &[("type", 1)]).ignoring(SHAKE_Y_FIELDS),
    pick("SHAKE", "camera.shake", &SHAKE_Y, &[("type", 2)]).ignoring(SHAKE_X_FIELDS),
    pick(
        "SHAKE",
        "camera.shake",
        &[SHAKE_X[0], SHAKE_X[1], SHAKE_Y[0], SHAKE_Y[1]],
        &[("type", 3)],
    ),
    pick("FADE", "fade.black", &[], &[("type", 4), ("step", 1)]),
    spec(
        "FADE",
        "fade",
        &[
            group("color", Rgb8, FADE_COLOR),
            lit("mode", "type", Choice(FADE_MODE)),
            lit("step", "step", Unsigned),
            opt("progress", "progress", Unsigned, 0),
        ],
    ),
    pick("NFADE", "fade.clear", &[], &[("type", 0)]).ignoring(&["banks2", "frames"]),
    spec(
        "NFADE",
        "fade.tint",
        &[
            group("color", Rgb8, TINT_COLOR),
            lit("blend", "type", Choice(TINT_BLEND)),
            var("frames", "frames", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "SCRLA",
        "camera.center",
        &[
            lit("entity", "entity", Entity),
            lit("easing", "easing", Choice(EASING)),
            var("frames", "frames", Unsigned, "bank", Low),
        ],
    ),
    spec(
        "SCRLP",
        "camera.center",
        &[
            lit("party_slot", "party", Unsigned),
            lit("easing", "easing", Choice(EASING)),
            var("frames", "frames", Unsigned, "bank", Low),
        ],
    ),
    form(
        "SCRLC",
        "camera.center",
        &[
            lit("easing", "easing", Choice(EASING)),
            var("frames", "frames", Unsigned, "bank", Low),
        ],
        &[("player", "true")],
    ),
    form(
        "SCR2D",
        "camera.scroll",
        &[
            var("x", "x", Signed, "banks", High),
            var("y", "y", Signed, "banks", Low),
        ],
        &[("easing", "instant")],
    ),
    form(
        "SCR2DC",
        "camera.scroll",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("frames", "frames", Unsigned, "banks2", Low),
        ],
        &[("easing", "cosine")],
    ),
    form(
        "SCR2DL",
        "camera.scroll",
        &[
            var("x", "x", Signed, "banks1", High),
            var("y", "y", Signed, "banks1", Low),
            var("frames", "frames", Unsigned, "banks2", Low),
        ],
        &[("easing", "linear")],
    ),
    spec("SCRLW", "camera.wait", &[]),
    spec(
        "VWOFT",
        "camera.height",
        &[
            var("offset", "offset", Signed, "banks", High),
            lit("easing", "easing", Choice(EASING)),
            var("frames", "frames", Unsigned, "banks", Low),
        ],
    ),
    spec("FADEW", "fade.wait", &[]),
    spec("MPDSP", "map.visible", &[lit("value", "value", Inverted)]),
    // Backgrounds and palettes.
    spec(
        "BGON",
        "background.show",
        &[
            var("state", "state", Generated("state"), "banks", High),
            var("bit", "bit", Unsigned, "banks", Low),
        ],
    ),
    spec(
        "BGOFF",
        "background.hide",
        &[
            var("state", "state", Generated("state"), "banks", High),
            var("bit", "bit", Unsigned, "banks", Low),
        ],
    ),
    form(
        "BGROL",
        "background.rotate",
        &[var("state", "state", Generated("state"), "bank", Low)],
        &[("direction", "left")],
    ),
    form(
        "BGROL2",
        "background.rotate",
        &[var("state", "state", Generated("state"), "bank", Low)],
        &[("direction", "right")],
    ),
    spec(
        "BGCLR",
        "background.clear",
        &[var("state", "state", Generated("state"), "bank", Low)],
    ),
    spec(
        "BGSCR",
        "background.scroll",
        &[
            lit("layer", "layer", Choice(LAYER)),
            var("x", "x", Signed, "banks", High),
            var("y", "y", Signed, "banks", Low),
        ],
    ),
    spec(
        "BGPDH",
        "background.depth",
        &[
            lit("layer", "layer", Choice(LAYER)),
            var("value", "depth", Signed, "bank", High),
        ],
    ),
    spec(
        "BGMOVIE",
        "background.movie",
        &[lit("value", "value", Bool)],
    ),
    spec(
        "STPAL",
        "palette.store",
        &[
            var("source", "source", Generated("palette"), "banks", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks",
                Low,
            ),
            lit("count", "count", Unsigned),
        ],
    ),
    spec(
        "LDPAL",
        "palette.load",
        &[
            var("source", "source", Generated("palette"), "banks", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks",
                Low,
            ),
            lit("count", "count", Unsigned),
        ],
    ),
    spec(
        "CPPAL",
        "palette.copy",
        &[
            var("source", "source", Generated("palette"), "banks", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks",
                Low,
            ),
            lit("count", "count", Unsigned),
        ],
    ),
    form(
        "STPLS",
        "palette.store",
        &[
            lit("source", "source", Generated("palette")),
            lit("destination", "destination", Generated("palette")),
            lit("first", "first", Unsigned),
            lit("count", "count", Unsigned),
        ],
        &[("form", "range")],
    ),
    form(
        "LDPLS",
        "palette.load",
        &[
            lit("source", "source", Generated("palette")),
            lit("destination", "destination", Generated("palette")),
            lit("first", "first", Unsigned),
            lit("count", "count", Unsigned),
        ],
        &[("form", "range")],
    ),
    form(
        "CPPAL2",
        "palette.copy",
        &[
            lit("source", "source", Generated("palette")),
            lit("destination", "destination", Generated("palette")),
            var("source_first", "source_first", Unsigned, "banks1", High),
            var(
                "destination_first",
                "destination_first",
                Unsigned,
                "banks1",
                Low,
            ),
            var("count", "count", Unsigned, "banks2", Low),
        ],
        &[("form", "range")],
    ),
    spec(
        "RTPAL",
        "palette.cycle",
        &[
            var("source", "source", Generated("palette"), "banks1", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks1",
                Low,
            ),
            lit("pivot", "pivot", Unsigned),
            var("last", "last", Unsigned, "banks2", Low),
        ],
    ),
    spec(
        "ADPAL",
        "palette.add",
        &[
            var("source", "source", Generated("palette"), "banks1", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks1",
                Low,
            ),
            var("b", "b", Signed, "banks2", High),
            var("g", "g", Signed, "banks2", Low),
            var("r", "r", Signed, "banks3", High),
            lit("count", "count", Unsigned),
        ],
    ),
    form(
        "ADPAL2",
        "palette.add",
        &[
            lit("source", "source", Generated("palette")),
            lit("destination", "destination", Generated("palette")),
            var("first", "first", Unsigned, "banks1", High),
            var("b", "b", Signed, "banks1", Low),
            var("g", "g", Signed, "banks2", High),
            var("r", "r", Signed, "banks2", Low),
            var("count", "count", Unsigned, "banks3", Low),
        ],
        &[("form", "range")],
    ),
    spec(
        "MPPAL2",
        "palette.multiply",
        &[
            var("source", "source", Generated("palette"), "banks1", High),
            var(
                "destination",
                "destination",
                Generated("palette"),
                "banks1",
                Low,
            ),
            var("b", "b", Unsigned, "banks2", High),
            var("g", "g", Unsigned, "banks2", Low),
            var("r", "r", Unsigned, "banks3", High),
            lit("count", "count", Unsigned),
        ],
    ),
    form(
        "MPPAL",
        "palette.multiply",
        &[
            lit("source", "source", Generated("palette")),
            lit("destination", "destination", Generated("palette")),
            var("first", "first", Unsigned, "banks1", High),
            var("b", "b", Unsigned, "banks1", Low),
            var("g", "g", Unsigned, "banks2", High),
            var("r", "r", Unsigned, "banks2", Low),
            var("count", "count", Unsigned, "banks3", Low),
        ],
        &[("form", "range")],
    ),
    // Model appearance.
    spec("BLINK", "eyes.blink", &[lit("value", "value", Inverted)]),
    spec("KAWAIW", "model.visuals.wait", &[]),
    // Music and sound.
    spec("MUSIC", "music.play", &[lit("track", "track", Track)]),
    form(
        "MUSVT",
        "music.play",
        &[lit("track", "track", Track)],
        &[("previous", "keep")],
    ),
    // `CMUSC` sends a driver command with the song of a music slot. Command
    // `0x14` reads only the song, like `MUSVT`; `0x18` also reads `p1`.
    form(
        "CMUSC",
        "music.play",
        &[lit("track", "track", Track)],
        &[("previous", "keep")],
    )
    .selecting(&[("command", 0x14)])
    .ignoring(&["banks", "p1", "p2"]),
    pick(
        "CMUSC",
        "music.crossfade",
        &[
            lit("track", "track", Track),
            var("audio_ticks", "p1", Unsigned, "banks", High),
        ],
        &[("command", 0x18)],
    )
    .ignoring(&["p2"]),
    spec("BMUSC", "music.battle", &[lit("track", "track", Track)]),
    spec(
        "FMUSC",
        "music.after_battle",
        &[lit("track", "track", Track)],
    ),
    spec("MULCK", "music.lock", &[lit("value", "value", Bool)]),
    spec(
        "CHMST",
        "music.playing",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec(
        "SOUND",
        "sound.play",
        &[
            var("sound", "sound", Asset("sound"), "banks", High),
            var_opt("pan", "pan", Choice(PAN), "banks", Low, 64),
        ],
    ),
    // Sound driver commands. The operation selects the command; the game
    // reads only the parameters that the command uses.
    form(
        "AKAO",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0x28)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0x28)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0x29)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0x29)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0x2A)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0x2A)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0x2B)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0x2B)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x20)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "sound.play",
        &[
            var("sound", "p2", Asset("sound"), "banks1", Low),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x20)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x21)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO2",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x21)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                    var("third", "p4", Asset("sound"), "banks2", Low),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x22)],
    )
    .ignoring(&["p5", "banks3"]),
    pick(
        "AKAO2",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                    var("third", "p4", Asset("sound"), "banks2", Low),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x22)],
    )
    .ignoring(&["p5", "banks3"]),
    pick(
        "AKAO",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                    var("third", "p4", Asset("sound"), "banks2", Low),
                    var("fourth", "p5", Asset("sound"), "banks3", Low),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x23)],
    ),
    pick(
        "AKAO2",
        "sound.play_group",
        &[
            group(
                "sounds",
                Tuple,
                &[
                    var("first", "p2", Asset("sound"), "banks1", Low),
                    var("second", "p3", Asset("sound"), "banks2", High),
                    var("third", "p4", Asset("sound"), "banks2", Low),
                    var("fourth", "p5", Asset("sound"), "banks3", Low),
                ],
            ),
            var_opt("pan", "p1", Choice(PAN), "banks1", High, 64),
        ],
        &[("operation", 0x23)],
    ),
    pick(
        "AKAO",
        "sound.menu",
        &[var("sound", "p1", Asset("sound"), "banks1", High)],
        &[("operation", 0x30)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "sound.menu",
        &[var("sound", "p1", Asset("sound"), "banks1", High)],
        &[("operation", 0x30)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA0)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA0)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA1)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA1)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xA2)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xA2)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xA3)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xA3)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xB8)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xB8)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA4)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA4)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA5)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA5)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xA6)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xA6)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xA7)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xA7)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xB9)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xB9)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA8)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xA8)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA9)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xA9)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xAA)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xAA)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xAB)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xAB)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBA)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBA)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xAC)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xAC)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xAD)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xAD)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xAE)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xAE)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xAF)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xAF)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBB)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.pan.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBB)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xB0)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xB0)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xB1)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xB1)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xB2)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xB2)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xB3)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xB3)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBC)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBC)])
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xB4)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "1")],
    )
    .selecting(&[("operation", 0xB4)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xB5)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "2")],
    )
    .selecting(&[("operation", 0xB5)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xB6)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "3")],
    )
    .selecting(&[("operation", 0xB6)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xB7)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "4")],
    )
    .selecting(&[("operation", 0xB7)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBD)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    form(
        "AKAO2",
        "sound.tempo.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("channel", "all")],
    )
    .selecting(&[("operation", 0xBD)])
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick("AKAO", "audio.resume", &[], &[("operation", 0x98)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "audio.resume", &[], &[("operation", 0x98)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "audio.pause", &[], &[("operation", 0x99)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "audio.pause", &[], &[("operation", 0x99)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "music.resume", &[], &[("operation", 0x9A)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "music.resume", &[], &[("operation", 0x9A)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "music.pause", &[], &[("operation", 0x9B)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "music.pause", &[], &[("operation", 0x9B)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "sound.resume", &[], &[("operation", 0x9C)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "sound.resume", &[], &[("operation", 0x9C)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "sound.pause", &[], &[("operation", 0x9D)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "sound.pause", &[], &[("operation", 0x9D)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO", "music.stop", &[], &[("operation", 0xF0)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "music.stop", &[], &[("operation", 0xF0)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick(
        "AKAO",
        "music.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("operation", 0xC0)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "music.volume",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("operation", 0xC0)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "music.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("operation", 0xC1)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "music.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("operation", 0xC1)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "music.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("from", "p2", Unsigned, "banks1", Low),
            var("target", "p3", Unsigned, "banks2", High),
        ],
        &[("operation", 0xC2)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO2",
        "music.volume.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("from", "p2", Unsigned, "banks1", Low),
            var("target", "p3", Unsigned, "banks2", High),
        ],
        &[("operation", 0xC2)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO",
        "music.balance",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("operation", 0xC8)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "music.balance",
        &[var("value", "p1", Unsigned, "banks1", High)],
        &[("operation", 0xC8)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "music.balance.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("operation", 0xC9)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "music.balance.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("target", "p2", Unsigned, "banks1", Low),
        ],
        &[("operation", 0xC9)],
    )
    .ignoring(&["p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO",
        "music.balance.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("from", "p2", Unsigned, "banks1", Low),
            var("target", "p3", Unsigned, "banks2", High),
        ],
        &[("operation", 0xCA)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO2",
        "music.balance.fade",
        &[
            var("audio_ticks", "p1", Unsigned, "banks1", High),
            var("from", "p2", Unsigned, "banks1", Low),
            var("target", "p3", Unsigned, "banks2", High),
        ],
        &[("operation", 0xCA)],
    )
    .ignoring(&["p4", "p5", "banks3"]),
    pick(
        "AKAO",
        "audio.nop",
        &[var_opt("value", "p1", Unsigned, "banks1", High, 0)],
        &[("operation", 0xDA)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick(
        "AKAO2",
        "audio.nop",
        &[var_opt("value", "p1", Unsigned, "banks1", High, 0)],
        &[("operation", 0xDA)],
    )
    .ignoring(&["p2", "p3", "p4", "p5", "banks2", "banks3"]),
    pick("AKAO", "audio.nop", &[], &[("operation", 0xE4)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    pick("AKAO2", "audio.nop", &[], &[("operation", 0xE4)])
        .ignoring(&["p1", "p2", "p3", "p4", "p5", "banks1", "banks2", "banks3"]),
    // Map list ids 1 to 64 are world map arrivals.
    spec(
        "MAPJUMP",
        "world.enter",
        &[lit("arrival", "field", Unsigned)],
    )
    .bounded(&[("field", 1, 64)]),
    spec(
        "MAPJUMP",
        "field.enter",
        &[
            lit("field", "field", Asset("field")),
            lit("x", "x", Signed),
            lit("y", "y", Signed),
            lit("triangle", "triangle", Signed),
            lit("facing", "facing", Angle("facing_steps")),
        ],
    )
    .bounded(&[("field", 65, 0xffff)]),
    spec(
        "MINIGAME",
        "minigame.start",
        &[
            lit("game", "game", Choice(MINIGAME)),
            group(
                "return",
                Record,
                &[
                    lit("field", "field", Asset("field")),
                    lit("x", "x", Signed),
                    lit("y", "y", Signed),
                    lit("triangle", "triangle", Unsigned),
                    lit("facing", "value", Angle("facing_steps")),
                ],
            ),
        ],
    ),
    // Battles and movies.
    spec(
        "BTLMD",
        "battle.mode",
        &[
            BATTLE_MODE[0],
            BATTLE_MODE[1],
            BATTLE_MODE[2],
            BATTLE_MODE[3],
            BATTLE_MODE[4],
            BATTLE_MODE[5],
            opt("game_over", "flags2", Inverted, 0),
        ],
    ),
    // The high byte of the mode word holds `0x100`, no victory pose.
    spec(
        "BTMD2",
        "battle.mode",
        &[
            BATTLE_MODE[0],
            BATTLE_MODE[1],
            BATTLE_MODE[2],
            BATTLE_MODE[3],
            BATTLE_MODE[4],
            BATTLE_MODE[5],
            opt("victory_pose", "flags2", NotBit(0x01), 1),
            opt("game_over", "flags3", Inverted, 0),
        ],
    )
    .ignoring(&["flags4"]),
    spec(
        "BATTLE",
        "battle.start",
        &[var(
            "formation",
            "formation",
            Asset("formation"),
            "bank",
            Low,
        )],
    ),
    spec(
        "BTRLD",
        "battle.result",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec(
        "BTLON",
        "battle.encounters",
        &[lit("value", "value", Inverted)],
    ),
    spec(
        "BTLTB",
        "battle.table",
        &[lit("table", "table", Generated("table"))],
    ),
    spec(
        "PMVIE",
        "movie.prepare",
        &[lit("movie", "movie", Asset("movie"))],
    ),
    spec("MOVIE", "movie.play", &[]),
    spec(
        "MVIEF",
        "movie.frame",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec(
        "MVCAM",
        "movie.camera",
        &[lit("value", "value", Choice(MOVIE_CAMERA))],
    ),
    // Fields, exits, and trigger lines.
    spec(
        "PMJMP",
        "field.preload",
        &[lit("field", "field", Asset("field"))],
    ),
    spec("PMJMP2", "field.preload.wait", &[]),
    spec(
        "LSTMP",
        "field.previous",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec("MPJPO", "exit.enabled", &[lit("value", "value", Inverted)]),
    spec(
        "IDLCK",
        "triangle.lock",
        &[
            lit("triangle", "triangle", Unsigned),
            lit("value", "value", Bool),
        ],
    ),
    spec(
        "LINE",
        "line.set",
        &[
            lit("x1", "x1", Signed),
            lit("y1", "y1", Signed),
            lit("z1", "z1", Signed),
            lit("x2", "x2", Signed),
            lit("y2", "y2", Signed),
            lit("z2", "z2", Signed),
        ],
    ),
    form(
        "SLINE",
        "line.set",
        &[
            var("x1", "x1", Signed, "banks1", High),
            var("y1", "y1", Signed, "banks1", Low),
            var("z1", "z1", Signed, "banks2", High),
            var("x2", "x2", Signed, "banks2", Low),
            var("y2", "y2", Signed, "banks3", High),
            var("z2", "z2", Signed, "banks3", Low),
        ],
        &[("form", "variables")],
    ),
    spec("LINON", "line.enabled", &[lit("value", "value", Bool)]),
    spec("DSKCG", "game.disc", &[lit("value", "disc", Unsigned)]),
    // Menus, tutorials, and settings.
    spec("MENU2", "menu.enabled", &[lit("value", "value", Inverted)]),
    form("MENU", "menu.open", &[], &[("screen", "credits")]).selecting(&[("menu", 0x05)]),
    form(
        "MENU",
        "menu.open",
        &[lit("character", "parameter", Choice(NAME_TARGET))],
        &[("screen", "name")],
    )
    .selecting(&[("menu", 0x06)]),
    form(
        "MENU",
        "menu.open",
        &[opt("mode", "parameter", Unsigned, 0)],
        &[("screen", "party_select")],
    )
    .selecting(&[("menu", 0x07)]),
    form(
        "MENU",
        "menu.open",
        &[lit("shop", "parameter", Asset("shop"))],
        &[("screen", "shop")],
    )
    .selecting(&[("menu", 0x08)]),
    form("MENU", "menu.open", &[], &[("screen", "main")]).selecting(&[("menu", 0x09)]),
    form("MENU", "menu.open", &[], &[("screen", "save")]).selecting(&[("menu", 0x0E)]),
    pick("MENU", "materia.yuffie_steal", &[], &[("menu", 0x0F)]),
    pick("MENU", "materia.yuffie_return", &[], &[("menu", 0x10)]),
    pick(
        "MENU",
        "loadout.return",
        &[lit("character", "parameter", Character)],
        &[("menu", 0x11)],
    ),
    pick("MENU", "loadout.store_cloud", &[], &[("menu", 0x12)]),
    pick("MENU", "loadout.restore_cloud", &[], &[("menu", 0x13)]),
    pick("MENU", "movie.stop", &[], &[("menu", 0x14)]),
    // The bike helper takes no parameter.
    pick("MENU", "party.bike_damage", &[], &[("menu", 0x15)]).ignoring(&["bank", "parameter"]),
    pick(
        "MENU",
        "materia.check_mastered",
        &[lit("category", "parameter", Choice(MATERIA_CATEGORY))],
        &[("menu", 0x16)],
    ),
    pick(
        "MENU",
        "materia.give_master",
        &[lit("category", "parameter", Choice(MATERIA_CATEGORY))],
        &[("menu", 0x17)],
    ),
    pick("MENU", "levels.cache", &[], &[("menu", 0x18)]),
    pick("MENU", "menu.sync", &[], &[("menu", 0x19)]),
    spec(
        "TUTOR",
        "tutorial.start",
        &[lit("tutorial", "tutorial", Asset("tutorial"))],
    ),
    spec("GAMEOVER", "game.over", &[]),
    spec("MPNAM", "field.name", &[lit("text", "text", Text)]),
    spec(
        "SPCNM",
        "character.name",
        &[
            lit("character", "character", Character),
            lit("text", "text", Text),
        ],
    ),
    spec(
        "SMSPD",
        "text.speed",
        &[var("value", "address", Unsigned, "bank", Low)],
    ),
    spec(
        "GMSPD",
        "text.speed.read",
        &[var("into", "address", Destination, "bank", Low)],
    ),
    spec("ARROW", "player.marker", &[lit("value", "value", Inverted)]),
    spec("BTLLCK", "battle.lock", &[lit("value", "value", Bool)]),
    spec("MVLCK", "movie.skip", &[lit("value", "value", Inverted)]),
    spec("RSGLB", "game.reset_globals", &[]),
    spec("CLITM", "inventory.clear", &[]),
    spec("FLITM", "inventory.fill", &[]),
    spec("FLMAT", "materia.fill", &[]),
    spec("NOP", "nop", &[]),
];

/// Returns the forms of a mnemonic.
pub fn by_mnemonic(mnemonic: &str) -> impl Iterator<Item = &'static Spec> + '_ {
    SPECS.iter().filter(move |spec| spec.mnemonic == mnemonic)
}

/// Returns the forms of a command name.
pub fn by_name(name: &str) -> impl Iterator<Item = &'static Spec> + '_ {
    SPECS.iter().filter(move |spec| spec.name == name)
}
