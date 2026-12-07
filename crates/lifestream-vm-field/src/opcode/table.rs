//! Lists the byte layout of the field instructions.
//!
//! Each opcode has its byte, its native mnemonic and its operands as named
//! fields of 1 or 2 bytes, little-endian, in byte order. The table is the
//! reference for opcode bytes, mnemonics and instruction sizes;
//! [`FieldOpcode`](super::FieldOpcode) decodes the same bytes into typed
//! operands, and the `test2` compiler encodes and decodes instructions with
//! it. Two opcodes have another shape and no row in [`OPCODES`]:
//!
//! | Opcode | Shape |
//! | --- | --- |
//! | `0x0F` (`SPECIAL`) | A sub-opcode byte selects a row of [`SPECIALS`] |
//! | `0x28` (`KAWAI`) | A length byte (the instruction length), a sub-opcode byte, then `length - 3` payload bytes |
//!
//! [`KAWAI`] names the length-prefixed opcode without fields. Unused opcode
//! bytes have no row. `SIGNAL` (`0x1A`) and `QUERY` (`0x1B`) are Lifestream
//! opcodes on bytes that the original game does not use; only Lifestream
//! patches contain them.

/// Describes an opcode: byte, mnemonic, and operand fields with their byte widths.
pub struct Opcode {
    /// Opcode byte.
    pub byte: u8,
    /// Native mnemonic.
    pub mnemonic: &'static str,
    /// Operand fields in byte order: name and width (1 or 2 bytes).
    pub fields: &'static [(&'static str, u8)],
}

