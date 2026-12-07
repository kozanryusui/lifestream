//! Status-effect domain values live here.
//!
//! Binary parsers resolve scalar identifiers and bitfields into
//! [`StatusEffect`] values used by character records, equipment, attacks, and
//! battle scenes.

use binrw::BinRead;

/// Identifies a status effect used by battle and field state.
#[derive(BinRead, Clone, Copy, Debug, Eq, PartialEq)]
#[br(repr = u8)]
pub enum StatusEffect {
    /// Status `0x00`: Death.
    Death = 0,
    /// Status `0x01`: Near Death.
    NearDeath = 0x1,
    /// Status `0x02`: Sleep.
    Sleep = 0x2,
    /// Status `0x03`: Poison.
    Poison = 0x3,
    /// Status `0x04`: Sadness.
    Sadness = 0x4,
    /// Status `0x05`: Fury.
    Fury = 0x5,
    /// Status `0x06`: Confusion.
    Confusion = 0x6,
    /// Status `0x07`: Silence.
    Silence = 0x7,
    /// Status `0x08`: Haste.
    Haste = 0x8,
    /// Status `0x09`: Slow.
    Slow = 0x9,
    /// Status `0x0A`: Stop.
    Stop = 0xA,
    /// Status `0x0B`: Frog.
    Frog = 0xB,
    /// Status `0x0C`: Small.
    Small = 0xC,
    /// Status `0x0D`: Numb.
    Numb = 0xD,
    /// Status `0x0E`: Petrify.
    Petrify = 0xE,
    /// Status `0x0F`: Regenerate.
    Regenerate = 0xF,
    /// Status `0x10`: Barrier.
    Barrier = 0x10,
    /// Status `0x11`: Magic Barrier.
    MagicBarrier = 0x11,
    /// Status `0x12`: Reflect.
    Reflect = 0x12,
    /// Status `0x13`: Dual.
    Dual = 0x13,
    /// Status `0x14`: Shield.
    Shield = 0x14,
    /// Status `0x15`: Death Sentence.
    DeathSentence = 0x15,
    /// Status `0x16`: Manipulate.
    Manipulate = 0x16,
    /// Status `0x17`: Berserk.
    Berserk = 0x17,
    /// Status `0x18`: Peerless.
    Peerless = 0x18,
    /// Status `0x19`: Paralysis.
    Paralysis = 0x19,
    /// Status `0x1A`: Darkness.
    Darkness = 0x1A,
    /// Status `0x1B`: Dual Drain.
    DualDrain = 0x1B,
    /// Status `0x1C`: Death Force.
    DeathForce = 0x1C,
    /// Status `0x1D`: Resist.
    Resist = 0x1D,
    /// Status `0x1E`: Lucky Girl.
    LuckyGirl = 0x1E,
    /// Status `0x1F`: Imprisoned.
    Imprisoned = 0x1F,
    /// Status `0xFF`: No status effect.
    None = 0xFF,
}

impl StatusEffect {
    /// Lists every status in discriminant order, without [`StatusEffect::None`].
    pub const ALL: [Self; 32] = [
        Self::Death,
        Self::NearDeath,
        Self::Sleep,
        Self::Poison,
        Self::Sadness,
        Self::Fury,
        Self::Confusion,
        Self::Silence,
        Self::Haste,
        Self::Slow,
        Self::Stop,
        Self::Frog,
        Self::Small,
        Self::Numb,
        Self::Petrify,
        Self::Regenerate,
        Self::Barrier,
        Self::MagicBarrier,
        Self::Reflect,
        Self::Dual,
        Self::Shield,
        Self::DeathSentence,
        Self::Manipulate,
        Self::Berserk,
        Self::Peerless,
        Self::Paralysis,
        Self::Darkness,
        Self::DualDrain,
        Self::DeathForce,
        Self::Resist,
        Self::LuckyGirl,
        Self::Imprisoned,
    ];
}
