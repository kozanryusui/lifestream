//! Minigame values that field scripts and minigame scenes exchange.
//!
//! The bike minigame reads its course from bank 2 and writes its results back
//! before the return field loads. In the story course the results are the HP
//! ratios that `MENU 0x15` applies to the first five character records before
//! the Motorball battle.
//!
//! The chocobo race reads its setup from bank 3 bytes `0..=27` and writes the
//! player rank to bank 3 byte 25 and the prize item to bank 3 byte 28.
//!
//! Speed Square writes the score of the ride to bank 2 bytes `98..=99`.
//!
//! The Gold Saucer snowboard game reads and writes its records in bank 3
//! bytes `112..=126` and reads the rider from bank 3 byte 127. The Icicle
//! Inn descent writes its exit route to bank 2 byte 206.
//!
//! The submarine reads its mission from bank 4 byte 93 and writes its result
//! to bank 4 bytes 94 and 95.
//!
//! Fort Condor reads its battle from bank 1 byte 169 and the battle flags
//! from bank 1 byte 179 and writes its results to bank 1 bytes 170, 171, 172
//! and 175.

use crate::{BankId, FF7Memory};

use lifestream_formats::minigame::{bike::BikeMode, chocobo::ChocoboCourseId};
use std::array;

/// Bank 2 byte address of the bike mode byte: `0` story, other values G-Bike.
const BIKE_COURSE: u8 = 115;
/// Bank 2 byte address of the first of five 16-bit bike HP ratios.
const BIKE_HP_RATIOS: u8 = 116;
/// Bank 3 byte address of the 16-bit G-Bike score of the last run.
const BIKE_SCORE: u8 = 107;
/// Bank 3 byte address of the 16-bit G-Bike best score.
const BIKE_BEST_SCORE: u8 = 109;
/// Number of character records that the bike HP ratios scale.
pub const BIKE_HP_RATIO_COUNT: usize = 5;
/// HP ratio that keeps the current HP.
const FULL_HP_RATIO: u32 = 0xffff;
/// Bank 2 byte address of the 16-bit Speed Square score of the last ride.
const COASTER_SCORE: u8 = 98;
/// Bank 3 byte address of the first of three 32-bit snowboard best times.
const SNOWBOARD_TIMES: u8 = 112;
/// Bank 3 byte address of the first of three snowboard best scores.
const SNOWBOARD_SCORES: u8 = 124;
/// Bank 3 byte address of the snowboard rider selector.
const SNOWBOARD_RIDER: u8 = 127;
/// Bank 2 byte address of the snowboard exit route of the Icicle Inn descent.
const SNOWBOARD_EXIT_ROUTE: u8 = 206;
/// Bank 4 byte address of the submarine mission: `0` story, `1..=5` Gold Saucer.
const SUBMARINE_MISSION: u8 = 93;
/// Bank 4 byte address of the submarine result: `1` success.
const SUBMARINE_RESULT: u8 = 94;
/// Bank 4 byte address that the submarine clears at its end.
const SUBMARINE_CLEARED: u8 = 95;
/// Bank 1 byte address of the Fort Condor battle `0..=6`.
const CONDOR_BATTLE: u8 = 169;
/// Bank 1 byte address of the Fort Condor battle flags.
const CONDOR_FLAGS: u8 = 179;
/// Bank 1 byte address of the player units alive at the Fort Condor end.
const CONDOR_UNITS_ALIVE: u8 = 170;
/// Bank 1 byte address of the enemies defeated in Fort Condor.
const CONDOR_ENEMIES_DEFEATED: u8 = 171;
/// Bank 1 byte address of the Fort Condor defeat flag.
const CONDOR_DEFEAT: u8 = 172;
/// Bank 1 byte address of the enemies alive at the Fort Condor end.
const CONDOR_ENEMIES_ALIVE: u8 = 175;
/// Bank 3 byte address of the six-byte player chocobo name.
const CHOCOBO_NAME: u8 = 0;
/// Bank 3 byte address of the player jockey selector.
const CHOCOBO_JOCKEY: u8 = 6;
/// Bank 3 byte address of the course selector.
const CHOCOBO_COURSE: u8 = 7;
/// Bank 3 byte address of the direct race flag: non-zero skips the ticket
/// and result screens and makes the player ride.
const CHOCOBO_DIRECT: u8 = 8;
/// Bank 3 byte address of the player ride flag.
const CHOCOBO_RIDE: u8 = 9;
/// Bank 3 byte address of the 16-bit player dash speed.
const CHOCOBO_DASH_SPEED: u8 = 10;
/// Bank 3 byte address of the 16-bit player run speed.
const CHOCOBO_RUN_SPEED: u8 = 12;
/// Bank 3 byte address of the player acceleration.
const CHOCOBO_ACCELERATION: u8 = 14;
/// Bank 3 byte address of the player cooperation.
const CHOCOBO_COOPERATION: u8 = 15;
/// Bank 3 byte address of the player intelligence.
const CHOCOBO_INTELLIGENCE: u8 = 16;
/// Bank 3 byte address of the player chocobo color.
const CHOCOBO_COLOR: u8 = 17;
/// Bank 3 byte address of the player stable record byte copied into the runner.
const CHOCOBO_RECORD_BYTE: u8 = 18;
/// Bank 3 byte address of the rival flag.
const CHOCOBO_RIVAL: u8 = 22;
/// Bank 3 byte address of the race class.
const CHOCOBO_CLASS: u8 = 23;
/// Bank 3 byte address of the player rank minus one.
const CHOCOBO_RANK: u8 = 25;
/// Bank 3 byte address of the 16-bit player stamina.
const CHOCOBO_STAMINA: u8 = 26;
/// Bank 3 byte address of the prize item.
const CHOCOBO_PRIZE: u8 = 28;

