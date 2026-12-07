//! Parses actor metadata and animation stream pointer tables.
//!
//! Callers select the package role before reading. The container retains member
//! bytes for control-flow decoding; stream slots describe checked entry points.
//! Motion selection, instruction decoding and execution belong to later owners.
//!
//! [`ActorScripts::write`] writes a member from its metadata, stream slots,
//! and the stream bytes that follow the tables.

use anyhow::{bail, ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::Cursor;

/// Selects the pointer layout required by the package's loading role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorScriptLayout {
    /// Reads 32 main slots and the actor preamble used by scene enemies.
    Enemy,
    /// Reads 74 main slots and the actor preamble used by party transformations.
    Party,
    /// Reads eight main slots and preserves the auxiliary metadata region.
    Auxiliary,
    /// Inspects the 24-slot packages for unused enemy ids 365 through 369.
    UnusedEnemyTail,
}

/// Identifies an animation stream entry within its member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSlot {
    /// Represents a zero pointer with no stream.
    Absent,
    /// Represents a pointer equal to the member length.
    Empty,
    /// Starts execution at an in-file byte position.
    Entry {
        /// Member-relative byte offset checked against the payload and member length.
        offset: usize,
    },
}

/// Supplies actor-relative camera position and focus coordinates.
#[derive(BinRead, BinWrite, Debug)]
#[brw(little)]
pub struct ActorCameraAnchor {
    /// Camera position XYZ in native actor-relative world units.
    pub position: [i16; 3],
    /// Camera focus XYZ in native actor-relative world units.
    pub focus: [i16; 3],
}

/// Supplies camera parameters in an actor member.
#[derive(BinRead, BinWrite, Debug)]
#[brw(little)]
pub struct ActorCameraSettings {
    /// XYZ offset multipliers in unsigned fixed-point units with eight fractional bits.
    pub offset_scale: [u16; 3],
    /// Source word with unresolved semantics.
    pub reserved: u16,
    /// Actor-relative camera records selected by slots 0 and 1.
    pub anchors: [ActorCameraAnchor; 2],
    /// Additional actor height in native world units, applied by camera positioning.
    pub height: i16,
    /// Source word with unresolved semantics.
    pub trailing_reserved: u16,
}

/// Supplies dimensions, shadow, and attachment selectors of an actor member.
#[derive(Debug)]
pub struct ActorModelSettings {
    /// Model class.
    ///
    /// - Enemy: a class other than [`ModelClass::Standard`] keeps the displayed
    ///   facing when hit, as [`ActorModelSettings::keeps_facing`] does. The
    ///   game does not keep the value.
    /// - Party: the game keeps the value in the actor slot that holds the
    ///   enemy id of an enemy. [`ModelClass::Standard`] draws equipped weapon
    ///   15 (Ultima Weapon) with an HP-dependent color. Cloud and Sephiroth
    ///   use it. Classes `0x21`, `0x65` and `0x9e` select the render
    ///   exceptions of the enemies with these ids; no stock party model uses them.
    pub class: ModelClass,
    /// Disappearance of an enemy; bits 0 to 5 of the flag word.
    pub disappearance: Disappearance,
    /// Keeps the displayed facing when an action hits the actor; bit `0x40` of the flag word.
    ///
    /// When clear, a hit actor turns toward the executing actor for its reaction.
    /// No stock model sets this bit.
    pub keeps_facing: bool,
    /// Draws the weapon member after the body; bit `0x80` of the flag word.
    ///
    /// Party models draw the equipped weapon; enemy models draw weapon member 0.
    /// Without the bit, no weapon is drawn.
    pub draws_weapon: bool,
    /// High byte of the flag word, not read by the game.
    pub reserved_flags: u8,
    /// Distance used by approach and camera-relative radial placement, in native battle units.
    pub extent: i16,
    /// Shadow under the actor.
    pub shadow: ActorShadow,
    /// Y of the selection pointer, in native battle units (Y points down).
    ///
    /// The pointer is the rotating pyramid that the game draws above the
    /// owner of the open command window, or above the enemy that the open
    /// Manipulate window controls. It follows the actor X/Z but uses this
    /// absolute Y. Its mesh tip is 970 units above this Y.
    ///
    /// For enemies, the Sleep and Silence icons and the Death Sentence and
    /// Numb countdowns use `pointer_y - 900` as their Y.
    pub pointer_y: i16,
    /// Word without effect, in native battle units.
    ///
    /// Actor opcode `e9` stores it in its movement task, but the task does
    /// not read it.
    pub unused_y: i16,
    /// Y of the status icons and countdowns of a party model,
    /// in native battle units (Y points down).
    ///
    /// Enemy models do not read this word; see
    /// [`ActorModelSettings::pointer_y`].
    pub status_y: i16,
    /// Model point indexes used by ground placement; `None` for bytes `0x80` and up.
    ///
    /// No stock model uses such a byte; the writer writes `None` as `0xff`.
    pub attachments: [Option<u8>; 16],
    /// Word whose use is not known.
    pub reserved: u16,
}

