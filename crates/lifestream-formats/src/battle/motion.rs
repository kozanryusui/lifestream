//! Reads packed battle motion banks and retains exceptional short records.
//!
//! The bank owns record framing and source bytes. Pose decoding uses bounded
//! bit reads and retains native axes and angle units. Asset conversion applies
//! coordinate mapping and builds interpolated runtime motion tracks.
//!
//! [`PackedMotion::encode`] writes poses back into a packed record. It uses
//! the stock delta rules: the smallest numeric rotation mode whose range holds
//! the delta, and the short root translation form where the delta fits.
//! [`MotionEncoding`] holds the choices that the poses do not determine.
//! [`PackedMotion::analyze`] recovers them from a stock record.

use crate::Parsable;

use anyhow::{bail, ensure, Context, Result};
use binrw::BinRead;
use std::io::{Cursor, Read, Seek, SeekFrom};

/// Retains a bank's ordered motion records.
#[derive(Debug)]
pub struct MotionBank {
    /// Motion records in slot order.
    pub records: Vec<PackedMotion>,
}

/// Retains the framing and payload for a motion slot.
#[derive(Debug)]
pub struct PackedMotion {
    /// Joint count including the root, supplied by the record header.
    pub joint_count: u32,
    /// Declared duration in 30 Hz frames, supplied by the record header.
    pub frame_count: u32,
    /// Record-local bytes used for pose decoding or compatibility handling.
    pub payload: MotionPayload,
}

/// Distinguishes bounded packed poses from short records with undefined pose data.
#[derive(Debug)]
pub enum MotionPayload {
    /// Retains a four-byte record whose precision byte and pose lie in the bytes after it.
    ///
    /// The decoder reads the precision byte and a single frame from the bank
    /// bytes that follow the record, as the original does (Helletic Hojo's
    /// right arm, enemy 307, motions 31, 45 and 46).
    Short {
        /// Header word with unresolved semantics, then the stop threshold, which is zero.
        bytes: [u8; 4],
        /// Bank bytes after the record, at most a precision byte and a frame long.
        ///
        /// Bytes past the bank end are absent. The original reads memory that no
        /// file defines there (enemy 307, motions 47 and 48), so decoding fails.
        following: Vec<u8>,
    },
    /// Retains a complete packed header and its record-local bitstream.
    Packed {
        /// Source word with unresolved semantics.
        reserved: u16,
        /// Decoder stopping threshold in consumed bytes, rounded upward after each frame.
        byte_limit: u16,
        /// Rotation precision shift in bits, checked to be at most 12.
        precision: u8,
        /// Source bytes following the header, including any record padding.
        bytes: Vec<u8>,
        /// Bank bytes after the record, one maximum frame long.
        ///
        /// A final frame can continue past the record into these bytes before the
        /// stop threshold ends decoding (Pedestal, enemy 236, motion 0). Bytes past
        /// the bank end are zero, so a frame that crosses it repeats the previous
        /// pose; the original reads undefined memory there (`dada`, `hrda`, `jcda`).
        following: Vec<u8>,
    },
}

/// Supplies a decoded frame before engine coordinate conversion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionPose {
    /// Root XYZ translation in signed native world units.
    pub root_translation: [i16; 3],
    /// Joint Euler XYZ angles in signed raw turn units, with 0x1000 units per turn.
    pub joint_rotations: Vec<[i16; 3]>,
}

/// Reads the record's counts before checking its payload bounds.
#[derive(BinRead)]
#[br(little)]
struct RecordHeader {
    /// Joint count including the root.
    joint_count: u32,
    /// Declared duration in frames.
    frame_count: u32,
    /// Record payload size in bytes.
    byte_count: u32,
}

impl Parsable for MotionBank {
    /// Recognizes named motion banks and converted base-bank members.
    fn is_supported_file_name(filename: &str) -> bool {
        let name = filename.to_ascii_lowercase();
        name.ends_with(".a00")
            || (name.len() == 4
                && name.bytes().all(|byte| byte.is_ascii_lowercase())
                && name.ends_with("da"))
    }

