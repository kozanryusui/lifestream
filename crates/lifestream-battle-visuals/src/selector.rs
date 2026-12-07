//! Names the effect selectors that cross-family dispatch resolves.
//!
//! Item selectors are item effect IDs, which equal the item indices of the
//! items they name. Enemy aliases take the name of the scene attacks that use
//! them. Limit aliases are Cait Sith Slots outcomes and take the name of the
//! script they play. The other constants name the definition they select.

/// Coin selectors.
pub(crate) mod coin {
    /// Coin: the thrown gil scatter.
    pub(crate) const COIN: u8 = 0x00;
}

/// Item effect selectors.
pub(crate) mod item {
    /// Selector of the Potion item effect.
    pub(crate) const POTION: u8 = 0x00;
    /// Selector of the Hi-Potion item effect.
    pub(crate) const HI_POTION: u8 = 0x01;
    /// Selector of the X-Potion item effect.
    pub(crate) const X_POTION: u8 = 0x02;
    /// Selector of the Ether item effect.
    pub(crate) const ETHER: u8 = 0x03;
    /// Selector of the Turbo Ether item effect.
    pub(crate) const TURBO_ETHER: u8 = 0x04;
    /// Selector of the Elixir item effect.
    pub(crate) const ELIXIR: u8 = 0x05;
    /// Selector of the Megalixir item effect.
    pub(crate) const MEGALIXIR: u8 = 0x06;
    /// Selector of the Phoenix Down item effect.
    pub(crate) const PHOENIX_DOWN: u8 = 0x07;
    /// Selector of the Antidote item effect.
    pub(crate) const ANTIDOTE: u8 = 0x08;
    /// Selector of the Soft item effect.
    pub(crate) const SOFT: u8 = 0x09;
    /// Maiden's Kiss.
    pub(crate) const MAIDENS_KISS: u8 = 0x0a;
    /// Selector of the Cornucopia item effect.
    pub(crate) const CORNUCOPIA: u8 = 0x0b;
    /// Selector of the Hyper item effect.
    pub(crate) const HYPER: u8 = 0x0d;
    /// Selector of the Tranquilizer item effect.
    pub(crate) const TRANQUILIZER: u8 = 0x0e;
    /// Selector of the Speed Drink item effect.
    pub(crate) const SPEED_DRINK: u8 = 0x11;
    /// Selector of the Hero Drink item effect.
    pub(crate) const HERO_DRINK: u8 = 0x12;
    /// Selector of the Vaccine item effect.
    pub(crate) const VACCINE: u8 = 0x13;
    /// Selector of the Shrapnel item effect.
    pub(crate) const SHRAPNEL: u8 = 0x15;
    /// Selector of the Right Arm item effect.
    pub(crate) const RIGHT_ARM: u8 = 0x16;
    /// Selector of the Hourglass item effect.
    pub(crate) const HOURGLASS: u8 = 0x17;
    /// Selector of the Kiss of Death item effect.
    pub(crate) const KISS_OF_DEATH: u8 = 0x18;
    /// Selector of the Spider Web item effect.
    pub(crate) const SPIDER_WEB: u8 = 0x19;
    /// Selector of the Dream Powder item effect.
    pub(crate) const DREAM_POWDER: u8 = 0x1a;
    /// Selector of the Mute Mask item effect.
    pub(crate) const MUTE_MASK: u8 = 0x1b;
    /// Selector of the War Gong item effect.
    pub(crate) const WAR_GONG: u8 = 0x1c;
    /// Selector of the Loco Weed item effect.
    pub(crate) const LOCO_WEED: u8 = 0x1d;
    /// Selector of the Fire Fang item effect.
    pub(crate) const FIRE_FANG: u8 = 0x1e;
    /// Selector of the Fire Veil item effect.
    pub(crate) const FIRE_VEIL: u8 = 0x1f;
    /// Selector of the Antarctic Wind item effect.
    pub(crate) const ANTARCTIC_WIND: u8 = 0x20;
    /// Selector of the Ice Crystal item effect.
    pub(crate) const ICE_CRYSTAL: u8 = 0x21;
    /// Selector of the Bolt Plume item effect.
    pub(crate) const BOLT_PLUME: u8 = 0x22;
    /// Selector of the Swift Bolt item effect.
    pub(crate) const SWIFT_BOLT: u8 = 0x23;
    /// Selector of the Earth Drum item effect.
    pub(crate) const EARTH_DRUM: u8 = 0x24;
    /// Selector of the Earth Mallet item effect.
    pub(crate) const EARTH_MALLET: u8 = 0x25;
    /// Selector of the Deadly Waste item effect.
    pub(crate) const DEADLY_WASTE: u8 = 0x26;
    /// Selector of the M-Tentacles item effect.
    pub(crate) const M_TENTACLES: u8 = 0x27;
    /// Selector of the Stardust item effect.
    pub(crate) const STARDUST: u8 = 0x28;
    /// Selector of the Vampire Fang item effect.
    pub(crate) const VAMPIRE_FANG: u8 = 0x29;
    /// Selector of the Ghost Hand item effect.
    pub(crate) const GHOST_HAND: u8 = 0x2a;
    /// Selector of the Vagyrisk Claw item effect.
    pub(crate) const VAGYRISK_CLAW: u8 = 0x2b;
    /// Selector of the Light Curtain item effect.
    pub(crate) const LIGHT_CURTAIN: u8 = 0x2c;
    /// Selector of the Lunar Curtain item effect.
    pub(crate) const LUNAR_CURTAIN: u8 = 0x2d;
    /// Selector of the Mirror item effect.
    pub(crate) const MIRROR: u8 = 0x2e;
    /// Selector of the Holy Torch item effect.
    pub(crate) const HOLY_TORCH: u8 = 0x2f;
    /// Selector of the Bird Wing item effect.
    pub(crate) const BIRD_WING: u8 = 0x30;
    /// Selector of the Dragon Scales item effect.
    pub(crate) const DRAGON_SCALES: u8 = 0x31;
    /// Selector of the Impaler item effect.
    pub(crate) const IMPALER: u8 = 0x32;
    /// Selector of the Shrivel item effect.
    pub(crate) const SHRIVEL: u8 = 0x33;
    /// Selector of the Eye Drop item effect.
    pub(crate) const EYE_DROP: u8 = 0x34;
    /// Selector of the Molotov item effect.
    pub(crate) const MOLOTOV: u8 = 0x35;
    /// Selector of the S-mine item effect.
    pub(crate) const S_MINE: u8 = 0x36;
    /// 8-inch Cannon.
    pub(crate) const EIGHT_INCH_CANNON: u8 = 0x37;
    /// Selector of the Graviball item effect.
    pub(crate) const GRAVIBALL: u8 = 0x38;
    /// T/S Bomb.
    pub(crate) const TS_BOMB: u8 = 0x39;
    /// Selector of the Ink item effect.
    pub(crate) const INK: u8 = 0x3a;
    /// Selector of the Dazers item effect.
    pub(crate) const DAZERS: u8 = 0x3b;
    /// Selector of the Dragon Fang item effect.
    pub(crate) const DRAGON_FANG: u8 = 0x3c;
    /// Selector of the Cauldron item effect.
    pub(crate) const CAULDRON: u8 = 0x3d;
}