/// Selects the chocobo race class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboRaceClass {
    /// Class C, raw `0`.
    C,
    /// Class B, raw `1`.
    B,
    /// Class A, raw `2`.
    A,
    /// Class S, raw `3`; the race treats higher values as S.
    S,
}

impl ChocoboRaceClass {
    /// Returns the class index `0..=3` into the per-class tables.
    pub fn index(&self) -> usize {
        match self {
            Self::C => 0,
            Self::B => 1,
            Self::A => 2,
            Self::S => 3,
        }
    }

    /// Reports whether the class draws the second and third class streams
    /// half transparent: classes B and A.
    pub fn blends_class_streams(&self) -> bool {
        matches!(self, Self::B | Self::A)
    }
}

/// Selects the jockey of the player's chocobo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboJockey {
    /// Cloud, raw `0`; the race also uses Cloud for unknown values.
    Cloud,
    /// Cid, raw `1`.
    Cid,
    /// Tifa, raw `2`.
    Tifa,
}

impl ChocoboJockey {
    /// Returns the jockey index `0..=2` among the jockey models.
    pub fn index(&self) -> usize {
        match self {
            Self::Cloud => 0,
            Self::Cid => 1,
            Self::Tifa => 2,
        }
    }
}

/// Holds the chocobo race setup that the field writes before the race.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChocoboRaceSetup {
    /// Course of the race.
    pub course: ChocoboCourseId,
    /// Whether the race starts at once and ends with the rank result,
    /// without the ticket and result screens.
    pub direct: bool,
    /// Whether the player rides runner 0.
    pub player_rides: bool,
    /// Player jockey.
    pub jockey: ChocoboJockey,
    /// Whether runner 1 is the rival.
    pub rival: bool,
    /// Race class.
    pub class: ChocoboRaceClass,
    /// Stats of the player chocobo; the race uses them when the player rides.
    pub player: ChocoboRunnerStats,
}

/// Holds the Gold Saucer snowboard records of courses A, B and C.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SnowboardRecords {
    /// Best time per course in milliseconds, `0` for none.
    pub best_times: [u32; 3],
    /// Best score per course.
    pub best_scores: [u8; 3],
}

/// Selects the Fort Condor shop units that the story has unlocked.
///
/// The field stores them in the Fort Condor flag byte; the shop reads them at
/// the start of a battle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CondorShopUnlocks {
    /// The shop sells Fire Catapults (raw bit `0x01`).
    pub fire_catapult: bool,
    /// The shop sells Tristoners (raw bit `0x02`).
    pub tristoner: bool,
}