/// Describes the shadow of an actor.
#[derive(Clone, Debug)]
pub struct ActorShadow {
    /// Shadow width along X, unsigned Q12 (`0x1000` is the base size).
    pub scale_x: u16,
    /// Shadow width along Z, unsigned Q12 (`0x1000` is the base size).
    pub scale_z: u16,
    /// Placement of the shadow.
    pub offset: ActorShadowOffset,
}

/// Places the shadow of an actor.
#[derive(Clone, Copy, Debug)]
pub enum ActorShadowOffset {
    /// Native word `-1`: the shadow stays at battle X/Z zero.
    Origin,
    /// The shadow follows the actor, shifted along native Z by the value in native battle units.
    Offset(i16),
}

/// Reads and writes the native words of [`ActorModelSettings`].
#[derive(BinRead, BinWrite)]
#[brw(little)]
struct ModelSettingsRecord {
    /// Class marker.
    class: u16,
    /// Disappearance mode in bits 0 to 5, then the facing and weapon bits.
    flags: u8,
    /// High byte of the flag word.
    reserved_flags: u8,
    /// Placement distance.
    extent: i16,
    /// Shadow X and Z scales.
    shadow_scale: [u16; 2],
    /// Shadow offset; `-1` keeps the shadow at the origin.
    shadow_offset: i16,
    /// Selection pointer Y.
    pointer_y: i16,
    /// Word without effect.
    unused_y: i16,
    /// Party status icon Y.
    status_y: i16,
    /// Attachment selector bytes.
    attachments: [u8; 16],
    /// Word whose use is not known.
    reserved: u16,
}

/// Selects a model's class behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelClass {
    /// Raw `0`, the class of most models.
    Standard,
    /// Another raw class.
    Other(u16),
}

/// Selects how a defeated enemy disappears.
///
/// Raw selectors 1 and 10 and selectors 17 and 18 play the same disappearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disappearance {
    /// Raw `0`: darkens the actor toward red over fourteen mutations.
    Red,
    /// Raw `1`: raises and spins the actor over fourteen mutations.
    Spin,
    /// Raw `10`: the same disappearance as [`Disappearance::Spin`].
    SpinAlternate,
    /// Raw `2`: stretches X/Z and collapses Y over fourteen mutations.
    Stretch,
    /// Raw `3`: rotates the actor around Y over fourteen mutations.
    Turn,
    /// Raw `7`: collapses X and rotates the actor over sixteen mutations.
    Flatten,
    /// Raw `8`: collapses Z and raises the actor over sixteen mutations.
    Rise,
    /// Raw `17`: shakes the actor through a long red disappearance.
    LongFade,
    /// Raw `18`: the same disappearance as [`Disappearance::LongFade`].
    LongFadeAlternate,
    /// A selector that starts no finishing disappearance.
    Inactive(u8),
}

impl Disappearance {
    /// Converts a six-bit selector.
    pub fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Red,
            1 => Self::Spin,
            10 => Self::SpinAlternate,
            2 => Self::Stretch,
            3 => Self::Turn,
            7 => Self::Flatten,
            8 => Self::Rise,
            17 => Self::LongFade,
            18 => Self::LongFadeAlternate,
            raw => Self::Inactive(raw),
        }
    }

    /// Returns the six-bit selector.
    pub fn to_raw(&self) -> u8 {
        match self {
            Self::Red => 0,
            Self::Spin => 1,
            Self::SpinAlternate => 10,
            Self::Stretch => 2,
            Self::Turn => 3,
            Self::Flatten => 7,
            Self::Rise => 8,
            Self::LongFade => 17,
            Self::LongFadeAlternate => 18,
            Self::Inactive(raw) => *raw,
        }
    }
}

