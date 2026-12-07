//! WebM demuxing and video stream metadata extraction for field movies.
//!
//! The field movie runtime supplies resolved movie bytes from the VFS. The PC
//! movie files use an `.avi` extension, but their bytes are Matroska/WebM EBML.
//! This module opens the WebM container through OxideAV, identifies the VP8
//! video stream, and owns the worker that decodes video frames into planes for
//! texture upload.

use std::{
    fmt,
    io::Cursor,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

use anyhow::{anyhow, Result};
use oxideav_core::{CodecTag, Demuxer, Error as OxideError, MediaType, RuntimeContext, StreamInfo};

use super::vp8::{MovieVideoFrame, MovieVp8Decoder};

/// Decoded frame buffer capacity between the worker and the main thread.
const WORKER_FRAME_BUFFER_CAPACITY: usize = 5;

/// Maximum decoded worker messages consumed during a movie update.
const MAX_WORKER_MESSAGES_PER_UPDATE: usize = 8;

/// Runtime WebM decoder state for an active movie.
pub struct MovieDecoder {
    /// Stream metadata needed by the field movie runtime.
    pub metadata: MovieStreamMetadata,
    /// Movie bytes used to restart looped playback.
    bytes: Arc<[u8]>,
    /// Movie path used in decode error messages.
    movie_path: String,
    /// Selected VP8 stream used for worker restarts.
    video_stream: StreamInfo,
    /// Background video decode worker.
    worker: MovieVideoWorker,
}

impl fmt::Debug for MovieDecoder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MovieDecoder")
            .field("metadata", &self.metadata)
            .finish_non_exhaustive()
    }
}

impl MovieDecoder {
    /// Opens WebM bytes and extracts stream metadata.
    pub fn open(bytes: Arc<[u8]>, movie_path: &str) -> Result<Self> {
        let context = movie_runtime_context();
        let demuxer = open_webm_demuxer(bytes.clone(), &context, movie_path)?;
        let metadata = MovieStreamMetadata::from_demuxer(&*demuxer, movie_path)?;
        let video_stream = demuxer
            .streams()
            .iter()
            .find(|stream| stream.index == metadata.video.stream_index)
            .cloned()
            .ok_or_else(|| anyhow!("WebM movie {movie_path} lost its selected video stream"))?;
        let worker =
            MovieVideoWorker::start(bytes.clone(), movie_path.to_string(), video_stream.clone())?;

        Ok(Self {
            metadata,
            bytes,
            movie_path: movie_path.to_string(),
            video_stream,
            worker,
        })
    }

    /// Decodes video frames due by the elapsed playback time.
    pub fn decode_due_frame(&mut self, elapsed: Duration) -> Result<Option<MovieVideoFrame>> {
        self.worker.decode_due_frame(elapsed)
    }

    /// Waits up to `timeout` for the first decoded frame of a freshly opened movie.
    ///
    /// Playback start uses it to show frame 0 in the frame that starts the
    /// movie. Returns `None` when the timeout passes or the stream ends first;
    /// later frames then arrive through [`MovieDecoder::decode_due_frame`].
    pub fn wait_first_frame(&mut self, timeout: Duration) -> Result<Option<MovieVideoFrame>> {
        self.worker.wait_first_frame(timeout)
    }

    /// Returns whether the demuxer has reached end of stream.
    pub fn is_finished(&self) -> bool {
        self.worker.finished
    }

    /// Restarts demux and decode state from the start of the video stream.
    pub fn restart(&mut self) -> Result<()> {
        self.worker = MovieVideoWorker::start(
            self.bytes.clone(),
            self.movie_path.clone(),
            self.video_stream.clone(),
        )?;
        Ok(())
    }
}

impl Drop for MovieDecoder {
    fn drop(&mut self) {
        self.worker.stop();
    }
}

/// Background video decode worker state.
struct MovieVideoWorker {
    /// Decoded frame messages from the worker thread.
    receiver: Mutex<Receiver<MovieWorkerMessage>>,
    /// Shared stop flag read by the worker thread.
    stop: Arc<AtomicBool>,
    /// Decoded frame that is not yet due for presentation.
    pending_frame: Option<MovieVideoFrame>,
    /// Whether the worker has reached end of stream or failed.
    finished: bool,
}

