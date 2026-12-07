//! Lists the native world command words with their stack arity.
//!
//! Words `0x300` and above call native commands. Each command pops its
//! arguments from the expression stack in push order. The table is the
//! reference for command words and argument counts: program validation reads
//! it, and the `test2` compiler checks its command list against it. Words
//! without a row (`0x301`, `0x30f`, `0x31b`, `0x322`, `0x323` and the words
//! above `0x355`) have no command case; they consume nothing and continue.

/// Describes a native command word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NativeCommand {
    /// Command word, from `0x300` through `0x355`.
    pub word: u16,
    /// Expression operands the command pops.
    pub arity: u8,
}

/// Lists the words that have a command case, in word order.
pub const NATIVE_COMMANDS: &[NativeCommand] = &[
    NativeCommand {
        word: 0x300,
        arity: 1,
    },
    NativeCommand {
        word: 0x302,
        arity: 0,
    },
    NativeCommand {
        word: 0x303,
        arity: 1,
    },
    NativeCommand {
        word: 0x304,
        arity: 1,
    },
    NativeCommand {
        word: 0x305,
        arity: 1,
    },
    NativeCommand {
        word: 0x306,
        arity: 0,
    },
    NativeCommand {
        word: 0x307,
        arity: 1,
    },
    NativeCommand {
        word: 0x308,
        arity: 2,
    },
    NativeCommand {
        word: 0x309,
        arity: 2,
    },
    NativeCommand {
        word: 0x30a,
        arity: 1,
    },
    NativeCommand {
        word: 0x30b,
        arity: 1,
    },
    NativeCommand {
        word: 0x30c,
        arity: 0,
    },
    NativeCommand {
        word: 0x30d,
        arity: 0,
    },
    NativeCommand {
        word: 0x30e,
        arity: 2,
    },
    NativeCommand {
        word: 0x310,
        arity: 2,
    },
    NativeCommand {
        word: 0x311,
        arity: 2,
    },
    NativeCommand {
        word: 0x312,
        arity: 2,
    },
    NativeCommand {
        word: 0x313,
        arity: 3,
    },
    NativeCommand {
        word: 0x314,
        arity: 2,
    },
    NativeCommand {
        word: 0x315,
        arity: 3,
    },
    NativeCommand {
        word: 0x316,
        arity: 3,
    },
    NativeCommand {
        word: 0x317,
        arity: 1,
    },
    NativeCommand {
        word: 0x318,
        arity: 2,
    },
    NativeCommand {
        word: 0x319,
        arity: 1,
    },
    NativeCommand {
        word: 0x31a,
        arity: 0,
    },
    NativeCommand {
        word: 0x31c,
        arity: 1,
    },
    NativeCommand {
        word: 0x31d,
        arity: 1,
    },
    NativeCommand {
        word: 0x31e,
        arity: 1,
    },
    NativeCommand {
        word: 0x31f,
        arity: 1,
    },
    NativeCommand {
        word: 0x320,
        arity: 0,
    },
    NativeCommand {
        word: 0x321,
        arity: 1,
    },
    NativeCommand {
        word: 0x324,
        arity: 4,
    },
    NativeCommand {
        word: 0x325,
        arity: 1,
    },
    NativeCommand {
        word: 0x326,
        arity: 3,
    },
    NativeCommand {
        word: 0x327,
        arity: 0,
    },
    NativeCommand {
        word: 0x328,
        arity: 1,
    },
    NativeCommand {
        word: 0x329,
        arity: 1,
    },
    NativeCommand {
        word: 0x32a,
        arity: 1,
    },
    NativeCommand {
        word: 0x32b,
        arity: 1,
    },
    NativeCommand {
        word: 0x32c,
        arity: 2,
    },
    NativeCommand {
        word: 0x32d,
        arity: 0,
    },
    NativeCommand {
        word: 0x32e,
        arity: 0,
    },
    NativeCommand {
        word: 0x32f,
        arity: 1,
    },
    NativeCommand {
        word: 0x330,
        arity: 1,
    },
    NativeCommand {
        word: 0x331,
        arity: 0,
    },
    NativeCommand {
        word: 0x332,
        arity: 0,
    },
    NativeCommand {
        word: 0x333,
        arity: 2,
    },
    NativeCommand {
        word: 0x334,
        arity: 0,
    },
    NativeCommand {
        word: 0x335,
        arity: 0,
    },
    NativeCommand {
        word: 0x336,
        arity: 1,
    },
    NativeCommand {
        word: 0x337,
        arity: 1,
    },
    NativeCommand {
        word: 0x338,
        arity: 0,
    },
    NativeCommand {
        word: 0x339,
        arity: 0,
    },
    NativeCommand {
        word: 0x33a,
        arity: 1,
    },
    NativeCommand {
        word: 0x33b,
        arity: 2,
    },
    NativeCommand {
        word: 0x33c,
        arity: 0,
    },
    NativeCommand {
        word: 0x33d,
        arity: 1,
    },
    NativeCommand {
        word: 0x33e,
        arity: 1,
    },
    NativeCommand {
        word: 0x33f,
        arity: 0,
    },
    NativeCommand {
        word: 0x340,
        arity: 1,
    },
    NativeCommand {
        word: 0x341,
        arity: 0,
    },
    NativeCommand {
        word: 0x342,
        arity: 0,
    },
    NativeCommand {
        word: 0x343,
        arity: 1,
    },
    NativeCommand {
        word: 0x344,
        arity: 1,
    },
    NativeCommand {
        word: 0x345,
        arity: 1,
    },
    NativeCommand {
        word: 0x346,
        arity: 1,
    },
    NativeCommand {
        word: 0x347,
        arity: 1,
    },
    NativeCommand {
        word: 0x348,
        arity: 2,
    },
    NativeCommand {
        word: 0x349,
        arity: 1,
    },
    NativeCommand {
        word: 0x34a,
        arity: 1,
    },
    NativeCommand {
        word: 0x34b,
        arity: 1,
    },
    NativeCommand {
        word: 0x34c,
        arity: 1,
    },
    NativeCommand {
        word: 0x34d,
        arity: 3,
    },
    NativeCommand {
        word: 0x34e,
        arity: 1,
    },
    NativeCommand {
        word: 0x34f,
        arity: 1,
    },
    NativeCommand {
        word: 0x350,
        arity: 1,
    },
    NativeCommand {
        word: 0x351,
        arity: 1,
    },
    NativeCommand {
        word: 0x352,
        arity: 1,
    },
    NativeCommand {
        word: 0x353,
        arity: 0,
    },
    NativeCommand {
        word: 0x354,
        arity: 1,
    },
    NativeCommand {
        word: 0x355,
        arity: 1,
    },
];

/// Returns the expression operands that a native word pops.
///
/// Words without a command case pop none.
pub fn arity(word: u16) -> usize {
    NATIVE_COMMANDS
        .iter()
        .find(|command| command.word == word)
        .map_or(0, |command| usize::from(command.arity))
}
