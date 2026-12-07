//! VP8 packet decode and YUV plane extraction for field movies.
//!
//! WebM packet timing stays in container time-base ticks. This module converts
//! visible VP8 frames to tightly packed `Yuv420P` planes and preserves the
//! presentation timestamp used by the field movie runtime to decide when a
//! frame becomes visible.

use std::{fmt, time::Duration};

use anyhow::{anyhow, Result};
use oxideav_core::{
    CodecRegistry, Decoder, Error as OxideError, Frame, Packet, StreamInfo, TimeBase, VideoFrame,
    VideoPlane,
};

/// Decoded movie frame ready for planar texture upload.
#[derive(Debug)]
pub struct MovieVideoFrame {
    /// Plane bytes and dimensions in `Yuv420P` order.
    pub planes: MovieYuv420Planes,
    /// Visible frame number reported to the VM in movie frame units.
    pub number: u16,
    /// Presentation time in wall-clock seconds since movie playback started.
    pub presentation_time: Duration,
}

/// Decoded `Yuv420P` plane bytes for a movie frame.
#[derive(Debug)]
pub struct MovieYuv420Planes {
    /// Frame dimensions in decoded movie texture pixels.
    pub dimensions: MovieYuv420Dimensions,
    /// Luma plane in `Yuv420P` order, one byte per decoded movie texture pixel.
    pub y: Vec<u8>,
    /// Chroma-blue plane in `Yuv420P` order, one byte per 2x2 decoded movie texture-pixel block.
    pub u: Vec<u8>,
    /// Chroma-red plane in `Yuv420P` order, one byte per 2x2 decoded movie texture-pixel block.
    pub v: Vec<u8>,
}

/// Dimensions for `Yuv420P` movie planes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovieYuv420Dimensions {
    /// Luma plane width in decoded movie texture pixels.
    pub width: u32,
    /// Luma plane height in decoded movie texture pixels.
    pub height: u32,
    /// Chroma plane width in decoded movie texture pixels after 4:2:0 subsampling.
    pub chroma_width: u32,
    /// Chroma plane height in decoded movie texture pixels after 4:2:0 subsampling.
    pub chroma_height: u32,
    /// Luma plane byte count in tightly packed `R8Unorm` texture bytes.
    pub y_byte_len: usize,
    /// Chroma plane byte count in tightly packed `R8Unorm` texture bytes.
    pub chroma_byte_len: usize,
}

impl MovieYuv420Dimensions {
    /// Builds dimensions for a `Yuv420P` frame.
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let chroma_width = chroma_dimension(width)?;
        let chroma_height = chroma_dimension(height)?;
        let y_byte_len = plane_byte_len(width, height)?;
        let chroma_byte_len = plane_byte_len(chroma_width, chroma_height)?;

        Ok(Self {
            width,
            height,
            chroma_width,
            chroma_height,
            y_byte_len,
            chroma_byte_len,
        })
    }
}

/// Plane name used for error messages.
#[derive(Clone, Copy, Debug)]
enum MovieYuv420Plane {
    /// Luma plane.
    Y,
    /// Chroma-blue plane.
    U,
    /// Chroma-red plane.
    V,
}

impl MovieYuv420Plane {
    /// Returns the log label for this `Yuv420P` plane.
    fn label(&self) -> &'static str {
        match self {
            Self::Y => "Y",
            Self::U => "U",
            Self::V => "V",
        }
    }
}

/// Stateful VP8 decoder for a WebM video stream.
pub(super) struct MovieVp8Decoder {
    /// Stream index for packets consumed by this decoder.
    pub(super) stream_index: u32,
    /// Packet-to-frame decoder registered by `oxideav-vp8`.
    decoder: Box<dyn Decoder>,
    /// Decoded frame width in texture pixels.
    width: u32,
    /// Decoded frame height in texture pixels.
    height: u32,
    /// Next visible frame number in movie frame units.
    next_frame_number: u32,
    /// Last packet presentation time in stream time-base ticks.
    packet_pts: Option<i64>,
    /// Last packet time base used for [`MovieVideoFrame::presentation_time`].
    packet_time_base: TimeBase,
}

impl fmt::Debug for MovieVp8Decoder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MovieVp8Decoder")
            .field("stream_index", &self.stream_index)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("next_frame_number", &self.next_frame_number)
            .finish_non_exhaustive()
    }
}

impl MovieVp8Decoder {
    /// Creates a decoder for the selected VP8 stream.
    pub(super) fn new(codecs: &CodecRegistry, stream: &StreamInfo) -> Result<Self> {
        let width = stream
            .params
            .width
            .ok_or_else(|| anyhow!("VP8 video stream {} has no width", stream.index))?;
        let height = stream
            .params
            .height
            .ok_or_else(|| anyhow!("VP8 video stream {} has no height", stream.index))?;
        let decoder = codecs
            .first_decoder(&stream.params)
            .map_err(|error| anyhow!("Could not create VP8 decoder: {error}"))?;

        Ok(Self {
            stream_index: stream.index,
            decoder,
            width,
            height,
            next_frame_number: 0,
            packet_pts: None,
            packet_time_base: stream.time_base,
        })
    }

    /// Decodes a compressed video packet into visible planar frames.
    pub(super) fn decode_packet(&mut self, packet: &Packet) -> Result<Vec<MovieVideoFrame>> {
        self.packet_pts = packet.pts;
        self.packet_time_base = packet.time_base;
        self.decoder
            .send_packet(packet)
            .map_err(|error| anyhow!("Could not decode VP8 packet: {error}"))?;

        let mut frames = Vec::new();
        loop {
            match self.decoder.receive_frame() {
                Ok(Frame::Video(frame)) => frames.push(self.extract_frame(frame)?),
                Ok(_) => {}
                Err(OxideError::NeedMore) => return Ok(frames),
                Err(OxideError::Eof) => return Ok(frames),
                Err(error) => return Err(anyhow!("Could not receive VP8 frame: {error}")),
            }
        }
    }