/// Shortens the opcode rows.
const fn op(byte: u8, mnemonic: &'static str, fields: &'static [(&'static str, u8)]) -> Opcode {
    Opcode {
        byte,
        mnemonic,
        fields,
    }
}

/// Lists the opcodes other than `SPECIAL` and `KAWAI`; unused bytes have no row.
pub const OPCODES: &[Opcode] = &[
    op(0x00, "RET", &[]),
    op(0x01, "REQ", &[("entity", 1), ("priority", 1)]),
    op(0x02, "REQSW", &[("entity", 1), ("priority", 1)]),
    op(0x03, "REQEW", &[("entity", 1), ("priority", 1)]),
    op(0x04, "PREQ", &[("party", 1), ("priority", 1)]),
    op(0x05, "PRQSW", &[("party", 1), ("priority", 1)]),
    op(0x06, "PRQEW", &[("party", 1), ("priority", 1)]),
    op(0x07, "RETTO", &[("priority", 1)]),
    op(0x08, "JOIN", &[("speed", 1)]),
    op(
        0x09,
        "SPLIT",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("x1", 2),
            ("y1", 2),
            ("d1", 1),
            ("x2", 2),
            ("y2", 2),
            ("d2", 1),
            ("speed", 1),
        ],
    ),
    op(
        0x0A,
        "SPTYE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("first", 1),
            ("second", 1),
            ("third", 1),
        ],
    ),
    op(
        0x0B,
        "GTPYE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("first", 1),
            ("second", 1),
            ("third", 1),
        ],
    ),
    op(0x0E, "DSKCG", &[("disc", 1)]),
    op(0x10, "JMPF", &[("distance", 1)]),
    op(0x11, "JMPFL", &[("distance", 2)]),
    op(0x12, "JMPB", &[("distance", 1)]),
    op(0x13, "JMPBL", &[("distance", 2)]),
    op(
        0x14,
        "IFUB",
        &[
            ("banks", 1),
            ("left", 1),
            ("right", 1),
            ("comparison", 1),
            ("jump", 1),
        ],
    ),
    op(
        0x15,
        "IFUBL",
        &[
            ("banks", 1),
            ("left", 1),
            ("right", 1),
            ("comparison", 1),
            ("jump", 2),
        ],
    ),
    op(
        0x16,
        "IFSW",
        &[
            ("banks", 1),
            ("left", 2),
            ("right", 2),
            ("comparison", 1),
            ("jump", 1),
        ],
    ),
    op(
        0x17,
        "IFSWL",
        &[
            ("banks", 1),
            ("left", 2),
            ("right", 2),
            ("comparison", 1),
            ("jump", 2),
        ],
    ),
    op(
        0x18,
        "IFUW",
        &[
            ("banks", 1),
            ("left", 2),
            ("right", 2),
            ("comparison", 1),
            ("jump", 1),
        ],
    ),
    op(
        0x19,
        "IFUWL",
        &[
            ("banks", 1),
            ("left", 2),
            ("right", 2),
            ("comparison", 1),
            ("jump", 2),
        ],
    ),
    op(0x1A, "SIGNAL", &[("id", 2)]),
    op(0x1B, "QUERY", &[("bank", 1), ("address", 1), ("query", 2)]),
    op(
        0x20,
        "MINIGAME",
        &[
            ("field", 2),
            ("x", 2),
            ("y", 2),
            ("triangle", 2),
            ("value", 1),
            ("game", 1),
        ],
    ),
    op(0x21, "TUTOR", &[("tutorial", 1)]),
    op(
        0x22,
        "BTMD2",
        &[("flags1", 1), ("flags2", 1), ("flags3", 1), ("flags4", 1)],
    ),
    op(0x23, "BTRLD", &[("bank", 1), ("address", 1)]),
    op(0x24, "WAIT", &[("frames", 2)]),
    op(
        0x25,
        "NFADE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("type", 1),
            ("r", 1),
            ("g", 1),
            ("b", 1),
            ("frames", 2),
        ],
    ),
    op(0x26, "BLINK", &[("value", 1)]),
    op(0x27, "BGMOVIE", &[("value", 1)]),
    op(0x29, "KAWAIW", &[]),
    op(0x2A, "PMOVA", &[("party", 1)]),
    op(0x2B, "SLIP", &[("value", 1)]),
    op(0x2C, "BGPDH", &[("bank", 1), ("layer", 1), ("depth", 2)]),
    op(
        0x2D,
        "BGSCR",
        &[("banks", 1), ("layer", 1), ("x", 2), ("y", 2)],
    ),
    op(0x2E, "WCLS", &[("window", 1)]),
    op(
        0x2F,
        "WSIZW",
        &[
            ("window", 1),
            ("x", 2),
            ("y", 2),
            ("width", 2),
            ("height", 2),
        ],
    ),
    op(0x30, "IFKEY", &[("keys", 2), ("jump", 1)]),
    op(0x31, "IFKEYON", &[("keys", 2), ("jump", 1)]),
    op(0x32, "IFKEYOFF", &[("keys", 2), ("jump", 1)]),
    op(0x33, "UC", &[("value", 1)]),
    op(0x34, "PDIRA", &[("character", 1)]),
    op(
        0x35,
        "PTURA",
        &[("party", 1), ("frames", 1), ("direction", 1)],
    ),
    op(
        0x36,
        "WSPCL",
        &[("window", 1), ("mode", 1), ("x", 1), ("y", 1)],
    ),
    op(
        0x37,
        "WNUMB",
        &[
            ("banks", 1),
            ("window", 1),
            ("low", 2),
            ("high", 2),
            ("digits", 1),
        ],
    ),
    op(
        0x38,
        "STTIM",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("hours", 1),
            ("minutes", 1),
            ("seconds", 1),
        ],
    ),
    op(0x39, "GOLDU", &[("banks", 1), ("low", 2), ("high", 2)]),
    op(0x3A, "GOLDD", &[("banks", 1), ("low", 2), ("high", 2)]),
    op(0x3B, "CHGLD", &[("banks", 1), ("low", 1), ("high", 1)]),
    op(0x3C, "HMPMAX1", &[]),
    op(0x3D, "HMPMAX2", &[]),
    op(0x3E, "MHMMX", &[]),
    op(0x3F, "HMPMAX3", &[]),
    op(0x40, "MESSAGE", &[("window", 1), ("text", 1)]),
    op(
        0x41,
        "MPARA",
        &[("banks", 1), ("window", 1), ("index", 1), ("value", 1)],
    ),
    op(
        0x42,
        "MPRA2",
        &[("banks", 1), ("window", 1), ("index", 1), ("value", 2)],
    ),
    op(0x43, "MPNAM", &[("text", 1)]),
    op(0x45, "MPUP", &[("bank", 1), ("party", 1), ("amount", 2)]),
    op(0x47, "MPDWN", &[("bank", 1), ("party", 1), ("amount", 2)]),
    op(
        0x48,
        "ASK",
        &[
            ("bank", 1),
            ("window", 1),
            ("text", 1),
            ("first", 1),
            ("last", 1),
            ("address", 1),
        ],
    ),
    op(0x49, "MENU", &[("bank", 1), ("menu", 1), ("parameter", 1)]),
    op(0x4A, "MENU2", &[("value", 1)]),
    op(0x4B, "BTLTB", &[("table", 1)]),
    op(0x4D, "HPUP", &[("bank", 1), ("party", 1), ("amount", 2)]),
    op(0x4F, "HPDWN", &[("bank", 1), ("party", 1), ("amount", 2)]),
    op(
        0x50,
        "WINDOW",
        &[
            ("window", 1),
            ("x", 2),
            ("y", 2),
            ("width", 2),
            ("height", 2),
        ],
    ),
    op(0x51, "WMOVE", &[("window", 1), ("x", 2), ("y", 2)]),
    op(0x52, "WMODE", &[("window", 1), ("mode", 1), ("closing", 1)]),
    op(0x53, "WREST", &[("window", 1)]),
    op(0x54, "WCLSE", &[("window", 1)]),
    op(0x55, "WROW", &[("window", 1), ("rows", 1)]),
    op(
        0x56,
        "GWCOL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("corner", 1),
            ("r", 1),
            ("g", 1),
            ("b", 1),
        ],
    ),
    op(
        0x57,
        "SWCOL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("corner", 1),
            ("r", 1),
            ("g", 1),
            ("b", 1),
        ],
    ),
    op(0x58, "STITM", &[("banks", 1), ("item", 2), ("count", 1)]),
    op(0x59, "DLITM", &[("banks", 1), ("item", 2), ("count", 1)]),
    op(0x5A, "CKITM", &[("banks", 1), ("item", 2), ("address", 1)]),
    op(
        0x5B,
        "SMTRA",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("materia", 1),
            ("ap_low", 1),
            ("ap_middle", 1),
            ("ap_high", 1),
        ],
    ),
    op(
        0x5C,
        "DMTRA",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("materia", 1),
            ("ap_low", 1),
            ("ap_middle", 1),
            ("ap_high", 1),
            ("count", 1),
        ],
    ),
    op(
        0x5E,
        "SHAKE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("type", 1),
            ("x_amplitude", 1),
            ("x_frames", 1),
            ("y_amplitude", 1),
            ("y_frames", 1),
        ],
    ),
    op(0x5F, "NOP", &[]),
    op(
        0x60,
        "MAPJUMP",
        &[
            ("field", 2),
            ("x", 2),
            ("y", 2),
            ("triangle", 2),
            ("facing", 1),
        ],
    ),
    op(0x61, "SCRLO", &[("entity", 1)]),
    op(0x62, "SCRLC", &[("bank", 1), ("frames", 2), ("easing", 1)]),
    op(
        0x63,
        "SCRLA",
        &[("bank", 1), ("frames", 2), ("entity", 1), ("easing", 1)],
    ),
    op(0x64, "SCR2D", &[("banks", 1), ("x", 2), ("y", 2)]),
    op(0x65, "SCRCC", &[]),
    op(
        0x66,
        "SCR2DC",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("frames", 2),
        ],
    ),
    op(0x67, "SCRLW", &[]),
    op(
        0x68,
        "SCR2DL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("frames", 2),
        ],
    ),
    op(0x69, "MPDSP", &[("value", 1)]),
    op(
        0x6A,
        "VWOFT",
        &[("banks", 1), ("offset", 2), ("frames", 2), ("easing", 1)],
    ),
    op(
        0x6B,
        "FADE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("r", 1),
            ("g", 1),
            ("b", 1),
            ("step", 1),
            ("type", 1),
            ("progress", 1),
        ],
    ),
    op(0x6C, "FADEW", &[]),
    op(0x6D, "IDLCK", &[("triangle", 2), ("value", 1)]),
    op(0x6E, "LSTMP", &[("bank", 1), ("address", 1)]),
    op(
        0x6F,
        "SCRLP",
        &[("bank", 1), ("frames", 2), ("party", 1), ("easing", 1)],
    ),
    op(0x70, "BATTLE", &[("bank", 1), ("formation", 2)]),
    op(0x71, "BTLON", &[("value", 1)]),
    op(0x72, "BTLMD", &[("flags1", 1), ("flags2", 1)]),
    op(0x73, "PGTDR", &[("bank", 1), ("party", 1), ("address", 1)]),
    op(0x74, "GETPC", &[("bank", 1), ("party", 1), ("address", 1)]),
    op(
        0x75,
        "PXYZI",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("party", 1),
            ("x", 1),
            ("y", 1),
            ("z", 1),
            ("triangle", 1),
        ],
    ),
    op(0x76, "PLUS!", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(
        0x77,
        "PLUS2!",
        &[("banks", 1), ("address", 1), ("value", 2)],
    ),
    op(
        0x78,
        "MINUS!",
        &[("banks", 1), ("address", 1), ("value", 1)],
    ),
    op(
        0x79,
        "MINUS2!",
        &[("banks", 1), ("address", 1), ("value", 2)],
    ),
    op(0x7A, "INC!", &[("bank", 1), ("address", 1)]),
    op(0x7B, "INC2!", &[("bank", 1), ("address", 1)]),
    op(0x7C, "DEC!", &[("bank", 1), ("address", 1)]),
    op(0x7D, "DEC2!", &[("bank", 1), ("address", 1)]),
    op(0x7E, "TLKON", &[("value", 1)]),
    op(0x7F, "RDMSD", &[("bank", 1), ("seed", 1)]),
    op(
        0x80,
        "SETBYTE",
        &[("banks", 1), ("address", 1), ("value", 1)],
    ),
    op(
        0x81,
        "SETWORD",
        &[("banks", 1), ("address", 1), ("value", 2)],
    ),
    op(0x82, "BITON", &[("banks", 1), ("address", 1), ("bit", 1)]),
    op(0x83, "BITOFF", &[("banks", 1), ("address", 1), ("bit", 1)]),
    op(0x84, "BITXOR", &[("banks", 1), ("address", 1), ("bit", 1)]),
    op(0x85, "PLUS", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x86, "PLUS2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x87, "MINUS", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(
        0x88,
        "MINUS2",
        &[("banks", 1), ("address", 1), ("value", 2)],
    ),
    op(0x89, "MUL", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x8A, "MUL2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x8B, "DIV", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x8C, "DIV2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x8D, "MOD", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x8E, "MOD2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x8F, "AND", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x90, "AND2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x91, "OR", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x92, "OR2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x93, "XOR", &[("banks", 1), ("address", 1), ("value", 1)]),
    op(0x94, "XOR2", &[("banks", 1), ("address", 1), ("value", 2)]),
    op(0x95, "INC", &[("bank", 1), ("address", 1)]),
    op(0x96, "INC2", &[("bank", 1), ("address", 1)]),
    op(0x97, "DEC", &[("bank", 1), ("address", 1)]),
    op(0x98, "DEC2", &[("bank", 1), ("address", 1)]),
    op(0x99, "RANDOM", &[("bank", 1), ("address", 1)]),
    op(
        0x9A,
        "LBYTE",
        &[("banks", 1), ("destination", 1), ("source", 1)],
    ),
    op(
        0x9B,
        "HBYTE",
        &[("banks", 1), ("destination", 1), ("source", 2)],
    ),
    op(
        0x9C,
        "2BYTE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("address", 1),
            ("low", 1),
            ("high", 1),
        ],
    ),
    op(
        0x9D,
        "SETX",
        &[
            ("p1", 1),
            ("p2", 1),
            ("p3", 1),
            ("p4", 1),
            ("p5", 1),
            ("p6", 1),
        ],
    ),
    op(
        0x9E,
        "GETX",
        &[
            ("p1", 1),
            ("p2", 1),
            ("p3", 1),
            ("p4", 1),
            ("p5", 1),
            ("p6", 1),
        ],
    ),
    op(
        0x9F,
        "SEARCHX",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("index", 1),
            ("start", 2),
            ("end", 2),
            ("value", 1),
            ("result", 1),
        ],
    ),
    op(0xA0, "PC", &[("character", 1)]),
    op(0xA1, "CHAR", &[("model", 1)]),
    op(0xA2, "DFANM", &[("clip", 1), ("slowdown", 1)]),
    op(0xA3, "ANIME1", &[("clip", 1), ("slowdown", 1)]),
    op(0xA4, "VISI", &[("value", 1)]),
    op(
        0xA5,
        "XYZI",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("z", 2),
            ("triangle", 2),
        ],
    ),
    op(
        0xA6,
        "XYI",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("triangle", 2),
        ],
    ),
    op(
        0xA7,
        "XYZ",
        &[("banks1", 1), ("banks2", 1), ("x", 2), ("y", 2), ("z", 2)],
    ),
    op(0xA8, "MOVE", &[("banks", 1), ("x", 2), ("y", 2)]),
    op(0xA9, "CMOVE", &[("banks", 1), ("x", 2), ("y", 2)]),
    op(0xAA, "MOVA", &[("entity", 1)]),
    op(
        0xAB,
        "TURA",
        &[("entity", 1), ("frames", 1), ("direction", 1)],
    ),
    op(0xAC, "ANIMW", &[]),
    op(0xAD, "FMOVE", &[("banks", 1), ("x", 2), ("y", 2)]),
    op(0xAE, "ANIME2", &[("clip", 1), ("slowdown", 1)]),
    op(0xAF, "ANIM!1", &[("clip", 1), ("slowdown", 1)]),
    op(
        0xB0,
        "CANIM1",
        &[("clip", 1), ("first", 1), ("last", 1), ("slowdown", 1)],
    ),
    op(
        0xB1,
        "CANM!1",
        &[("clip", 1), ("first", 1), ("last", 1), ("slowdown", 1)],
    ),
    op(0xB2, "MSPED", &[("bank", 1), ("speed", 2)]),
    op(0xB3, "DIR", &[("bank", 1), ("facing", 1)]),
    op(
        0xB4,
        "TURNGEN",
        &[
            ("bank", 1),
            ("facing", 1),
            ("direction", 1),
            ("frames", 1),
            ("easing", 1),
        ],
    ),
    op(
        0xB5,
        "TURN",
        &[("bank", 1), ("target", 2), ("frames", 1), ("easing", 1)],
    ),
    op(0xB6, "DIRA", &[("entity", 1)]),
    op(
        0xB7,
        "GETDIR",
        &[("bank", 1), ("entity", 1), ("address", 1)],
    ),
    op(
        0xB8,
        "GETAXY",
        &[("banks", 1), ("entity", 1), ("x", 1), ("y", 1)],
    ),
    op(0xB9, "GETAI", &[("bank", 1), ("entity", 1), ("address", 1)]),
    op(0xBA, "ANIM!2", &[("clip", 1), ("slowdown", 1)]),
    op(
        0xBB,
        "CANIM2",
        &[("clip", 1), ("first", 1), ("last", 1), ("slowdown", 1)],
    ),
    op(
        0xBC,
        "CANM!2",
        &[("clip", 1), ("first", 1), ("last", 1), ("slowdown", 1)],
    ),
    op(0xBD, "ASPED", &[("bank", 1), ("rate", 2)]),
    op(0xBF, "CC", &[("entity", 1)]),
    op(
        0xC0,
        "JUMP",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("triangle", 2),
            ("frames", 2),
        ],
    ),
    op(
        0xC1,
        "AXYZI",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("entity", 1),
            ("x", 1),
            ("y", 1),
            ("z", 1),
            ("triangle", 1),
        ],
    ),
    op(
        0xC2,
        "LADER",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("x", 2),
            ("y", 2),
            ("z", 2),
            ("triangle", 2),
            ("advance", 1),
            ("clip", 1),
            ("facing", 1),
            ("slowdown", 1),
        ],
    ),
    op(
        0xC3,
        "OFST",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("easing", 1),
            ("x", 2),
            ("y", 2),
            ("z", 2),
            ("frames", 2),
        ],
    ),
    op(0xC4, "OFSTW", &[]),
    op(0xC5, "TALKR", &[("bank", 1), ("radius", 1)]),
    op(0xC6, "SLIDR", &[("bank", 1), ("radius", 1)]),
    op(0xC7, "SOLID", &[("value", 1)]),
    op(0xC8, "PRTYP", &[("character", 1)]),
    op(0xC9, "PRTYM", &[("character", 1)]),
    op(0xCA, "PRTYE", &[("first", 1), ("second", 1), ("third", 1)]),
    op(0xCB, "IFPRTYQ", &[("character", 1), ("jump", 1)]),
    op(0xCC, "IFMEMBQ", &[("character", 1), ("jump", 1)]),
    op(0xCD, "MMBUD", &[("value", 1), ("character", 1)]),
    op(0xCE, "MMBLK", &[("character", 1)]),
    op(0xCF, "MMBUK", &[("character", 1)]),
    op(
        0xD0,
        "LINE",
        &[
            ("x1", 2),
            ("y1", 2),
            ("z1", 2),
            ("x2", 2),
            ("y2", 2),
            ("z2", 2),
        ],
    ),
    op(0xD1, "LINON", &[("value", 1)]),
    op(0xD2, "MPJPO", &[("value", 1)]),
    op(
        0xD3,
        "SLINE",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("x1", 2),
            ("y1", 2),
            ("z1", 2),
            ("x2", 2),
            ("y2", 2),
            ("z2", 2),
        ],
    ),
    op(
        0xD4,
        "SIN",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("angle", 2),
            ("scale", 2),
            ("offset", 2),
            ("into", 1),
        ],
    ),
    op(
        0xD5,
        "COS",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("angle", 2),
            ("scale", 2),
            ("offset", 2),
            ("into", 1),
        ],
    ),
    op(0xD6, "TLKR2", &[("bank", 1), ("radius", 2)]),
    op(0xD7, "SLDR2", &[("bank", 1), ("radius", 2)]),
    op(0xD8, "PMJMP", &[("field", 2)]),
    op(0xD9, "PMJMP2", &[]),
    op(
        0xDA,
        "AKAO2",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("operation", 1),
            ("p1", 2),
            ("p2", 2),
            ("p3", 2),
            ("p4", 2),
            ("p5", 2),
        ],
    ),
    op(0xDB, "FCFIX", &[("value", 1)]),
    op(
        0xDC,
        "CCANM",
        &[("clip", 1), ("slowdown", 1), ("action", 1)],
    ),
    op(0xDD, "ANIMB", &[]),
    op(0xDE, "TURNW", &[]),
    op(
        0xDF,
        "MPPAL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("source", 1),
            ("destination", 1),
            ("first", 1),
            ("b", 1),
            ("g", 1),
            ("r", 1),
            ("count", 1),
        ],
    ),
    op(0xE0, "BGON", &[("banks", 1), ("state", 1), ("bit", 1)]),
    op(0xE1, "BGOFF", &[("banks", 1), ("state", 1), ("bit", 1)]),
    op(0xE2, "BGROL", &[("bank", 1), ("state", 1)]),
    op(0xE3, "BGROL2", &[("bank", 1), ("state", 1)]),
    op(0xE4, "BGCLR", &[("bank", 1), ("state", 1)]),
    op(
        0xE5,
        "STPAL",
        &[
            ("banks", 1),
            ("source", 1),
            ("destination", 1),
            ("count", 1),
        ],
    ),
    op(
        0xE6,
        "LDPAL",
        &[
            ("banks", 1),
            ("source", 1),
            ("destination", 1),
            ("count", 1),
        ],
    ),
    op(
        0xE7,
        "CPPAL",
        &[
            ("banks", 1),
            ("source", 1),
            ("destination", 1),
            ("count", 1),
        ],
    ),
    op(
        0xE8,
        "RTPAL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("source", 1),
            ("destination", 1),
            ("pivot", 1),
            ("last", 1),
        ],
    ),
    op(
        0xE9,
        "ADPAL",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("source", 1),
            ("destination", 1),
            ("b", 1),
            ("g", 1),
            ("r", 1),
            ("count", 1),
        ],
    ),
    op(
        0xEA,
        "MPPAL2",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("source", 1),
            ("destination", 1),
            ("b", 1),
            ("g", 1),
            ("r", 1),
            ("count", 1),
        ],
    ),
    op(
        0xEB,
        "STPLS",
        &[
            ("source", 1),
            ("destination", 1),
            ("first", 1),
            ("count", 1),
        ],
    ),
    op(
        0xEC,
        "LDPLS",
        &[
            ("source", 1),
            ("destination", 1),
            ("first", 1),
            ("count", 1),
        ],
    ),
    op(
        0xED,
        "CPPAL2",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("source", 1),
            ("destination", 1),
            ("source_first", 1),
            ("destination_first", 1),
            ("count", 1),
        ],
    ),
    op(
        0xEE,
        "RTPAL2",
        &[
            ("p1", 1),
            ("p2", 1),
            ("p3", 1),
            ("p4", 1),
            ("p5", 1),
            ("p6", 1),
            ("p7", 1),
        ],
    ),
    op(
        0xEF,
        "ADPAL2",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("source", 1),
            ("destination", 1),
            ("first", 1),
            ("b", 1),
            ("g", 1),
            ("r", 1),
            ("count", 1),
        ],
    ),
    op(0xF0, "MUSIC", &[("track", 1)]),
    op(0xF1, "SOUND", &[("banks", 1), ("sound", 2), ("pan", 1)]),
    op(
        0xF2,
        "AKAO",
        &[
            ("banks1", 1),
            ("banks2", 1),
            ("banks3", 1),
            ("operation", 1),
            ("p1", 1),
            ("p2", 2),
            ("p3", 2),
            ("p4", 2),
            ("p5", 2),
        ],
    ),
    op(0xF3, "MUSVT", &[("track", 1)]),
    op(0xF4, "MUSVM", &[("track", 1)]),
    op(0xF5, "MULCK", &[("value", 1)]),
    op(0xF6, "BMUSC", &[("track", 1)]),
    op(0xF8, "PMVIE", &[("movie", 1)]),
    op(0xF9, "MOVIE", &[]),
    op(0xFA, "MVIEF", &[("bank", 1), ("address", 1)]),
    op(0xFB, "MVCAM", &[("value", 1)]),
    op(0xFC, "FMUSC", &[("track", 1)]),
    op(
        0xFD,
        "CMUSC",
        &[
            ("track", 1),
            ("banks", 1),
            ("command", 1),
            ("p1", 2),
            ("p2", 2),
        ],
    ),
    op(0xFE, "CHMST", &[("bank", 1), ("address", 1)]),
    op(0xFF, "GAMEOVER", &[]),
];