/// Magic selectors that items and enemies play.
pub(crate) mod magic {
    /// Selector of the Cure magic effect.
    pub(crate) const CURE: u8 = 0x00;
    /// Selector of the Cure2 magic effect.
    pub(crate) const CURE2: u8 = 0x01;
    /// Selector of the Cure3 magic effect.
    pub(crate) const CURE3: u8 = 0x02;
    /// Selector of the Poisona magic effect.
    pub(crate) const POISONA: u8 = 0x04;
    /// Selector of the Esuna magic effect.
    pub(crate) const ESUNA: u8 = 0x05;
    /// Selector of the Resist magic effect.
    pub(crate) const RESIST: u8 = 0x06;
    /// Selector of the Mini magic effect.
    pub(crate) const MINI: u8 = 0x09;
    /// Selector of the Toad magic effect.
    pub(crate) const TOAD: u8 = 0x0a;
    /// Selector of the Sleep magic effect.
    pub(crate) const SLEEP: u8 = 0x0b;
    /// Selector of the Confu magic effect.
    pub(crate) const CONFU: u8 = 0x0c;
    /// Selector of the Silence magic effect.
    pub(crate) const SILENCE: u8 = 0x0d;
    /// Selector of the Berserk magic effect.
    pub(crate) const BERSERK: u8 = 0x0e;
    /// Selector of the Barrier magic effect.
    pub(crate) const BARRIER: u8 = 0x0f;
    /// Selector of the MBarrier magic effect.
    pub(crate) const MBARRIER: u8 = 0x10;
    /// Selector of the Reflect magic effect.
    pub(crate) const REFLECT: u8 = 0x11;
    /// Selector of the Haste magic effect.
    pub(crate) const HASTE: u8 = 0x13;
    /// Selector of the Slow magic effect.
    pub(crate) const SLOW: u8 = 0x14;
    /// Selector of the Stop magic effect.
    pub(crate) const STOP: u8 = 0x15;
    /// Selector of the Despell magic effect.
    pub(crate) const DESPELL: u8 = 0x17;
    /// Selector of the Death magic effect.
    pub(crate) const DEATH: u8 = 0x18;
    /// Selector of the Fire magic effect.
    pub(crate) const FIRE: u8 = 0x1b;
    /// Selector of the Fira magic effect.
    pub(crate) const FIRA: u8 = 0x1c;
    /// Selector of the Firaga magic effect.
    pub(crate) const FIRAGA: u8 = 0x1d;
    /// Selector of the Blizzara magic effect.
    pub(crate) const BLIZZARA: u8 = 0x1f;
    /// Selector of the Blizzaga magic effect.
    pub(crate) const BLIZZAGA: u8 = 0x20;
    /// Selector of the Thundara magic effect.
    pub(crate) const THUNDARA: u8 = 0x22;
    /// Selector of the Thundaga magic effect.
    pub(crate) const THUNDAGA: u8 = 0x23;
    /// Selector of the Quake magic effect.
    pub(crate) const QUAKE: u8 = 0x24;
    /// Selector of the Quake2 magic effect.
    pub(crate) const QUAKE2: u8 = 0x25;
    /// Selector of the Quake3 magic effect.
    pub(crate) const QUAKE3: u8 = 0x26;
    /// Selector of the Biora magic effect.
    pub(crate) const BIORA: u8 = 0x28;
    /// Selector of the Bioga magic effect.
    pub(crate) const BIOGA: u8 = 0x29;
    /// Selector of the Demi magic effect.
    pub(crate) const DEMI: u8 = 0x2a;
    /// Selector of the Demi2 magic effect.
    pub(crate) const DEMI2: u8 = 0x2b;
    /// Selector of the Comet2 magic effect.
    pub(crate) const COMET2: u8 = 0x2e;
    /// Selector of the Break magic effect.
    pub(crate) const BREAK: u8 = 0x30;
}