    /// Extracts tightly packed planes from a decoded VP8 frame.
    fn extract_frame(&mut self, frame: VideoFrame) -> Result<MovieVideoFrame> {
        let presentation_time = frame
            .pts
            .or(self.packet_pts)
            .and_then(|pts| duration_from_seconds(self.packet_time_base.seconds_of(pts)))
            .unwrap_or_else(|| {
                let frame_seconds = self.source_info_frame_seconds();
                duration_from_seconds(f64::from(self.next_frame_number) * frame_seconds)
                    .unwrap_or(Duration::ZERO)
            });
        let number = u16::try_from(self.next_frame_number).unwrap_or(u16::MAX);
        self.next_frame_number = self.next_frame_number.saturating_add(1);

        let dimensions = MovieYuv420Dimensions::new(self.width, self.height)?;
        let mut planes = frame.planes.into_iter();
        let Some(y_plane) = planes.next() else {
            return Err(anyhow!("VP8 movie frame has no Y plane"));
        };
        let Some(u_plane) = planes.next() else {
            return Err(anyhow!("VP8 movie frame has no U plane"));
        };
        let Some(v_plane) = planes.next() else {
            return Err(anyhow!("VP8 movie frame has no V plane"));
        };
        if planes.next().is_some() {
            return Err(anyhow!("VP8 movie frame has more than 3 planes"));
        }

        Ok(MovieVideoFrame {
            planes: MovieYuv420Planes {
                y: plane_bytes_from_frame(
                    y_plane,
                    dimensions.width,
                    dimensions.height,
                    MovieYuv420Plane::Y,
                )?,
                u: plane_bytes_from_frame(
                    u_plane,
                    dimensions.chroma_width,
                    dimensions.chroma_height,
                    MovieYuv420Plane::U,
                )?,
                v: plane_bytes_from_frame(
                    v_plane,
                    dimensions.chroma_width,
                    dimensions.chroma_height,
                    MovieYuv420Plane::V,
                )?,
                dimensions,
            },
            number,
            presentation_time,
        })
    }

    /// Returns the fallback frame step in seconds.
    fn source_info_frame_seconds(&self) -> f64 {
        self.packet_time_base.seconds_of(1)
    }
}

/// Extracts tightly packed bytes from a decoded video plane.
fn plane_bytes_from_frame(
    video_plane: VideoPlane,
    width: u32,
    height: u32,
    plane_kind: MovieYuv420Plane,
) -> Result<Vec<u8>> {
    let plane_name = plane_kind.label();
    let width = usize::try_from(width).map_err(|error| anyhow!("Invalid frame width: {error}"))?;
    let height =
        usize::try_from(height).map_err(|error| anyhow!("Invalid frame height: {error}"))?;
    if video_plane.stride < width {
        return Err(anyhow!(
            "VP8 movie {plane_name} plane stride {} is smaller than row width {}",
            video_plane.stride,
            width
        ));
    }
    let row_bytes = width;
    let expected_len = row_bytes
        .checked_mul(height)
        .ok_or_else(|| anyhow!("VP8 movie {plane_name} plane is too large"))?;
    let source_len = video_plane
        .stride
        .checked_mul(height)
        .ok_or_else(|| anyhow!("VP8 movie {plane_name} plane stride is too large"))?;

    if video_plane.data.len() < source_len {
        return Err(anyhow!(
            "VP8 movie {plane_name} plane has {} bytes but needs at least {}",
            video_plane.data.len(),
            source_len
        ));
    }

    if video_plane.stride == row_bytes && video_plane.data.len() == expected_len {
        return Ok(video_plane.data);
    }

    let mut bytes = vec![0; expected_len];
    for row in 0..height {
        let source_start = row
            .checked_mul(video_plane.stride)
            .ok_or_else(|| anyhow!("VP8 movie {plane_name} source row offset overflowed"))?;
        let target_start = row
            .checked_mul(row_bytes)
            .ok_or_else(|| anyhow!("VP8 movie {plane_name} target row offset overflowed"))?;
        let source_end = source_start
            .checked_add(row_bytes)
            .ok_or_else(|| anyhow!("VP8 movie {plane_name} source row end overflowed"))?;
        let target_end = target_start
            .checked_add(row_bytes)
            .ok_or_else(|| anyhow!("VP8 movie {plane_name} target row end overflowed"))?;
        bytes[target_start..target_end]
            .copy_from_slice(&video_plane.data[source_start..source_end]);
    }

    Ok(bytes)
}

/// Returns the byte count for a tightly packed movie luma or chroma plane.
fn plane_byte_len(width: u32, height: u32) -> Result<usize> {
    let width = usize::try_from(width).map_err(|error| anyhow!("Invalid plane width: {error}"))?;
    let height =
        usize::try_from(height).map_err(|error| anyhow!("Invalid plane height: {error}"))?;
    width
        .checked_mul(height)
        .ok_or_else(|| anyhow!("VP8 movie plane is too large"))
}

/// Returns the 4:2:0 chroma dimension for a decoded luma dimension.
fn chroma_dimension(size: u32) -> Result<u32> {
    let incremented = size
        .checked_add(1)
        .ok_or_else(|| anyhow!("VP8 movie frame dimension is too large"))?;
    Ok(incremented / 2)
}

/// Converts non-negative finite seconds to a [`Duration`].
fn duration_from_seconds(seconds: f64) -> Option<Duration> {
    if !seconds.is_finite() || seconds < 0.0 {
        return None;
    }

    Duration::try_from_secs_f64(seconds).ok()
}