    /// Reads bounded record payloads and requires framing to reach the member end.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let record_count = u32::read_le(reader)?;
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(start))?;
        let remaining = end.checked_sub(start).context("motion bank length")?;
        ensure!(
            u64::from(record_count) * 12 <= remaining,
            "motion record count exceeds bank length"
        );
        let mut records = Vec::new();
        records.try_reserve(usize::try_from(record_count)?)?;
        for index in 0..record_count {
            let header =
                RecordHeader::read(reader).with_context(|| format!("motion {index} header"))?;
            ensure!(
                header.joint_count > 0 && header.frame_count > 0,
                "motion {index} has zero joints or frames"
            );
            let payload_start = reader.stream_position()?;
            ensure!(
                u64::from(header.byte_count) <= end.saturating_sub(payload_start),
                "motion {index} payload exceeds bank length"
            );
            let mut bytes = Vec::new();
            bytes.try_reserve(usize::try_from(header.byte_count)?)?;
            bytes.resize(usize::try_from(header.byte_count)?, 0);
            reader.read_exact(&mut bytes)?;
            let payload = if let Ok(short) = <[u8; 4]>::try_from(bytes.as_slice()) {
                ensure!(
                    header.frame_count == 1,
                    "motion {index} short record declares multiple frames"
                );
                // A precision byte, then 3 * 16 root bits and at most 3 * 12 bits per joint.
                let frame_bytes = u64::from(header.joint_count)
                    .checked_mul(36)
                    .and_then(|bits| bits.checked_add(48))
                    .context("motion frame size overflow")?
                    .div_ceil(8)
                    + 1;
                let position = reader.stream_position()?;
                let available = frame_bytes.min(end.saturating_sub(position));
                let mut following = Vec::new();
                following.try_reserve(usize::try_from(available)?)?;
                following.resize(usize::try_from(available)?, 0);
                reader.read_exact(&mut following)?;
                reader.seek(SeekFrom::Start(position))?;
                MotionPayload::Short {
                    bytes: short,
                    following,
                }
            } else {
                ensure!(
                    bytes.len() >= 5,
                    "motion {index} packed header is truncated"
                );
                let mut payload_reader = Cursor::new(bytes.as_slice());
                let reserved = u16::read_le(&mut payload_reader)?;
                let byte_limit = u16::read_le(&mut payload_reader)?;
                let precision = u8::read(&mut payload_reader)?;
                ensure!(
                    precision <= 12,
                    "motion {index} rotation precision {precision} exceeds 12"
                );
                let bitstream = bytes.get(5..).context("packed motion bitstream")?;
                ensure!(
                    usize::from(byte_limit) <= bitstream.len(),
                    "motion {index} bit limit exceeds its payload"
                );
                // A later frame holds at most 3 * (1 + 16) translation bits and
                // 3 * (1 + 3 + 12) rotation bits per joint.
                let frame_bits = u64::from(header.joint_count)
                    .checked_mul(48)
                    .and_then(|bits| bits.checked_add(51))
                    .context("motion frame size overflow")?;
                let position = reader.stream_position()?;
                let frame_bytes = usize::try_from(frame_bits.div_ceil(8))?;
                let mut following = Vec::new();
                following.try_reserve(frame_bytes)?;
                following.resize(frame_bytes, 0);
                let available = frame_bytes.min(usize::try_from(end.saturating_sub(position))?);
                let in_bank = following
                    .get_mut(..available)
                    .context("motion following bytes")?;
                reader.read_exact(in_bank)?;
                reader.seek(SeekFrom::Start(position))?;
                MotionPayload::Packed {
                    reserved,
                    byte_limit,
                    precision,
                    bytes: bitstream.to_vec(),
                    following,
                }
            };
            records.push(PackedMotion {
                joint_count: header.joint_count,
                frame_count: header.frame_count,
                payload,
            });
        }
        ensure!(
            reader.stream_position()? == end,
            "motion bank has trailing bytes"
        );
        Ok(Self { records })
    }
}