/// Holds the Fort Condor results that `convil_2` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CondorResults {
    /// Player units alive.
    pub units_alive: u8,
    /// Enemies spawned minus enemies alive.
    pub enemies_defeated: u8,
    /// Whether the battle ends in a defeat; `convil_2` then starts the
    /// battle against the attackers.
    pub defeat: bool,
    /// Enemies alive at the battle end, stored in bank 1 byte 175.
    pub enemies_alive: u8,
}

/// Holds the stats of the player chocobo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChocoboRunnerStats {
    /// Name in field text encoding.
    pub name: [u8; 6],
    /// Dash speed in 1/64 course units per frame, from bank 3 bytes `10..=11`.
    pub dash_speed: u16,
    /// Run speed in 1/64 course units per frame, from bank 3 bytes `12..=13`.
    pub run_speed: u16,
    /// Acceleration in percent of the speed difference per frame.
    pub acceleration: u8,
    /// Cooperation: the chance in 64 that the chocobo follows player input.
    pub cooperation: u8,
    /// Intelligence from bank 3 byte 16; the race derives its lane class from it.
    pub intelligence: u8,
    /// Color index.
    pub color: u8,
    /// Stable record byte copied into the runner (meaning not confirmed).
    pub record_byte: u8,
    /// Stamina from bank 3 bytes `26..=27`; dashes drain it during the race.
    pub stamina: u16,
}

impl FF7Memory {
    /// Returns the course of the next bike run.
    pub fn bike_mode(&self) -> BikeMode {
        match self.read_u8(&BankId::Bank2U8, BIKE_COURSE) {
            0 => BikeMode::Story,
            _ => BikeMode::GBike,
        }
    }

    /// Selects the course of the next bike run.
    pub fn set_bike_mode(&mut self, mode: &BikeMode) {
        let value = match mode {
            BikeMode::Story => 0,
            BikeMode::GBike => 1,
        };
        self.write_u8(&BankId::Bank2U8, BIKE_COURSE, value);
    }

    /// Stores the HP ratios of a story bike run for character records 0..=4.
    ///
    /// Each ratio is a fraction of `0xffff`.
    pub fn set_bike_hp_ratios(&mut self, ratios: &[u16; BIKE_HP_RATIO_COUNT]) {
        for (index, ratio) in (0u8..).zip(ratios) {
            self.write_u16(&BankId::Bank2U16, BIKE_HP_RATIOS + index * 2, *ratio);
        }
    }

    /// Scales the current HP of character records 0..=4 by the stored bike HP ratios.
    ///
    /// The result is `max(1, ratio * hp / 0xffff)`, so no character falls to
    /// 0 HP.
    pub fn apply_bike_hp_ratios(&mut self) {
        let ratios: [u16; BIKE_HP_RATIO_COUNT] = array::from_fn(|index| {
            self.read_u16(
                &BankId::Bank2U16,
                u16::from(BIKE_HP_RATIOS) + index as u16 * 2,
            )
        });
        for (record, ratio) in self.savemap.character_records.iter_mut().zip(ratios) {
            let scaled = u32::from(ratio) * u32::from(record.hp_current) / FULL_HP_RATIO;
            record.hp_current = u16::try_from(scaled.max(1)).unwrap_or(u16::MAX);
        }
    }

    /// Returns the best G-Bike score.
    pub fn bike_best_score(&self) -> u16 {
        self.read_u16(&BankId::Bank3U16, u16::from(BIKE_BEST_SCORE))
    }

    /// Stores the score of a G-Bike run and the best score.
    pub fn set_bike_scores(&mut self, score: u16, best: u16) {
        self.write_u16(&BankId::Bank3U16, BIKE_SCORE, score);
        self.write_u16(&BankId::Bank3U16, BIKE_BEST_SCORE, best);
    }