/// Lists the sub-opcodes of `SPECIAL` (`0x0F`).
pub const SPECIALS: &[Opcode] = &[
    op(0xF5, "ARROW", &[("value", 1)]),
    op(
        0xF6,
        "PNAME",
        &[("banks", 1), ("address", 1), ("unused", 1), ("length", 1)],
    ),
    op(0xF7, "GMSPD", &[("bank", 1), ("address", 1)]),
    op(0xF8, "SMSPD", &[("bank", 1), ("address", 1)]),
    op(0xF9, "FLMAT", &[]),
    op(0xFA, "FLITM", &[]),
    op(0xFB, "BTLLCK", &[("value", 1)]),
    op(0xFC, "MVLCK", &[("value", 1)]),
    op(0xFD, "SPCNM", &[("character", 1), ("text", 1)]),
    op(0xFE, "RSGLB", &[]),
    op(0xFF, "CLITM", &[]),
];

/// Returns the row of an opcode byte, or of a `SPECIAL` sub-opcode byte.
///
/// `KAWAI` (`0x28`) returns a row with no fields: its operands are a length,
/// a sub-opcode and a payload.
pub fn find(opcode: u8, sub: Option<u8>) -> Option<&'static Opcode> {
    match (opcode, sub) {
        (0x0F, Some(sub)) => SPECIALS.iter().find(|row| row.byte == sub),
        (0x28, None) => Some(&KAWAI),
        (opcode, None) => OPCODES.iter().find(|row| row.byte == opcode),
        _ => None,
    }
}

