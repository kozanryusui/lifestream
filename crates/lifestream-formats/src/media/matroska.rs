//! Reads the tracks of a Matroska or WebM movie.
//!
//! The PC movies keep their `.avi` names but are Matroska files with a VP8
//! video track and an optional Vorbis audio track.
//! The reader walks the EBML elements of the header and the segment until
//! it has read the track entries; it does not read clusters.
//!
//! EBML elements start with a variable-length ID and a variable-length size.
//! Both use a leading-zero count to give their byte length, which a fixed
//! binary layout cannot describe, so this module reads them by hand.

use anyhow::{bail, ensure, Context, Result};

/// EBML header element.
const EBML: u32 = 0x1a45_dfa3;
/// Document type in the EBML header.
const DOC_TYPE: u32 = 0x4282;
/// Segment element.
const SEGMENT: u32 = 0x1853_8067;
/// Track list of the segment.
const TRACKS: u32 = 0x1654_ae6b;
/// Track entry of the track list.
const TRACK_ENTRY: u32 = 0xae;
/// Track type: 1 video, 2 audio.
const TRACK_TYPE: u32 = 0x83;
/// Codec ID of a track.
const CODEC_ID: u32 = 0x86;
/// Codec settings of a track; a `BITMAPINFOHEADER` for `V_MS/VFW/FOURCC`.
const CODEC_PRIVATE: u32 = 0x63a2;
/// Nanoseconds per frame of a track.
const DEFAULT_DURATION: u32 = 0x0023_e383;
/// Video settings of a track.
const VIDEO: u32 = 0xe0;
/// Frame width in pixels.
const PIXEL_WIDTH: u32 = 0xb0;
/// Frame height in pixels.
const PIXEL_HEIGHT: u32 = 0xba;
/// Audio settings of a track.
const AUDIO: u32 = 0xe1;
/// Sample rate as a float.
const SAMPLING_FREQUENCY: u32 = 0xb5;
/// Audio channels.
const CHANNELS: u32 = 0x9f;
/// Size value of an element of unknown size.
const UNKNOWN_SIZE: u64 = u64::MAX;

/// Track of a movie.
#[derive(Clone, Debug, Default)]
pub struct MovieTrack {
    /// Track type: 1 video, 2 audio.
    pub kind: u64,
    /// Codec ID, such as `V_VP8`, `V_MS/VFW/FOURCC`, or `A_VORBIS`.
    pub codec: String,
    /// Compression FourCC of a `V_MS/VFW/FOURCC` track, such as `VP80`.
    pub fourcc: Option<[u8; 4]>,
    /// Nanoseconds per frame, when the track states it.
    pub frame_duration: Option<u64>,
    /// Frame width and height in pixels of a video track.
    pub frame_size: Option<(u64, u64)>,
    /// Sample rate of an audio track.
    pub sample_rate: Option<f64>,
    /// Channels of an audio track.
    pub channels: Option<u64>,
}

/// Container type and tracks of a movie.
#[derive(Clone, Debug)]
pub struct MovieInfo {
    /// EBML document type: `matroska` or `webm`.
    pub doc_type: String,
    /// Tracks in file order.
    pub tracks: Vec<MovieTrack>,
}

/// Reads a variable-length integer at `offset` and returns its value and byte length.
///
/// `keep_marker` keeps the length marker bit, as element IDs do.
fn varint(bytes: &[u8], offset: usize, keep_marker: bool) -> Result<(u64, usize)> {
    let first = *bytes.get(offset).context("EBML value exceeds the file")?;
    ensure!(first != 0, "EBML value at {offset:#x} has no length marker");
    let length = first.leading_zeros() as usize + 1;
    let mut value = u64::from(match keep_marker {
        true => first,
        false => first & 0xffu8.checked_shr(length as u32).unwrap_or(0),
    });
    for index in 1..length {
        let byte = *bytes
            .get(offset + index)
            .context("EBML value exceeds the file")?;
        value = value << 8 | u64::from(byte);
    }
    // A size with all value bits set is an unknown size.
    if !keep_marker && value == (1u64 << (7 * length)) - 1 {
        return Ok((UNKNOWN_SIZE, length));
    }
    Ok((value, length))
}

/// Element of an EBML level: ID, start of its data, and end of its data.
struct Element {
    /// Element ID with its marker bits.
    id: u32,
    /// Offset of the element data.
    start: usize,
    /// Offset after the element data.
    end: usize,
}

/// Reads the element header at `offset`; `limit` bounds an element of unknown size.
fn element(bytes: &[u8], offset: usize, limit: usize) -> Result<Element> {
    let (id, id_length) = varint(bytes, offset, true)?;
    let (size, size_length) = varint(bytes, offset + id_length, false)?;
    let start = offset + id_length + size_length;
    let end = match size {
        UNKNOWN_SIZE => limit,
        size => start
            .checked_add(usize::try_from(size)?)
            .context("EBML element size overflow")?,
    };
    ensure!(
        end <= limit,
        "EBML element at {offset:#x} exceeds its parent"
    );
    Ok(Element {
        id: u32::try_from(id)?,
        start,
        end,
    })
}