    /// Reads the chocobo race setup.
    ///
    /// A direct race also sets the ride byte to `0xFF`, as the race module
    /// does when it reads the setup.
    pub fn take_chocobo_race_setup(&mut self) -> ChocoboRaceSetup {
        let direct = self.read_u8(&BankId::Bank3U8, CHOCOBO_DIRECT) != 0;
        if direct {
            self.write_u8(&BankId::Bank3U8, CHOCOBO_RIDE, 0xff);
        }
        let byte = |address: u8| self.read_u8(&BankId::Bank3U8, address);
        let word = |address: u8| self.read_u16(&BankId::Bank3U16, u16::from(address));
        let mut name = [0; 6];
        for (offset, slot) in (0u8..).zip(name.iter_mut()) {
            *slot = byte(CHOCOBO_NAME + offset);
        }
        ChocoboRaceSetup {
            course: match byte(CHOCOBO_COURSE) {
                0 => ChocoboCourseId::Long,
                _ => ChocoboCourseId::Short,
            },
            direct,
            player_rides: byte(CHOCOBO_RIDE) != 0,
            jockey: match byte(CHOCOBO_JOCKEY) {
                1 => ChocoboJockey::Cid,
                2 => ChocoboJockey::Tifa,
                _ => ChocoboJockey::Cloud,
            },
            rival: byte(CHOCOBO_RIVAL) != 0,
            class: match byte(CHOCOBO_CLASS) {
                0 => ChocoboRaceClass::C,
                1 => ChocoboRaceClass::B,
                2 => ChocoboRaceClass::A,
                _ => ChocoboRaceClass::S,
            },
            player: ChocoboRunnerStats {
                name,
                dash_speed: word(CHOCOBO_DASH_SPEED),
                run_speed: word(CHOCOBO_RUN_SPEED),
                acceleration: byte(CHOCOBO_ACCELERATION),
                cooperation: byte(CHOCOBO_COOPERATION),
                intelligence: byte(CHOCOBO_INTELLIGENCE),
                color: byte(CHOCOBO_COLOR),
                record_byte: byte(CHOCOBO_RECORD_BYTE),
                stamina: word(CHOCOBO_STAMINA),
            },
        }
    }

    /// Writes a chocobo race setup as the field scripts do.
    pub fn set_chocobo_race_setup(&mut self, setup: &ChocoboRaceSetup) {
        let player = &setup.player;
        for (offset, value) in (0u8..).zip(player.name) {
            self.write_u8(&BankId::Bank3U8, CHOCOBO_NAME + offset, value);
        }
        let course = match setup.course {
            ChocoboCourseId::Long => 0,
            ChocoboCourseId::Short => 1,
        };
        for (address, value) in [
            (CHOCOBO_JOCKEY, setup.jockey.index() as u8),
            (CHOCOBO_COURSE, course),
            (CHOCOBO_DIRECT, u8::from(setup.direct)),
            (CHOCOBO_RIDE, u8::from(setup.player_rides)),
            (CHOCOBO_ACCELERATION, player.acceleration),
            (CHOCOBO_COOPERATION, player.cooperation),
            (CHOCOBO_INTELLIGENCE, player.intelligence),
            (CHOCOBO_COLOR, player.color),
            (CHOCOBO_RECORD_BYTE, player.record_byte),
            (CHOCOBO_RIVAL, u8::from(setup.rival)),
            (CHOCOBO_CLASS, setup.class.index() as u8),
        ] {
            self.write_u8(&BankId::Bank3U8, address, value);
        }
        self.write_u16(&BankId::Bank3U16, CHOCOBO_DASH_SPEED, player.dash_speed);
        self.write_u16(&BankId::Bank3U16, CHOCOBO_RUN_SPEED, player.run_speed);
        self.write_u16(&BankId::Bank3U16, CHOCOBO_STAMINA, player.stamina);
    }

    /// Stores the player rank of a chocobo race, `0` for the winner.
    pub fn set_chocobo_rank(&mut self, rank: u8) {
        self.write_u8(&BankId::Bank3U8, CHOCOBO_RANK, rank);
    }

    /// Stores the prize item of a chocobo race.
    pub fn set_chocobo_prize(&mut self, item: u8) {
        self.write_u8(&BankId::Bank3U8, CHOCOBO_PRIZE, item);
    }

    /// Stores the score of a Speed Square ride.
    pub fn set_coaster_score(&mut self, score: u16) {
        self.write_u16(&BankId::Bank2U16, COASTER_SCORE, score);
    }

    /// Returns the Gold Saucer snowboard records.
    pub fn snowboard_records(&self) -> SnowboardRecords {
        let byte = |address: u8| self.read_u8(&BankId::Bank3U8, address);
        SnowboardRecords {
            best_times: array::from_fn(|course| {
                let base = SNOWBOARD_TIMES + course as u8 * 4;
                u32::from_le_bytes(array::from_fn(|offset| byte(base + offset as u8)))
            }),
            best_scores: array::from_fn(|course| byte(SNOWBOARD_SCORES + course as u8)),
        }
    }