/// Describes `KAWAI` (`0x28`), whose operands do not fit the field layout.
pub const KAWAI: Opcode = op(0x28, "KAWAI", &[]);

/// Names the `KAWAI` sub-operation bytes.
///
/// The payload layout of a sub-operation depends on its mode bytes, so the
/// table lists bytes and mnemonics only.
pub mod kawai {
    /// `00` `EYETX`: Eye texture swap.
    pub const EYETX: u8 = 0x00;
    /// `01` `TRNSP`: Whole-object semi-transparency.
    pub const TRNSP: u8 = 0x01;
    /// `02` `AMBNT`: Ambient RGB color offset.
    pub const AMBNT: u8 = 0x02;
    /// `03` `LTMAT`: Custom lighting matrix.
    pub const LTMAT: u8 = 0x03;
    /// `04` `NOOP04`: Accepted; changes nothing.
    pub const NOOP04: u8 = 0x04;
    /// `05` `SHNFR`: SHINE frame render helper.
    pub const SHNFR: u8 = 0x05;
    /// `06` `LIGHT`: Multi-frame RGB color tween.
    pub const LIGHT: u8 = 0x06;
    /// `07` `LTMATP`: Persistent custom lighting matrix.
    pub const LTMATP: u8 = 0x07;
    /// `08` `WSPLSA`: Shallow-water splash with the long setup payload.
    pub const WSPLSA: u8 = 0x08;
    /// `09` `WSPLSB`: Shallow-water splash with the short setup payload.
    pub const WSPLSB: u8 = 0x09;
    /// `0A` `SBOBJ`: Sub-object visibility mask.
    pub const SBOBJ: u8 = 0x0A;
    /// `0B` `NOOP0B`: Changes nothing.
    pub const NOOP0B: u8 = 0x0B;
    /// `0C` `NOOP0C`: Changes nothing.
    pub const NOOP0C: u8 = 0x0C;
    /// `0D` `SHINE`: Repeating sparkle sweep.
    pub const SHINE: u8 = 0x0D;
    /// `FF` `RESET`: Clears every KAWAI effect.
    pub const RESET: u8 = 0xFF;

