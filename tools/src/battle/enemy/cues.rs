//! Reports candidate result, sound, and control bytes in actor streams.

use super::bytes::format_preview_limited;

/// Raw actor animation stream opcode that schedules target result display.
const TARGET_RESULT_OPCODE: u8 = 0xa1;

/// Raw actor animation stream opcode that queues an animation sound.
const SOUND_OPCODE: u8 = 0xa3;

/// Candidate target-result cue found in an actor animation stream.
struct TargetResultCue {
    /// Byte offset within the stream.
    stream_offset: usize,
    /// Frame delay before the first target result is displayed.
    start_delay: u8,
    /// Frame interval between target results.
    target_interval: u8,
}

/// Candidate sound cue found in an actor animation stream.
struct SoundCue {
    /// Byte offset within the stream.
    stream_offset: usize,
    /// Battle sound id read by the stream opcode.
    sound_id: u8,
}
/// Prints byte preview and timing cue candidates for an actor animation stream.
pub(super) fn print_stream_summary(stream_id: u8, stream_offset: usize, stream: &[u8]) {
    let target_result_cues = target_result_cues(stream);
    let sound_cues = sound_cues(stream);
    let terminators = opcode_offsets(stream, &[0xc0, 0xff]);

    println!(
        "    stream {stream_id:02}: offset 0x{stream_offset:04x}, length {}, target-result cues {}",
        stream.len(),
        target_result_cues.len()
    );
    println!("      bytes: {}", format_preview_limited(stream, 64));

    for cue in target_result_cues {
        println!(
            "      target-result cue at +0x{:02x}: start-delay {} frames, target-interval {} frames",
            cue.stream_offset, cue.start_delay, cue.target_interval
        );
    }
    for cue in sound_cues {
        println!(
            "      sound cue at +0x{:02x}: sound id 0x{:02x}",
            cue.stream_offset, cue.sound_id
        );
    }
    if !terminators.is_empty() {
        println!(
            "      terminators: {}",
            format_offsets(terminators.as_slice())
        );
    }
}

/// Finds target-result cue opcode bytes with their two operand bytes.
fn target_result_cues(stream: &[u8]) -> Vec<TargetResultCue> {
    let mut cues = Vec::new();
    for offset in opcode_offsets(stream, &[TARGET_RESULT_OPCODE]) {
        let Some(start_delay) = stream.get(offset + 1) else {
            continue;
        };
        let Some(target_interval) = stream.get(offset + 2) else {
            continue;
        };
        cues.push(TargetResultCue {
            stream_offset: offset,
            start_delay: *start_delay,
            target_interval: *target_interval,
        });
    }

    cues
}

/// Finds sound cue opcode bytes with their sound id operand.
fn sound_cues(stream: &[u8]) -> Vec<SoundCue> {
    let mut cues = Vec::new();
    for offset in opcode_offsets(stream, &[SOUND_OPCODE]) {
        let Some(sound_id) = stream.get(offset + 1) else {
            continue;
        };
        cues.push(SoundCue {
            stream_offset: offset,
            sound_id: *sound_id,
        });
    }

    cues
}

/// Returns offsets where a stream byte matches any requested opcode byte.
fn opcode_offsets(stream: &[u8], opcodes: &[u8]) -> Vec<usize> {
    stream
        .iter()
        .enumerate()
        .filter_map(|(offset, byte)| opcodes.contains(byte).then_some(offset))
        .collect()
}

/// Formats stream byte offsets as hexadecimal text.
fn format_offsets(offsets: &[usize]) -> String {
    offsets
        .iter()
        .map(|offset| format!("+0x{offset:02x}"))
        .collect::<Vec<_>>()
        .join(", ")
}