    /// Stores the Gold Saucer snowboard records.
    pub fn set_snowboard_records(&mut self, records: &SnowboardRecords) {
        for (course, time) in records.best_times.iter().enumerate() {
            for (offset, value) in time.to_le_bytes().into_iter().enumerate() {
                let address = SNOWBOARD_TIMES + (course * 4 + offset) as u8;
                self.write_u8(&BankId::Bank3U8, address, value);
            }
        }
        for (course, score) in records.best_scores.iter().enumerate() {
            self.write_u8(&BankId::Bank3U8, SNOWBOARD_SCORES + course as u8, *score);
        }
    }

    /// Returns the snowboard rider selector: `2` Tifa, `8` Cid, other values
    /// Cloud.
    pub fn snowboard_rider(&self) -> u8 {
        self.read_u8(&BankId::Bank3U8, SNOWBOARD_RIDER)
    }

    /// Stores the snowboard rider selector.
    pub fn set_snowboard_rider(&mut self, rider: u8) {
        self.write_u8(&BankId::Bank3U8, SNOWBOARD_RIDER, rider);
    }

    /// Stores the exit route of the Icicle Inn descent: `0`, `1`, `2`, `4`
    /// or `8` by the last course branch.
    pub fn set_snowboard_exit_route(&mut self, route: u8) {
        self.write_u8(&BankId::Bank2U8, SNOWBOARD_EXIT_ROUTE, route);
    }

    /// Returns the submarine mission: `0` story, `1..=5` Gold Saucer.
    pub fn submarine_mission(&self) -> u8 {
        self.read_u8(&BankId::Bank4U8, SUBMARINE_MISSION)
    }

    /// Stores the submarine mission.
    pub fn set_submarine_mission(&mut self, mission: u8) {
        self.write_u8(&BankId::Bank4U8, SUBMARINE_MISSION, mission);
    }

    /// Stores the submarine result: `true` for a success; the following byte
    /// becomes `0`.
    pub fn set_submarine_result(&mut self, success: bool) {
        self.write_u8(&BankId::Bank4U8, SUBMARINE_RESULT, u8::from(success));
        self.write_u8(&BankId::Bank4U8, SUBMARINE_CLEARED, 0);
    }

    /// Returns the Fort Condor battle number as the field stores it; the
    /// module treats values above `6` as `0`.
    pub fn condor_battle(&self) -> u8 {
        self.read_u8(&BankId::Bank1U8, CONDOR_BATTLE)
    }

    /// Stores the Fort Condor battle number.
    pub fn set_condor_battle(&mut self, battle: u8) {
        self.write_u8(&BankId::Bank1U8, CONDOR_BATTLE, battle);
    }

    /// Returns the Fort Condor shop units that the story has unlocked.
    pub fn condor_shop_unlocks(&self) -> CondorShopUnlocks {
        let flags = self.read_u8(&BankId::Bank1U8, CONDOR_FLAGS);
        CondorShopUnlocks {
            fire_catapult: flags & 0x01 != 0,
            tristoner: flags & 0x02 != 0,
        }
    }

    /// Stores the Fort Condor shop unlocks and keeps the other flag bits.
    pub fn set_condor_shop_unlocks(&mut self, unlocks: &CondorShopUnlocks) {
        let flags = self.read_u8(&BankId::Bank1U8, CONDOR_FLAGS) & !0x03;
        let unlocked = u8::from(unlocks.fire_catapult) | (u8::from(unlocks.tristoner) << 1);
        self.write_u8(&BankId::Bank1U8, CONDOR_FLAGS, flags | unlocked);
    }

    /// Stores the Fort Condor results.
    pub fn set_condor_results(&mut self, results: &CondorResults) {
        self.write_u8(&BankId::Bank1U8, CONDOR_UNITS_ALIVE, results.units_alive);
        self.write_u8(
            &BankId::Bank1U8,
            CONDOR_ENEMIES_DEFEATED,
            results.enemies_defeated,
        );
        self.write_u8(&BankId::Bank1U8, CONDOR_DEFEAT, u8::from(results.defeat));
        self.write_u8(
            &BankId::Bank1U8,
            CONDOR_ENEMIES_ALIVE,
            results.enemies_alive,
        );
    }
}