/// Enemy effect selectors.
pub(crate) mod enemy {
    /// `SUMI` definition.
    pub(crate) const SUMI: u8 = 0x15;
    /// `KYUU` definition.
    pub(crate) const KYUU: u8 = 0x17;
    /// Unused by scene attacks; plays Fire.
    pub(crate) const FIRE_1E: u8 = 0x1e;
    /// `HARI` definition.
    pub(crate) const HARI: u8 = 0x1f;
    /// `RAKU` definition.
    pub(crate) const RAKU: u8 = 0x24;
    /// Unused by scene attacks; plays Fire.
    pub(crate) const FIRE_29: u8 = 0x29;
    /// Unused by scene attacks; plays Fire.
    pub(crate) const FIRE_2D: u8 = 0x2d;
    /// `KEMU1` definition.
    pub(crate) const KEMU1: u8 = 0x40;
    /// `KYUU2` definition.
    pub(crate) const KYUU2: u8 = 0x41;
    /// `TURARA` definition.
    pub(crate) const TURARA: u8 = 0x4e;
    /// `DAISENP` definition.
    pub(crate) const DAISENP: u8 = 0x56;
    /// `HAKUGEK2` definition.
    pub(crate) const HAKUGEK2: u8 = 0x59;
    /// `HAKAI` definition.
    pub(crate) const HAKAI: u8 = 0x5a;
    /// `ZENBAKU` definition.
    pub(crate) const ZENBAKU: u8 = 0x5d;
    /// `S_BLESS` definition.
    pub(crate) const S_BLESS: u8 = 0x6a;
    /// `NAPARM` definition.
    pub(crate) const NAPARM: u8 = 0x6b;
    /// `HOST_RAIN` definition.
    pub(crate) const HOST_RAIN: u8 = 0x72;
    /// `RENBAKU` definition.
    pub(crate) const RENBAKU: u8 = 0x79;
    /// Sinking and Grand Punch.
    pub(crate) const GRAND_PUNCH: u8 = 0x85;
    /// Selector of the enemy effect that the Iron Attack scene attack uses.
    pub(crate) const IRON_ATTACK: u8 = 0x86;
    /// Earthquake, Sinking, Tremor and Grand Attack.
    pub(crate) const EARTHQUAKE: u8 = 0x87;
    /// Thunderbolt, Lightning and Electric Burst.
    pub(crate) const THUNDERBOLT: u8 = 0x88;
    /// Right Breath, Knee Fire and Ruby Flame.
    pub(crate) const RIGHT_BREATH: u8 = 0x8a;
    /// Selector of the enemy effect that the Heartless Angel scene attack uses.
    pub(crate) const HEARTLESS_ANGEL: u8 = 0x90;
    /// Selector of the enemy effect that the Bizarro Energy scene attack uses.
    pub(crate) const BIZARRO_ENERGY: u8 = 0x94;
}