    /// Lists the sub-operations with their native mnemonics.
    pub const OPERATIONS: &[(u8, &str)] = &[
        (EYETX, "EYETX"),
        (TRNSP, "TRNSP"),
        (AMBNT, "AMBNT"),
        (LTMAT, "LTMAT"),
        (NOOP04, "NOOP04"),
        (SHNFR, "SHNFR"),
        (LIGHT, "LIGHT"),
        (LTMATP, "LTMATP"),
        (WSPLSA, "WSPLSA"),
        (WSPLSB, "WSPLSB"),
        (SBOBJ, "SBOBJ"),
        (NOOP0B, "NOOP0B"),
        (NOOP0C, "NOOP0C"),
        (SHINE, "SHINE"),
        (RESET, "RESET"),
    ];
}

#[cfg(test)]
mod tests {
    use super::{Opcode, OPCODES, SPECIALS};
    use crate::opcode::FieldOpcode;

    use binrw::{BinRead, Endian};
    use std::io::Cursor;

    /// Returns the instruction length of a row: opcode bytes plus field widths.
    fn length(row: &Opcode, prefix: usize) -> usize {
        prefix
            + row
                .fields
                .iter()
                .map(|(_, width)| usize::from(*width))
                .sum::<usize>()
    }

    /// Decodes `prefix` followed by fill bytes and returns the key and length of the first accepted fill.
    ///
    /// Typed operands reject some bytes, so the fill byte runs through every value.
    fn decode(prefix: &[u8]) -> Option<((u8, Option<u8>), usize)> {
        (0..=u8::MAX).find_map(|fill| {
            let mut bytes = prefix.to_vec();
            bytes.resize(64, fill);
            let mut cursor = Cursor::new(bytes);
            let opcode = FieldOpcode::read_options(&mut cursor, Endian::Little, ()).ok()?;
            Some((opcode.opcode_key(), cursor.position() as usize))
        })
    }

