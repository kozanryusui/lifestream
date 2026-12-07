//! Decompiles and compiles the sound effects of `audio.fmt` and `audio.dat`.
//!
//! | Source | Native file |
//! | --- | --- |
//! | `sound/<id>.wav` | Slot `<id>` of `sound/audio.fmt` and its data in `sound/audio.dat` |
//!
//! The ID has three digits (`sound/001.wav` to `sound/750.wav`); a missing
//! file is an unused slot. Each file is a standard WAV file with Microsoft
//! ADPCM audio that audio tools edit: the `fmt ` chunk holds the format of
//! the slot unchanged, and the `data` chunk the encoded audio. The compiler
//! ignores `fact` and other chunks and derives the frame count from the data.
//!
//! A looping sound has a `smpl` chunk; its first loop gives the loop start
//! and the last looped frame. The atlas stores the loop in decoded PCM
//! bytes with an exclusive end: `start * 2 * channels` and
//! `(last + 1) * 2 * channels`.
//!
//! The game decodes the audio through the Windows ACM driver and plays only
//! Microsoft ADPCM; the compiler checks these rules.

use crate::diagnostic::{Code, Diagnostic};
use crate::output::Output;
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::source::SourceFile;

use anyhow::{Context, Result};
use lifestream_formats::adpcm::{AdpcmFormat, STANDARD_COEFFICIENTS};
use lifestream_formats::media::WavInfo;
use lifestream_formats::{Parsable, SoundAtlas, SoundLoop, SoundSource, SOUND_SLOTS};
use lifestream_vfs::{VFSPath, VFS};
use std::fs;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::{env, process};

/// Native path of the sound formats.
const AUDIO_FMT: &str = "sound/audio.fmt";
/// Native path of the sound data.
const AUDIO_DAT: &str = "sound/audio.dat";
/// Encoded bytes above which a sound without a loop streams on a channel.
const STREAMED_LENGTH: usize = 0x20000;
/// Largest DirectSound secondary buffer in bytes.
const MAX_BUFFER: u64 = 0x0fff_ffff;
/// Sample rate range of the DirectSound frequency.
const SAMPLE_RATES: RangeInclusive<u32> = 100..=100_000;
/// Sample rate of every stock sound.
const STOCK_SAMPLE_RATE: u32 = 44_100;
/// MIDI unity note of the `smpl` chunk: middle C.
const UNITY_NOTE: u32 = 60;

/// Returns the WAV file of a sound: `fmt `, `fact`, an optional `smpl`, and `data`.
fn wav(id: usize, sound: &SoundSource) -> Result<Vec<u8>> {
    let format = AdpcmFormat::from_bytes(&sound.format).with_context(|| format!("sound {id}"))?;
    let frames = format
        .frames(sound.data.len())
        .with_context(|| format!("sound {id}: the data has no valid block layout"))?;
    let bytes_per_frame = 2 * u32::from(format.channels);
    let mut chunks: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"fmt ", sound.format.clone()),
        (b"fact", frames.to_le_bytes().to_vec()),
    ];
    if let Some(sound_loop) = &sound.sound_loop {
        let start = sound_loop.start / bytes_per_frame;
        let last = (sound_loop.end / bytes_per_frame).saturating_sub(1);
        let period = 1_000_000_000 / format.sample_rate.max(1);
        let words = [
            0, 0, period, UNITY_NOTE, 0, 0, 0, 1, 0, 0, 0, start, last, 0, 0,
        ];
        chunks.push((
            b"smpl",
            words.iter().flat_map(|word| word.to_le_bytes()).collect(),
        ));
    }
    chunks.push((b"data", sound.data.clone()));
    let mut body = b"WAVE".to_vec();
    for (id, chunk) in chunks {
        body.extend_from_slice(id);
        body.extend_from_slice(&u32::try_from(chunk.len())?.to_le_bytes());
        body.extend_from_slice(&chunk);
        // Chunks are padded to an even length.
        if chunk.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&u32::try_from(body.len())?.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Returns the catalog files of the sounds by path relative to the catalog.
fn sources(vfs: &VFS) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let fmt = vfs.get(VFSPath::from(format!("ff7/data/{AUDIO_FMT}").as_str()))?;
    let dat = vfs.get(VFSPath::from(format!("ff7/data/{AUDIO_DAT}").as_str()))?;
    let atlas = SoundAtlas::from_bytes(&fmt)?;
    let mut files = Vec::new();
    for (index, sound) in atlas.sources(&dat)?.iter().enumerate() {
        if let Some(sound) = sound {
            let id = index + 1;
            files.push((PathBuf::from(format!("sound/{id:03}.wav")), wav(id, sound)?));
        }
    }
    Ok(files)
}