/// Enemy Skill selectors.
pub(crate) mod enemy_skill {
    /// Selector of the Big Guard Enemy Skill effect.
    pub(crate) const BIG_GUARD: u8 = 0x04;
    /// Selector of the Angel Whisper Enemy Skill effect.
    pub(crate) const ANGEL_WHISPER: u8 = 0x05;
    /// Selector of the Flamethrower Enemy Skill effect.
    pub(crate) const FLAMETHROWER: u8 = 0x08;
    /// Selector of the Bad Breath Enemy Skill effect.
    pub(crate) const BAD_BREATH: u8 = 0x0b;
    /// Selector of the Aqualung Enemy Skill effect.
    pub(crate) const AQUALUNG: u8 = 0x0d;
    /// Level 5 Death.
    pub(crate) const LEVEL_FIVE_DEATH: u8 = 0x13;
}

/// Limit selectors of Slots outcomes that play other scripts.
pub(crate) mod limit {
    /// Plays Level 5 Death.
    pub(crate) const LEVEL_FIVE_DEATH: u8 = 0x3c;
    /// Plays the Death ending.
    pub(crate) const DEATH: u8 = 0x3d;
    /// Plays `RAKU`.
    pub(crate) const RAKU: u8 = 0x46;
    /// Plays `TURARA`.
    pub(crate) const TURARA: u8 = 0x47;
    /// Plays Comet2.
    pub(crate) const COMET2: u8 = 0x4c;
}