impl MotionBank {
    /// Returns the bytes of the bank: the record count and each record header and payload.
    ///
    /// Packed payloads write their bitstream bytes with the record padding;
    /// the bank bytes after a record are not part of it.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        out.extend_from_slice(&u32::try_from(self.records.len())?.to_le_bytes());
        for record in &self.records {
            let payload = match &record.payload {
                MotionPayload::Short { bytes, .. } => bytes.to_vec(),
                MotionPayload::Packed {
                    reserved,
                    byte_limit,
                    precision,
                    bytes,
                    ..
                } => {
                    let mut payload = Vec::with_capacity(5 + bytes.len());
                    payload.extend_from_slice(&reserved.to_le_bytes());
                    payload.extend_from_slice(&byte_limit.to_le_bytes());
                    payload.push(*precision);
                    payload.extend_from_slice(bytes);
                    payload
                }
            };
            out.extend_from_slice(&record.joint_count.to_le_bytes());
            out.extend_from_slice(&record.frame_count.to_le_bytes());
            out.extend_from_slice(&u32::try_from(payload.len())?.to_le_bytes());
            out.extend_from_slice(&payload);
        }
        Ok(out)
    }
}

/// Most frames that a direct package motion can decode before its stop threshold.
const MAX_DIRECT_FRAMES: u32 = 0xFFFF;

/// Encoding choices of a packed motion that its poses do not determine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionEncoding {
    /// Rotation precision shift in bits, at most 12; angles are multiples of `1 << precision`.
    pub precision: u8,
    /// Stop threshold in stream bytes; `None` uses the bytes that the frames consume, rounded up.
    pub byte_limit: Option<u16>,
    /// Payload byte count; `None` uses `5 + byte_limit` rounded up to a multiple of 4.
    pub payload_length: Option<u32>,
    /// Rotation deltas that use mode 7 although a smaller mode holds them.
    pub forced: Vec<ForcedDelta>,
    /// Stream bit positions after the last frame that are 1, in ascending order.
    ///
    /// A neighbouring four-byte record reads these bits as its pose. The
    /// other bits after the last frame are 0.
    pub tail: Vec<u32>,
}

/// Identifies a rotation delta component of a packed motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForcedDelta {
    /// Zero-based frame; frame 0 has no deltas, so the value is at least 1.
    pub frame: u32,
    /// Zero-based joint, the root included.
    pub joint: u32,
    /// Axis: 0 X, 1 Y, 2 Z.
    pub axis: u8,
}

/// Returns the stock mode of a rotation delta in precision steps: `None` for zero, else 0 to 7.
fn minimal_mode(steps: i32, precision: u8) -> Result<Option<u8>> {
    if steps == 0 {
        return Ok(None);
    }
    if steps == -1 {
        return Ok(Some(0));
    }
    for width in 1..=6u8 {
        let low = 1i32 << (width - 1);
        let high = (1i32 << width) - 1;
        if (low..=high).contains(&steps) || (-high - 1..=-low - 1).contains(&steps) {
            return Ok(Some(width));
        }
    }
    let width = 12 - precision;
    ensure!(
        fits(steps, width),
        "a rotation delta of {steps} steps does not fit {width} bits"
    );
    Ok(Some(7))
}

/// Returns whether `value` fits a signed field of `width` bits; a zero-width field holds 0.
fn fits(value: i32, width: u8) -> bool {
    match width {
        0 => value == 0,
        _ => (-(1i32 << (width - 1))..(1i32 << (width - 1))).contains(&value),
    }
}

/// Writes packed fields most significant bit first.
#[derive(Default)]
struct BitWriter {
    /// Bytes written so far; the last byte can be partial.
    bytes: Vec<u8>,
    /// Number of bits written.
    position: usize,
}

impl BitWriter {
    /// Writes the low `width` bits of `value`, most significant first.
    fn write(&mut self, value: i32, width: u8) {
        for bit in (0..width).rev() {
            if self.position.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> bit) & 1 != 0 {
                if let Some(byte) = self.bytes.last_mut() {
                    *byte |= 1 << (7 - self.position % 8);
                }
            }
            self.position += 1;
        }
    }
}

/// Bank bytes of a packed record: the start of its stream and its stream length, in bytes.
pub struct RecordStream {
    /// Byte offset of the stream in the bank, after the five-byte packed header.
    pub start: usize,
    /// Stream bytes, padding included.
    pub length: usize,
}