impl MovieVideoWorker {
    /// Starts a worker that decodes VP8 frames into tightly packed planes.
    fn start(bytes: Arc<[u8]>, movie_path: String, video_stream: StreamInfo) -> Result<Self> {
        let (sender, receiver) = sync_channel(WORKER_FRAME_BUFFER_CAPACITY);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();

        thread::Builder::new()
            .name(format!("movie-video-{movie_path}"))
            .spawn(move || {
                movie_decode_worker(bytes, movie_path, video_stream, sender, worker_stop);
            })
            .map_err(|error| anyhow!("Could not start movie video worker: {error}"))?;

        Ok(Self {
            receiver: Mutex::new(receiver),
            stop,
            pending_frame: None,
            finished: false,
        })
    }

    /// Polls decoded frames already produced by the worker.
    fn decode_due_frame(&mut self, elapsed: Duration) -> Result<Option<MovieVideoFrame>> {
        let mut latest_frame = None;

        if let Some(frame) = self.pending_frame.take() {
            if frame.presentation_time <= elapsed {
                latest_frame = Some(frame);
            } else {
                self.pending_frame = Some(frame);
                return Ok(None);
            }
        }

        if self.finished {
            return Ok(latest_frame);
        }

        for _ in 0..MAX_WORKER_MESSAGES_PER_UPDATE {
            let message = {
                let receiver = self
                    .receiver
                    .lock()
                    .map_err(|error| anyhow!("Movie video receiver lock is poisoned: {error}"))?;
                receiver.try_recv()
            };

            match message {
                Ok(MovieWorkerMessage::Frame(frame)) => {
                    if frame.presentation_time <= elapsed {
                        latest_frame = Some(frame);
                    } else {
                        self.pending_frame = Some(frame);
                        return Ok(latest_frame);
                    }
                }
                Ok(MovieWorkerMessage::Finished) => {
                    self.finished = true;
                    return Ok(latest_frame);
                }
                Ok(MovieWorkerMessage::Failed(error)) => {
                    self.finished = true;
                    return Err(anyhow!("{error}"));
                }
                Err(TryRecvError::Empty) => return Ok(latest_frame),
                Err(TryRecvError::Disconnected) => {
                    self.finished = true;
                    return Ok(latest_frame);
                }
            }
        }

        Ok(latest_frame)
    }

    /// Blocks until the worker sends its first message or `timeout` passes.
    fn wait_first_frame(&mut self, timeout: Duration) -> Result<Option<MovieVideoFrame>> {
        if self.finished || self.pending_frame.is_some() {
            return Ok(None);
        }
        let message = {
            let receiver = self
                .receiver
                .lock()
                .map_err(|error| anyhow!("Movie video receiver lock is poisoned: {error}"))?;
            receiver.recv_timeout(timeout)
        };
        match message {
            Ok(MovieWorkerMessage::Frame(frame)) => Ok(Some(frame)),
            Ok(MovieWorkerMessage::Finished) | Err(RecvTimeoutError::Disconnected) => {
                self.finished = true;
                Ok(None)
            }
            Ok(MovieWorkerMessage::Failed(error)) => {
                self.finished = true;
                Err(anyhow!("{error}"))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
        }
    }

    /// Signals the worker to stop after its current decode step.
    fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for MovieVideoWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Message sent from the movie decode worker to the main thread.
enum MovieWorkerMessage {
    /// Decoded frame ready for possible upload.
    Frame(MovieVideoFrame),
    /// End of video stream reached.
    Finished,
    /// Decode failed and playback should stop.
    Failed(String),
}

/// Decodes movie video on a background thread.
fn movie_decode_worker(
    bytes: Arc<[u8]>,
    movie_path: String,
    video_stream: StreamInfo,
    sender: SyncSender<MovieWorkerMessage>,
    stop: Arc<AtomicBool>,
) {
    let result = movie_decode_worker_inner(bytes, &movie_path, video_stream, &sender, &stop);
    if let Err(error) = result {
        let _ = sender.send(MovieWorkerMessage::Failed(error.to_string()));
    }
}

/// Runs the worker decode loop.
fn movie_decode_worker_inner(
    bytes: Arc<[u8]>,
    movie_path: &str,
    video_stream: StreamInfo,
    sender: &SyncSender<MovieWorkerMessage>,
    stop: &AtomicBool,
) -> Result<()> {
    let context = movie_runtime_context();
    let mut demuxer = open_webm_demuxer(bytes, &context, movie_path)?;
    let mut video_decoder = MovieVp8Decoder::new(&context.codecs, &video_stream)?;

    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }

        let Some(frame) = decode_next_worker_frame(&mut *demuxer, &mut video_decoder, stop)? else {
            let _ = sender.send(MovieWorkerMessage::Finished);
            return Ok(());
        };

        if sender.send(MovieWorkerMessage::Frame(frame)).is_err() {
            return Ok(());
        }
    }
}