impl From<ModelSettingsRecord> for ActorModelSettings {
    /// Splits the flag word and types the shadow and attachment fields.
    fn from(record: ModelSettingsRecord) -> Self {
        let [scale_x, scale_z] = record.shadow_scale;
        Self {
            class: match record.class {
                0 => ModelClass::Standard,
                class => ModelClass::Other(class),
            },
            disappearance: Disappearance::from_raw(record.flags & 0x3f),
            keeps_facing: record.flags & 0x40 != 0,
            draws_weapon: record.flags & 0x80 != 0,
            reserved_flags: record.reserved_flags,
            extent: record.extent,
            shadow: ActorShadow {
                scale_x,
                scale_z,
                offset: match record.shadow_offset {
                    -1 => ActorShadowOffset::Origin,
                    offset => ActorShadowOffset::Offset(offset),
                },
            },
            pointer_y: record.pointer_y,
            unused_y: record.unused_y,
            status_y: record.status_y,
            attachments: record.attachments.map(|byte| (byte < 0x80).then_some(byte)),
            reserved: record.reserved,
        }
    }
}

impl From<&ActorModelSettings> for ModelSettingsRecord {
    /// Packs the typed fields into the native words.
    fn from(settings: &ActorModelSettings) -> Self {
        Self {
            class: match settings.class {
                ModelClass::Standard => 0,
                ModelClass::Other(class) => class,
            },
            flags: (settings.disappearance.to_raw() & 0x3f)
                | if settings.keeps_facing { 0x40 } else { 0 }
                | if settings.draws_weapon { 0x80 } else { 0 },
            reserved_flags: settings.reserved_flags,
            extent: settings.extent,
            shadow_scale: [settings.shadow.scale_x, settings.shadow.scale_z],
            shadow_offset: match settings.shadow.offset {
                ActorShadowOffset::Origin => -1,
                ActorShadowOffset::Offset(offset) => offset,
            },
            pointer_y: settings.pointer_y,
            unused_y: settings.unused_y,
            status_y: settings.status_y,
            attachments: settings
                .attachments
                .map(|attachment| attachment.unwrap_or(0xff)),
            reserved: settings.reserved,
        }
    }
}

/// Retains role-specific metadata accompanying the main stream table.
#[derive(Debug)]
pub enum ActorScriptMetadata {
    /// Supplies actor dimensions, camera anchors and optional render streams.
    Actor {
        /// Model settings owned by the actor member.
        model: ActorModelSettings,
        /// Camera settings owned by the actor member.
        camera: ActorCameraSettings,
        /// Eight checked render-substream slots in the member byte arena.
        render_streams: Vec<StreamSlot>,
    },
    /// Holds the header bytes of an auxiliary member, which the game never reads.
    Auxiliary {
        /// Bytes following the auxiliary pointer table.
        reserved: [u8; 24],
    },
}

/// Retains actor metadata, checked entry points and animation member bytes.
#[derive(Debug)]
pub struct ActorScripts {
    /// Role-specific metadata consumed by actor and camera asset conversion.
    pub metadata: ActorScriptMetadata,
    /// Main stream slots in the member's selector order.
    pub streams: Vec<StreamSlot>,
    /// Member-relative byte arena used for instruction decoding and control flow.
    pub bytes: Vec<u8>,
}

impl ActorScripts {
    /// Reads the selected layout and checks every main and render entry point.
    ///
    /// Callers supply the package role from resource loading. The unused tail
    /// layout supports inspection of packages absent from scene formations.
    pub fn from_bytes(bytes: &[u8], layout: &ActorScriptLayout) -> Result<Self> {
        let (count, payload_start) = layout.sizes();
        ensure!(
            bytes.len() >= payload_start,
            "actor member has {} bytes, layout requires at least {payload_start}",
            bytes.len()
        );
        let mut reader = Cursor::new(bytes);
        let mut main_offsets = Vec::with_capacity(count);
        let metadata = if *layout == ActorScriptLayout::Auxiliary {
            for _ in 0..count {
                main_offsets.push(u32::read_le(&mut reader)?);
            }
            let reserved = <[u8; 24]>::read(&mut reader)?;
            ActorScriptMetadata::Auxiliary { reserved }
        } else {
            let model = ActorModelSettings::from(ModelSettingsRecord::read(&mut reader)?);
            let render_offsets = <[u32; 8]>::read_le(&mut reader)?;
            let camera = ActorCameraSettings::read(&mut reader)?;
            for _ in 0..count {
                main_offsets.push(u32::read_le(&mut reader)?);
            }
            let render_streams = resolve_slots(&render_offsets, payload_start, bytes.len())
                .context("render stream table")?;
            ActorScriptMetadata::Actor {
                model,
                camera,
                render_streams,
            }
        };
        let streams = resolve_slots(&main_offsets, payload_start, bytes.len())
            .context("main stream table")?;
        Ok(Self {
            metadata,
            streams,
            bytes: bytes.to_vec(),
        })
    }
}