/// Decompiles the sounds into `catalog/sound/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    for (path, bytes) in sources(vfs)? {
        let target = catalog.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// Returns a checked file of `path` with the given diagnostics.
fn checked(path: &Path, diagnostics: Vec<Diagnostic>) -> CheckedFile {
    CheckedFile {
        source: SourceFile::new(path.to_path_buf(), String::new()),
        diagnostics,
    }
}

/// Reads and checks a sound file; returns the sound and the warnings, or the diagnostics with an error.
fn read(id: usize, bytes: &[u8]) -> Result<(SoundSource, Vec<Diagnostic>), Vec<Diagnostic>> {
    let error = |message: String| vec![Diagnostic::error(Code::Represent, 0..0, message)];
    let info = WavInfo::from_bytes(bytes).map_err(|err| error(format!("{err:#}")))?;
    if info.format != 2 {
        return Err(error(format!(
            "format tag {} is not Microsoft ADPCM (2), the only format that the game plays; \
             convert the file, for example with `ffmpeg -i <in> -c:a adpcm_ms <out>.wav`",
            info.format
        )));
    }
    let format =
        AdpcmFormat::from_bytes(&info.fmt_chunk).map_err(|err| error(format!("{err:#}")))?;
    let data = bytes.get(info.data.clone()).unwrap_or_default();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if !matches!(format.channels, 1 | 2) {
        errors.push(format!(
            "{} channels; the game plays mono or stereo",
            format.channels
        ));
    }
    if format.bits_per_sample != 4 {
        errors.push(format!(
            "{} bits per sample; Microsoft ADPCM has 4",
            format.bits_per_sample
        ));
    }
    if !SAMPLE_RATES.contains(&format.sample_rate) {
        errors.push(format!(
            "sample rate {} is outside the DirectSound range 100 to 100000",
            format.sample_rate
        ));
    }
    let block_frames = format.block_frames(usize::from(format.block_align));
    match block_frames {
        Some(frames) if frames == usize::from(format.samples_per_block) => {}
        Some(frames) => errors.push(format!(
            "{} samples per block; a block of {} bytes holds {frames}",
            format.samples_per_block, format.block_align
        )),
        None => errors.push(format!(
            "the block size {} does not hold the block header of {} bytes",
            format.block_align,
            format.block_header()
        )),
    }
    if format.coefficients.len() < STANDARD_COEFFICIENTS.len() {
        errors.push(format!(
            "{} coefficient pairs; Microsoft ADPCM needs at least {}",
            format.coefficients.len(),
            STANDARD_COEFFICIENTS.len()
        ));
    }
    if let Some((block, predictor)) = format.bad_predictors(data).first() {
        errors.push(format!(
            "block {block} uses predictor {predictor}, outside the {} coefficient pairs",
            format.coefficients.len()
        ));
    }
    if data.is_empty() {
        errors.push("the data chunk is empty".to_string());
    }
    let frames = format.frames(data.len());
    if frames.is_none() && block_frames.is_some() {
        errors.push("the last block is shorter than its block header".to_string());
    }
    let bytes_per_frame = 2 * u64::from(format.channels);
    if frames.is_some_and(|frames| u64::from(frames) * bytes_per_frame > MAX_BUFFER) {
        errors.push("the decoded sound exceeds the largest DirectSound buffer".to_string());
    }
    let profile = format.sample_rate == STOCK_SAMPLE_RATE
        && usize::from(format.block_align) == 1024 * usize::from(format.channels)
        && format.coefficients == STANDARD_COEFFICIENTS;
    if !profile {
        warnings.push(
            "the format differs from the stock profile (44100 Hz, blocks of 1024 bytes per \
             channel, the standard coefficients); playback depends on the installed ACM driver"
                .to_string(),
        );
    }
    let sound_loop = match (info.sampler_loop, frames) {
        (None, _) => None,
        (Some((start, last)), Some(frames)) => {
            if !(start <= last && last < frames) {
                errors.push(format!(
                    "the smpl loop {start} to {last} does not fit the {frames} frames"
                ));
            }
            let to_bytes = |frame: u32| u32::try_from(u64::from(frame) * bytes_per_frame).ok();
            match (to_bytes(start), last.checked_add(1).and_then(to_bytes)) {
                (Some(start), Some(end)) => {
                    if start > 0 && (data.len() as u64) > u64::from(end) {
                        warnings.push(format!(
                            "the loop end of {end} decoded bytes is below the {} data bytes; \
                             the game's buffer lock for a loop with a nonzero start can fail",
                            data.len()
                        ));
                    }
                    Some(SoundLoop { start, end })
                }
                _ => {
                    errors.push("the loop exceeds 4 GiB of decoded data".to_string());
                    None
                }
            }
        }
        (Some(_), None) => None,
    };
    if id == SOUND_SLOTS && sound_loop.is_none() && data.len() > STREAMED_LENGTH {
        errors.push(format!(
            "sound {SOUND_SLOTS} has more than {STREAMED_LENGTH:#x} bytes without a loop; \
             the game streams such sounds and its streamed path rejects ID {SOUND_SLOTS}"
        ));
    }
    let warnings: Vec<Diagnostic> = warnings
        .into_iter()
        .map(|message| Diagnostic::warning(Code::Represent, 0..0, message))
        .collect();
    if !errors.is_empty() {
        let mut diagnostics: Vec<Diagnostic> = errors
            .into_iter()
            .map(|message| Diagnostic::error(Code::Represent, 0..0, message))
            .collect();
        diagnostics.extend(warnings);
        return Err(diagnostics);
    }
    Ok((
        SoundSource {
            format: info.fmt_chunk,
            data: data.to_vec(),
            sound_loop,
        },
        warnings,
    ))
}