impl MotionBank {
    /// Returns the bank bit positions that decoding any record reads, and the stream of each packed record.
    ///
    /// Bit `8 * byte + n` is bit `n` of a byte, counted from the most
    /// significant bit. A packed record reads its consumed stream bits. A
    /// four-byte record reads the byte after it as its precision and, when
    /// that precision is at most 12, a first frame from the following bytes.
    /// Reads past the bank end are not marked.
    pub fn read_mask(bytes: &[u8]) -> Result<(Vec<bool>, Vec<Option<RecordStream>>)> {
        let bank = Self::from_bytes(bytes)?;
        let mut mask = vec![false; 8 * bytes.len()];
        let mut mark = |from: usize, count: usize| {
            for bit in from..from.saturating_add(count) {
                if let Some(slot) = mask.get_mut(bit) {
                    *slot = true;
                }
            }
        };
        let mut streams = Vec::with_capacity(bank.records.len());
        // Records follow the four-byte count; each has a 12-byte header and its payload.
        let mut offset = 4;
        for record in &bank.records {
            let payload = offset + 12;
            match &record.payload {
                MotionPayload::Packed { bytes: stream, .. } => {
                    let start = payload + 5;
                    mark(8 * start, record.consumed_bits()?);
                    streams.push(Some(RecordStream {
                        start,
                        length: stream.len(),
                    }));
                    offset = start + stream.len();
                }
                MotionPayload::Short { .. } => {
                    mark(8 * (payload + 4), 8);
                    if let Some(precision) = bytes.get(payload + 4).filter(|value| **value <= 12) {
                        // Root XYZ in 16 bits each, then XYZ angles of `12 - precision` bits per joint.
                        let joints = usize::try_from(record.joint_count)?;
                        let bits = 48 + joints * 3 * usize::from(12 - precision);
                        mark(8 * (payload + 5), bits);
                    }
                    streams.push(None);
                    offset = payload + 4;
                }
            }
        }
        Ok((mask, streams))
    }
}