    /// Checks that the typed decoder reads every table row with the row's size.
    #[test]
    fn typed_opcodes_match_the_table() {
        let mut mismatches = Vec::new();
        for row in OPCODES {
            match decode(&[row.byte]) {
                Some((key, size)) if key == (row.byte, None) && size == length(row, 1) => {}
                found => mismatches.push(format!("{} {:#04x}: {found:?}", row.mnemonic, row.byte)),
            }
        }
        for row in SPECIALS {
            match decode(&[0x0f, row.byte]) {
                Some((key, size)) if key == (0x0f, Some(row.byte)) && size == length(row, 2) => {}
                found => mismatches.push(format!(
                    "{} 0x0f {:#04x}: {found:?}",
                    row.mnemonic, row.byte
                )),
            }
        }
        assert!(mismatches.is_empty(), "{mismatches:#?}");
    }

    /// Checks that every used single-byte variant has a table row.
    #[test]
    fn every_used_variant_has_a_row() {
        let missing: Vec<_> = (0..=u8::MAX)
            .filter(|byte| !matches!(byte, 0x0f | 0x28))
            .filter_map(|byte| Some((byte, FieldOpcode::variant_name_from_byte(byte)?)))
            .filter(|(_, name)| !name.starts_with("Unused"))
            .filter(|(byte, _)| !OPCODES.iter().any(|row| row.byte == *byte))
            .collect();
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
