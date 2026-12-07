//! Loads the optional actor motion banks that Limit attacks play.
//!
//! Each Limit effect identity selects a named `.a00` bank in the battle archive.
//! Party model preparation loads the banks of the character's assigned Limits.
//! A bank holds eight body records followed by eight one-joint weapon records;
//! party motion slots `0x2c..=0x33` select body records 0 through 7. A four-byte
//! short record holds the final pose of the first record in its section.

use super::motion::{self, ActorMotion};
use lifestream_app::vfs::VFS;

use lifestream_formats::battle::{MotionBank, MotionPayload};
use log::warn;

/// Names the motion bank of each Limit effect identity from `0x00` through `0x4f`.
///
/// Effect identities without a bank of their own repeat `blaver`, as the original table does.
/// Effects `0x4d` and `0x4f` play the second actions of Finishing Touch and Blade Beam.
const LIMIT_MOTION_BANKS: [Option<&str>; 80] = [
    Some("blaver"),
    Some("kyou"),
    Some("limcl2"),
    Some("limcl6"),
    Some("limcl3"),
    Some("limcl7"),
    Some("limcl4"),
    Some("hvshot"),
    Some("limbr5"),
    Some("limbr2"),
    Some("limbr6"),
    Some("limbr3"),
    Some("limbr7"),
    Some("limbr4"),
    Some("iyash"),
    Some("limea5"),
    Some("limea2"),
    Some("limea6"),
    Some("limea3"),
    Some("kodo"),
    Some("limea4"),
    Some("limfast"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("limcd1"),
    Some("limcd5"),
    Some("limcd2"),
    Some("limcd6"),
    Some("limcd3"),
    Some("limcd7"),
    Some("limcd4"),
    Some("limsled"),
    Some("limrd5"),
    Some("limsled"),
    Some("limrd6"),
    Some("limrd3"),
    Some("limrd7"),
    Some("limrd4"),
    Some("dice"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("blaver"),
    Some("limyf1"),
    Some("limyf5"),
    Some("limyf2"),
    Some("limyf6"),
    Some("limyf3"),
    Some("limyf7"),
    Some("limyf4"),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some("limcl7"),
    None,
    Some("limcl2"),
];

/// Defines the body records at the front of a Limit bank.
pub(super) const BODY_RECORDS: usize = 8;

/// Holds a Limit effect's converted motion records in bank order.
pub(crate) struct LimitBank<T> {
    /// Limit effect identity that selects the bank.
    pub(crate) effect: u8,
    /// Converted records: bodies 0 through 7, then their one-joint weapon tracks.
    pub(crate) records: Vec<Result<T, String>>,
}

/// Loads and converts the banks of `effects` for a skeleton with `joints` joints.
///
/// A bank that is absent or does not parse is skipped with a warning; its Limit
/// stream then reports the missing motion when it selects a body.
pub(super) fn load(vfs: &VFS, effects: &[u8], joints: usize) -> Vec<LimitBank<ActorMotion>> {
    let mut banks: Vec<LimitBank<ActorMotion>> = Vec::new();
    for effect in effects {
        if banks.iter().any(|bank| bank.effect == *effect) {
            continue;
        }
        let Some(Some(name)) = LIMIT_MOTION_BANKS.get(usize::from(*effect)) else {
            continue;
        };
        let path = format!("ff7/data/battle/{name}.a00");
        let bank: MotionBank = match vfs.get_parsed(&path) {
            Ok(bank) => bank,
            Err(error) => {
                warn!("Limit motion bank {path} is unavailable: {error:#}");
                continue;
            }
        };
        let mut records: Vec<_> = bank
            .records
            .iter()
            .enumerate()
            .map(|(index, source)| {
                let joints = if index < BODY_RECORDS { joints } else { 0 };
                motion::prepare(source, joints)
                    .map_err(|error| format!("Limit bank {name} record {index}: {error:#}"))
            })
            .collect();
        // A short record holds the final pose of its section's first record. The
        // original decodes it from the following records' bytes, which yields an
        // undefined pose (Howling Moon selects body 1 of `limrd7` this way).
        for (index, source) in bank.records.iter().enumerate() {
            if !matches!(source.payload, MotionPayload::Short { .. }) {
                continue;
            }
            let first = if index < BODY_RECORDS {
                0
            } else {
                BODY_RECORDS
            };
            let pose = match records.get(first) {
                Some(Ok(motion)) => motion.frames.last().cloned(),
                _ => None,
            };
            if let (Some(pose), Some(record)) = (pose, records.get_mut(index)) {
                *record = Ok(ActorMotion { frames: vec![pose] });
            }
        }
        banks.push(LimitBank {
            effect: *effect,
            records,
        });
    }
    banks
}