impl PackedMotion {
    /// Encodes poses into a packed record with the stock delta rules.
    ///
    /// Every pose must have the joint count of the first pose. Angles are
    /// signed raw accumulator values with 0x1000 units per turn and must be
    /// multiples of `1 << precision`. Bits after the last frame are zero, and
    /// the first payload word is the frame count. Bits past the payload length
    /// are left out; a final frame then reads into the bank bytes that follow.
    pub fn encode(poses: &[MotionPose], encoding: &MotionEncoding) -> Result<Self> {
        let first = poses.first().context("a packed motion needs a frame")?;
        let joint_count = first.joint_rotations.len();
        ensure!(joint_count > 0, "a packed motion needs a joint");
        let precision = encoding.precision;
        ensure!(precision <= 12, "motion precision exceeds 12");
        let step = 1i32 << precision;
        let mut bits = BitWriter::default();
        let mut forced = encoding.forced.iter().peekable();
        let mut previous = first;
        for (frame, pose) in poses.iter().enumerate() {
            ensure!(
                pose.joint_rotations.len() == joint_count,
                "frame {frame} has another joint count"
            );
            let frame = u32::try_from(frame)?;
            for (axis, value) in pose.root_translation.iter().enumerate() {
                if frame == 0 {
                    bits.write(i32::from(*value), 16);
                    continue;
                }
                let delta = i32::from(value.wrapping_sub(previous.root_translation[axis]));
                match delta {
                    -64..=63 => {
                        bits.write(0, 1);
                        bits.write(delta, 7);
                    }
                    _ => {
                        bits.write(1, 1);
                        bits.write(delta, 16);
                    }
                }
            }
            for (joint, rotation) in pose.joint_rotations.iter().enumerate() {
                let joint = u32::try_from(joint)?;
                for (axis, value) in rotation.iter().enumerate() {
                    let value = i32::from(*value);
                    if frame == 0 {
                        ensure!(
                            value % step == 0,
                            "frame 0, joint {joint}: the angle {value} is not a multiple of {step}"
                        );
                        let steps = value / step;
                        let width = 12 - precision;
                        ensure!(
                            fits(steps, width),
                            "frame 0, joint {joint}: the angle {value} does not fit the precision"
                        );
                        bits.write(steps, width);
                        continue;
                    }
                    let old = previous.joint_rotations[joint as usize][axis];
                    let delta = i32::from((value as i16).wrapping_sub(old));
                    ensure!(
                        delta % step == 0,
                        "frame {frame}, joint {joint}: the angle change {delta} is not a multiple of {step}"
                    );
                    let steps = delta / step;
                    let here = ForcedDelta {
                        frame,
                        joint,
                        axis: axis as u8,
                    };
                    let force = forced.peek().is_some_and(|next| **next == here);
                    if force {
                        forced.next();
                    }
                    let mode = match (minimal_mode(steps, precision)?, force) {
                        (None, false) => {
                            bits.write(0, 1);
                            continue;
                        }
                        (_, true) => 7,
                        (Some(mode), false) => mode,
                    };
                    bits.write(1, 1);
                    bits.write(i32::from(mode), 3);
                    match mode {
                        0 => {}
                        7 => bits.write(steps, 12 - precision),
                        width => {
                            let bias = 1i32 << (width - 1);
                            bits.write(
                                if steps < 0 {
                                    steps + bias
                                } else {
                                    steps - bias
                                },
                                width,
                            );
                        }
                    }
                }
            }
            previous = pose;
        }
        ensure!(
            forced.next().is_none(),
            "a forced mode-7 delta names a component that the poses do not have, or the list is not sorted"
        );
        let byte_limit = match encoding.byte_limit {
            Some(limit) => limit,
            None => u16::try_from(bits.position.div_ceil(8))?,
        };
        let length = match encoding.payload_length {
            Some(length) => usize::try_from(length)?,
            None => (5 + usize::from(byte_limit)).next_multiple_of(4),
        };
        let stream = length
            .checked_sub(5)
            .context("the payload length is shorter than the packed header")?;
        ensure!(
            usize::from(byte_limit) <= stream,
            "the byte limit exceeds the payload"
        );
        let used = bits.position;
        let mut bytes = bits.bytes;
        bytes.resize(stream, 0);
        for bit in &encoding.tail {
            let bit = usize::try_from(*bit)?;
            ensure!(
                bit >= used && bit < 8 * stream,
                "tail bit {bit} is not after the last frame inside the payload"
            );
            if let Some(byte) = bytes.get_mut(bit / 8) {
                *byte |= 0x80 >> (bit % 8);
            }
        }
        Ok(Self {
            joint_count: u32::try_from(joint_count)?,
            frame_count: u32::try_from(poses.len())?,
            payload: MotionPayload::Packed {
                reserved: u16::try_from(poses.len())?,
                byte_limit,
                precision,
                bytes,
                following: Vec::new(),
            },
        })
    }

    /// Decodes a packed record and returns its poses and the encoding choices that [`PackedMotion::encode`] needs.
    pub fn analyze(&self) -> Result<(Vec<MotionPose>, MotionEncoding)> {
        let mut forced = Vec::new();
        let (poses, consumed) = self.decode_frames(Some(&mut forced))?;
        let MotionPayload::Packed {
            byte_limit,
            precision,
            bytes,
            ..
        } = &self.payload
        else {
            bail!("short motion record requires a compatibility pose");
        };
        let derived_limit = u16::try_from(consumed.div_ceil(8))?;
        let limit = (*byte_limit != derived_limit).then_some(*byte_limit);
        let length = u32::try_from(5 + bytes.len())?;
        let derived_length = u32::try_from((5 + usize::from(*byte_limit)).next_multiple_of(4))?;
        Ok((
            poses,
            MotionEncoding {
                precision: *precision,
                byte_limit: limit,
                payload_length: (length != derived_length).then_some(length),
                forced,
                tail: Vec::new(),
            },
        ))
    }