/// Returns the children of the element data from `start` to `end`.
fn children(bytes: &[u8], start: usize, end: usize) -> Result<Vec<Element>> {
    let mut found = Vec::new();
    let mut offset = start;
    while offset < end {
        let child = element(bytes, offset, end)?;
        offset = child.end;
        found.push(child);
    }
    Ok(found)
}

/// Returns the unsigned integer of an element.
fn unsigned(bytes: &[u8], element: &Element) -> Result<u64> {
    let data = bytes
        .get(element.start..element.end)
        .context("EBML element exceeds the file")?;
    ensure!(data.len() <= 8, "EBML integer longer than 8 bytes");
    Ok(data
        .iter()
        .fold(0u64, |value, byte| value << 8 | u64::from(*byte)))
}

/// Returns the float of an element.
fn float(bytes: &[u8], element: &Element) -> Result<f64> {
    let data = bytes
        .get(element.start..element.end)
        .context("EBML element exceeds the file")?;
    match data.len() {
        4 => Ok(f64::from(f32::from_be_bytes([
            data[0], data[1], data[2], data[3],
        ]))),
        8 => Ok(f64::from_be_bytes([
            data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
        ])),
        length => bail!("EBML float with {length} bytes"),
    }
}

/// Returns the text of an element without trailing zero bytes.
fn text(bytes: &[u8], element: &Element) -> Result<String> {
    let data = bytes
        .get(element.start..element.end)
        .context("EBML element exceeds the file")?;
    Ok(String::from_utf8_lossy(data)
        .trim_end_matches('\0')
        .to_string())
}

impl MovieInfo {
    /// Reads the container type and tracks of a movie.
    ///
    /// Fails when the EBML structure is malformed or the segment has no track list.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let header = element(bytes, 0, bytes.len())?;
        ensure!(
            header.id == EBML,
            "the file does not start with an EBML header"
        );
        let doc_type = children(bytes, header.start, header.end)?
            .iter()
            .find(|child| child.id == DOC_TYPE)
            .map(|child| text(bytes, child))
            .transpose()?
            .context("the EBML header has no document type")?;
        let segment = element(bytes, header.end, bytes.len())?;
        ensure!(
            segment.id == SEGMENT,
            "the EBML header is not followed by a segment"
        );
        // Level-1 elements come one after another; the track list comes before the clusters.
        let mut offset = segment.start;
        let tracks = loop {
            ensure!(offset < segment.end, "the segment has no track list");
            let child = element(bytes, offset, segment.end)?;
            if child.id == TRACKS {
                break child;
            }
            offset = child.end;
        };
        let mut found = Vec::new();
        for entry in children(bytes, tracks.start, tracks.end)? {
            if entry.id != TRACK_ENTRY {
                continue;
            }
            let mut track = MovieTrack::default();
            let mut width = None;
            let mut height = None;
            for field in children(bytes, entry.start, entry.end)? {
                match field.id {
                    TRACK_TYPE => track.kind = unsigned(bytes, &field)?,
                    CODEC_ID => track.codec = text(bytes, &field)?,
                    // The compression FourCC is at offset 16 of the BITMAPINFOHEADER.
                    CODEC_PRIVATE => {
                        track.fourcc = bytes
                            .get(field.start + 16..field.start + 20)
                            .filter(|_| field.start + 20 <= field.end)
                            .and_then(|code| <[u8; 4]>::try_from(code).ok())
                    }
                    DEFAULT_DURATION => track.frame_duration = Some(unsigned(bytes, &field)?),
                    VIDEO => {
                        for setting in children(bytes, field.start, field.end)? {
                            match setting.id {
                                PIXEL_WIDTH => width = Some(unsigned(bytes, &setting)?),
                                PIXEL_HEIGHT => height = Some(unsigned(bytes, &setting)?),
                                _ => {}
                            }
                        }
                    }
                    AUDIO => {
                        for setting in children(bytes, field.start, field.end)? {
                            match setting.id {
                                SAMPLING_FREQUENCY => {
                                    track.sample_rate = Some(float(bytes, &setting)?)
                                }
                                CHANNELS => track.channels = Some(unsigned(bytes, &setting)?),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            track.frame_size = width.zip(height);
            found.push(track);
        }
        Ok(Self {
            doc_type,
            tracks: found,
        })
    }
}

impl MovieInfo {
    /// Checks that the movie player can play the movie: a Matroska or WebM
    /// container with a VP8 video track (`V_VP8`, or `V_MS/VFW/FOURCC` with
    /// FourCC `VP80` as in the stock movies) and Vorbis audio tracks only.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            matches!(self.doc_type.as_str(), "matroska" | "webm"),
            "the container is `{}`, not Matroska or WebM",
            self.doc_type
        );
        let video: Vec<&MovieTrack> = self.tracks.iter().filter(|track| track.kind == 1).collect();
        let vp8 = |track: &&MovieTrack| {
            track.codec == "V_VP8"
                || (track.codec == "V_MS/VFW/FOURCC" && track.fourcc == Some(*b"VP80"))
        };
        ensure!(
            video.len() == 1 && video.iter().all(vp8),
            "the movie needs one VP8 video track"
        );
        for track in self.tracks.iter().filter(|track| track.kind == 2) {
            ensure!(
                track.codec == "A_VORBIS",
                "the audio track uses `{}`, not Vorbis",
                track.codec
            );
        }
        Ok(())
    }
}