/// Decodes frames until the next visible movie frame is available.
fn decode_next_worker_frame(
    demuxer: &mut dyn Demuxer,
    video_decoder: &mut MovieVp8Decoder,
    stop: &AtomicBool,
) -> Result<Option<MovieVideoFrame>> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(None);
        }

        let packet = match demuxer.next_packet() {
            Ok(packet) => packet,
            Err(OxideError::Eof) => return Ok(None),
            Err(error) => return Err(anyhow!("Could not read WebM packet: {error}")),
        };

        if packet.stream_index != video_decoder.stream_index {
            continue;
        }

        let mut frames = video_decoder.decode_packet(&packet)?;
        if !frames.is_empty() {
            return Ok(Some(frames.remove(0)));
        }
    }
}

/// Creates the OxideAV runtime context for field movies.
fn movie_runtime_context() -> RuntimeContext {
    let mut context = RuntimeContext::new();
    oxideav_vp8::register(&mut context);
    oxideav_mkv::register(&mut context);
    context
}

/// Opens the movie bytes as WebM.
fn open_webm_demuxer(
    bytes: Arc<[u8]>,
    context: &RuntimeContext,
    movie_path: &str,
) -> Result<Box<dyn Demuxer>> {
    let input = Box::new(Cursor::new(bytes));
    context
        .containers
        .open_demuxer("webm", input, &context.codecs)
        .map_err(|error| anyhow!("Failed to open WebM movie {movie_path}: {error}"))
}

/// Movie stream metadata extracted from a WebM file.
#[derive(Clone, Debug)]
pub struct MovieStreamMetadata {
    /// VP8 video stream metadata from the WebM track entry.
    pub video: MovieVideoStream,
}

impl MovieStreamMetadata {
    /// Builds movie metadata from an opened demuxer.
    fn from_demuxer(demuxer: &dyn Demuxer, movie_path: &str) -> Result<Self> {
        let streams = demuxer.streams();
        let video = streams
            .iter()
            .find_map(MovieVideoStream::from_stream)
            .ok_or_else(|| {
                anyhow!("WebM movie {movie_path} does not contain a VP8 video stream")
            })?;

        Ok(Self { video })
    }
}

/// VP8 video stream metadata from a WebM movie.
#[derive(Clone, Copy, Debug)]
pub struct MovieVideoStream {
    /// WebM stream index used by encoded video packets.
    pub stream_index: u32,
    /// Video width in decoded pixels.
    pub width: u32,
    /// Video height in decoded pixels.
    pub height: u32,
    /// Optional frame duration derived from the video stream frame rate.
    pub frame_duration: Option<Duration>,
}

impl MovieVideoStream {
    /// Builds video metadata from a VP8 stream.
    fn from_stream(stream: &StreamInfo) -> Option<Self> {
        if stream.params.media_type != MediaType::Video || !is_vp8_stream(stream) {
            return None;
        }

        let width = stream.params.width?;
        let height = stream.params.height?;

        Some(Self {
            stream_index: stream.index,
            width,
            height,
            frame_duration: stream.params.frame_rate.and_then(duration_from_frame_rate),
        })
    }
}

/// Returns whether a WebM stream describes VP8 video.
fn is_vp8_stream(stream: &StreamInfo) -> bool {
    if stream.params.codec_id.as_str() == "vp8" {
        return true;
    }

    matches!(
        &stream.params.tag,
        Some(CodecTag::Matroska(tag)) if tag == "V_VP8"
    ) || matches!(&stream.params.tag, Some(CodecTag::Fourcc(tag)) if tag == b"VP80" || tag == b"VP8 ")
}

/// Converts positive finite seconds to a [`Duration`].
fn duration_from_seconds(seconds: f64) -> Option<Duration> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }

    Duration::try_from_secs_f64(seconds).ok()
}

/// Converts a positive frame rate to one frame duration.
fn duration_from_frame_rate(frame_rate: oxideav_core::Rational) -> Option<Duration> {
    if frame_rate.num <= 0 || frame_rate.den <= 0 {
        return None;
    }

    duration_from_seconds(frame_rate.invert().as_f64())
}