    /// Returns the packed record of a direct package motion section: a payload without the record header.
    ///
    /// `joint_count` includes the root. The frame count is the number of
    /// frames that decode before the stop threshold, as the game counts them.
    /// `following` holds the package bytes after the section, which a final
    /// frame can read.
    pub fn from_payload(joint_count: u32, payload: &[u8], following: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(payload);
        let reserved = u16::read_le(&mut cursor)?;
        let byte_limit = u16::read_le(&mut cursor)?;
        let precision = u8::read(&mut cursor)?;
        let bytes = payload
            .get(5..)
            .context("direct motion header is truncated")?;
        let mut record = Self {
            joint_count,
            frame_count: MAX_DIRECT_FRAMES,
            payload: MotionPayload::Packed {
                reserved,
                byte_limit,
                precision,
                bytes: bytes.to_vec(),
                following: following.to_vec(),
            },
        };
        let (frames, _) = record.decode_counted(None, true)?;
        record.frame_count = u32::try_from(frames.len())?;
        Ok(record)
    }

    /// Returns the payload of a packed record without the record header, as a direct package stores it.
    pub fn payload_bytes(&self) -> Result<Vec<u8>> {
        let bytes = MotionBank {
            records: vec![self.clone_framing()],
        }
        .to_bytes()?;
        // The bank count and the record header take 4 + 12 bytes.
        Ok(bytes.get(16..).unwrap_or_default().to_vec())
    }

    /// Returns the record without the bank bytes that follow it.
    fn clone_framing(&self) -> Self {
        Self {
            joint_count: self.joint_count,
            frame_count: self.frame_count,
            payload: match &self.payload {
                MotionPayload::Short { bytes, .. } => MotionPayload::Short {
                    bytes: *bytes,
                    following: Vec::new(),
                },
                MotionPayload::Packed {
                    reserved,
                    byte_limit,
                    precision,
                    bytes,
                    ..
                } => MotionPayload::Packed {
                    reserved: *reserved,
                    byte_limit: *byte_limit,
                    precision: *precision,
                    bytes: bytes.clone(),
                    following: Vec::new(),
                },
            },
        }
    }

    /// Returns the number of stream bits that decoding the record consumes, the final frame included.
    pub fn consumed_bits(&self) -> Result<usize> {
        Ok(self.decode_frames(None)?.1)
    }

    /// Decodes native poses from the record and the bank bytes that follow it.
    ///
    /// Short records decode a single frame from the bytes after them. Complete records must produce their declared
    /// frame count before the rounded consumed-byte count reaches the stop threshold.
    /// Reads past the following bytes return an error.
    pub fn decode(&self) -> Result<Vec<MotionPose>> {
        Ok(self.decode_frames(None)?.0)
    }

    /// Decodes the poses and returns them with the consumed bit count.
    ///
    /// With `forced`, records the mode-7 deltas that a smaller mode holds.
    fn decode_frames(
        &self,
        forced: Option<&mut Vec<ForcedDelta>>,
    ) -> Result<(Vec<MotionPose>, usize)> {
        self.decode_counted(forced, false)
    }