/// Compiles `catalog/sound/` into `audio.fmt` and `audio.dat`.
///
/// Returns the diagnostics of every file that has any.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("sound");
    let mut checked_files = Vec::new();
    let mut slots: Vec<Option<SoundSource>> = vec![None; SOUND_SLOTS];
    let mut paths: Vec<PathBuf> = match fs::read_dir(&folder) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "wav"))
            .collect(),
        Err(_) => Vec::new(),
    };
    paths.sort();
    let mut failed = false;
    for path in &paths {
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_default();
        let id = match stem.parse::<usize>() {
            Ok(id) if (1..=SOUND_SLOTS).contains(&id) => id,
            _ => {
                checked_files.push(checked(
                    path,
                    vec![Diagnostic::error(
                        Code::Name,
                        0..0,
                        format!("`{stem}` is not a sound ID from 1 to {SOUND_SLOTS}"),
                    )],
                ));
                failed = true;
                continue;
            }
        };
        let Some(slot) = slots.get_mut(id - 1) else {
            continue;
        };
        if slot.is_some() {
            checked_files.push(checked(
                path,
                vec![Diagnostic::error(
                    Code::Name,
                    0..0,
                    format!("sound {id} has more than one file"),
                )],
            ));
            failed = true;
            continue;
        }
        let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        match read(id, &bytes) {
            Ok((sound, warnings)) => {
                *slot = Some(sound);
                if !warnings.is_empty() {
                    checked_files.push(checked(path, warnings));
                }
            }
            Err(diagnostics) => {
                checked_files.push(checked(path, diagnostics));
                failed = true;
            }
        }
    }
    if !failed {
        let (fmt, dat) = SoundAtlas::write(&slots)?;
        output.write(AUDIO_FMT, fmt)?;
        output.write(AUDIO_DAT, dat)?;
    }
    Ok(checked_files)
}

/// Decompiles the sounds into a scratch catalog, compiles it, and compares both native files with the stock files.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let scratch = env::temp_dir().join(format!("test2-sound-{}", process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let catalog = scratch.join("catalog");
    let compiled = scratch.join("output");
    decompile_all(vfs, &catalog)?;
    let mut output = Output::new(Some(&compiled));
    let checked_files = compile_all(&catalog, &mut output)?;
    let mut report = Report::default();
    for file in &checked_files {
        let message = file
            .diagnostics
            .first()
            .map_or(String::new(), |diagnostic| diagnostic.message.clone());
        report.units.push((
            file.source.path.display().to_string(),
            Outcome::Failed(format!("the source does not compile cleanly: {message}")),
        ));
    }
    for name in [AUDIO_FMT, AUDIO_DAT] {
        let outcome = match fs::read(compiled.join(name)) {
            Ok(rebuilt) => {
                let stock = vfs.get(VFSPath::from(format!("ff7/data/{name}").as_str()))?;
                match first_difference(&stock, &rebuilt) {
                    None => Outcome::Identical,
                    Some(offset) => {
                        Outcome::Failed(format!("the rebuilt file differs from byte {offset:#x}"))
                    }
                }
            }
            Err(_) => Outcome::Failed("the compiler wrote no file".to_string()),
        };
        report.units.push((name.to_string(), outcome));
    }
    // The scratch folder holds only files that this run wrote.
    let _ = fs::remove_dir_all(&scratch);
    Ok(report)
}