impl ActorScripts {
    /// Returns the bytes of a member in `layout` with `payload` after the pointer tables.
    ///
    /// Entry offsets of `streams` and `render_streams` are member-relative.
    /// [`StreamSlot::Empty`] writes the member length. `streams` must have the
    /// slot count of the layout; `render_streams` has eight slots for actor
    /// metadata and none for auxiliary metadata.
    pub fn write(
        metadata: &ActorScriptMetadata,
        layout: &ActorScriptLayout,
        streams: &[StreamSlot],
        render_streams: &[StreamSlot],
        payload: &[u8],
    ) -> Result<Vec<u8>> {
        let (count, payload_start) = layout.sizes();
        ensure!(
            streams.len() == count,
            "actor member needs {count} stream slots, got {}",
            streams.len()
        );
        let length = payload_start + payload.len();
        let pointers = |slots: &[StreamSlot]| -> Result<Vec<u32>> {
            slots
                .iter()
                .map(|slot| {
                    Ok(match slot {
                        StreamSlot::Absent => 0,
                        StreamSlot::Empty => u32::try_from(length)?,
                        StreamSlot::Entry { offset } => {
                            ensure!(
                                *offset >= payload_start && *offset < length,
                                "actor stream offset {offset:#x} is outside the payload"
                            );
                            u32::try_from(*offset)?
                        }
                    })
                })
                .collect()
        };
        let mut writer = Cursor::new(Vec::new());
        match (metadata, layout) {
            (ActorScriptMetadata::Auxiliary { reserved }, ActorScriptLayout::Auxiliary) => {
                ensure!(
                    render_streams.is_empty(),
                    "auxiliary members have no render streams"
                );
                pointers(streams)?.write_le(&mut writer)?;
                reserved.write_le(&mut writer)?;
            }
            (ActorScriptMetadata::Actor { model, camera, .. }, layout)
                if *layout != ActorScriptLayout::Auxiliary =>
            {
                ensure!(
                    render_streams.len() == 8,
                    "actor members have eight render streams"
                );
                ModelSettingsRecord::from(model).write_le(&mut writer)?;
                pointers(render_streams)?.write_le(&mut writer)?;
                camera.write_le(&mut writer)?;
                pointers(streams)?.write_le(&mut writer)?;
            }
            _ => bail!("actor metadata does not match the layout"),
        }
        let mut bytes = writer.into_inner();
        ensure!(
            bytes.len() == payload_start,
            "actor header has {} bytes, the layout needs {payload_start}",
            bytes.len()
        );
        bytes.extend_from_slice(payload);
        Ok(bytes)
    }
}

impl ActorScriptLayout {
    /// Returns the number of main stream slots and the byte offset where the stream bytes start.
    pub fn sizes(&self) -> (usize, usize) {
        match self {
            Self::Enemy => (32, 0xe8),
            Self::Party => (74, 0x190),
            Self::Auxiliary => (8, 0x38),
            Self::UnusedEnemyTail => (24, 0xc8),
        }
    }
}

/// Converts member pointers to absent, empty or checked in-file stream slots.
fn resolve_slots(
    offsets: &[u32],
    payload_start: usize,
    byte_count: usize,
) -> Result<Vec<StreamSlot>> {
    offsets
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let offset = usize::try_from(*raw)?;
            if offset == 0 {
                return Ok(StreamSlot::Absent);
            }
            if offset == byte_count {
                return Ok(StreamSlot::Empty);
            }
            ensure!(
                offset >= payload_start && offset < byte_count,
                "stream slot {index} offset {offset:#x} is outside payload {payload_start:#x}..{byte_count:#x}"
            );
            Ok(StreamSlot::Entry { offset })
        })
        .collect()
}