    /// Decodes the poses and returns them with the consumed bit count.
    ///
    /// With `counting`, the frame count is an upper bound and decoding ends
    /// at the stop threshold; otherwise the threshold must end the declared
    /// last frame.
    fn decode_counted(
        &self,
        mut forced: Option<&mut Vec<ForcedDelta>>,
        counting: bool,
    ) -> Result<(Vec<MotionPose>, usize)> {
        let (byte_limit, precision, source) = match &self.payload {
            MotionPayload::Packed {
                byte_limit,
                precision,
                bytes,
                following,
                ..
            } => {
                let mut source = bytes.clone();
                source.extend_from_slice(following);
                (*byte_limit, *precision, source)
            }
            // The precision byte and the frame follow the record; a read past the
            // bank end fails below.
            MotionPayload::Short { bytes, following } => {
                let [.., limit_low, limit_high] = *bytes;
                let (precision, stream) = following
                    .split_first()
                    .context("short motion record has no precision byte in the bank")?;
                (
                    u16::from_le_bytes([limit_low, limit_high]),
                    *precision,
                    stream.to_vec(),
                )
            }
        };
        let byte_limit = &byte_limit;
        let precision = &precision;
        ensure!(*precision <= 12, "motion precision exceeds 12");
        ensure!(
            self.joint_count > 0 && self.frame_count > 0,
            "motion has zero joints or frames"
        );
        let mut bits = MotionBits {
            bytes: &source,
            position: 0,
        };
        let mut pose = MotionPose {
            root_translation: [0; 3],
            joint_rotations: Vec::new(),
        };
        let joint_count = usize::try_from(self.joint_count)?;
        pose.joint_rotations.try_reserve(joint_count)?;
        pose.joint_rotations.resize(joint_count, [0; 3]);
        let mut frames = Vec::new();
        if !counting {
            frames.try_reserve(usize::try_from(self.frame_count)?)?;
        }
        for frame in 0..self.frame_count {
            for axis in &mut pose.root_translation {
                *axis = if frame == 0 {
                    i16::try_from(bits.signed(16)?)?
                } else {
                    let width = if bits.unsigned(1)? == 0 { 7 } else { 16 };
                    axis.wrapping_add(i16::try_from(bits.signed(width)?)?)
                };
            }
            for (joint, rotation) in pose.joint_rotations.iter_mut().enumerate() {
                for (axis, value) in rotation.iter_mut().enumerate() {
                    if frame == 0 {
                        *value = i16::try_from(bits.signed(12 - precision)? << precision)?;
                    } else {
                        let (delta, mode) = bits.rotation_delta(*precision)?;
                        *value = value.wrapping_add(delta as i16);
                        let steps = delta >> precision;
                        if let (Some(list), Some(7)) = (forced.as_deref_mut(), mode) {
                            if minimal_mode(steps, *precision)? != Some(7) {
                                list.push(ForcedDelta {
                                    frame,
                                    joint: u32::try_from(joint)?,
                                    axis: axis as u8,
                                });
                            }
                        }
                    }
                }
            }
            frames.push(pose.clone());
            // The stop threshold uses ceil(bits / 8) after a whole frame.
            let consumed = bits.position.div_ceil(8);
            if consumed >= usize::from(*byte_limit) {
                ensure!(
                    counting || frame + 1 == self.frame_count,
                    "motion ended after {} frames, declared {}",
                    frame + 1,
                    self.frame_count
                );
                return Ok((frames, bits.position));
            }
        }
        bail!(
            "motion bitstream continues after {} declared frames",
            self.frame_count
        )
    }
}

/// Reads packed fields most significant bit first within a record.
struct MotionBits<'a> {
    /// Record-local bitstream bytes, including padding.
    bytes: &'a [u8],
    /// Next unread bit index in the record-local bitstream.
    position: usize,
}

impl MotionBits<'_> {
    /// Reads an unsigned field of at most 16 bits and advances the cursor.
    fn unsigned(&mut self, width: u8) -> Result<u32> {
        ensure!(width <= 16, "motion bit width exceeds 16");
        let mut value = 0u32;
        for _ in 0..width {
            let byte = self.bytes.get(self.position / 8).with_context(|| {
                format!(
                    "motion bitstream is truncated at bit {}, reading {width} bits from {} bytes",
                    self.position,
                    self.bytes.len()
                )
            })?;
            value = (value << 1) | u32::from((byte >> (7 - self.position % 8)) & 1);
            self.position = self
                .position
                .checked_add(1)
                .context("motion bit cursor overflow")?;
        }
        Ok(value)
    }

    /// Reads a signed two's-complement field of at most 16 bits.
    fn signed(&mut self, width: u8) -> Result<i32> {
        let value = i32::try_from(self.unsigned(width)?)?;
        if width > 0 && value & (1 << (width - 1)) != 0 {
            Ok(value - (1 << width))
        } else {
            Ok(value)
        }
    }

    /// Reads a joint-angle delta in raw units with 0x1000 units per turn, and its mode; `None` for an absent delta.
    fn rotation_delta(&mut self, precision: u8) -> Result<(i32, Option<u8>)> {
        if self.unsigned(1)? == 0 {
            return Ok((0, None));
        }
        let mode = u8::try_from(self.unsigned(3)?)?;
        let delta = match mode {
            0 => -1,
            7 => self.signed(12 - precision)?,
            width => {
                let value = self.signed(width)?;
                let bias = 1 << (width - 1);
                value + if value < 0 { -bias } else { bias }
            }
        };
        Ok((delta << precision, Some(mode)))
    }
}
