//! Sound-domain commands.

use crate::opcode::AkaoChannel;

use lifestream_types::{FrameDuration, SoundChannel, SoundPan, SoundTempo};

impl From<AkaoChannel> for SoundChannel {
    fn from(channel: AkaoChannel) -> Self {
        match channel {
            AkaoChannel::Channel1 => Self::Channel1,
            AkaoChannel::Channel2 => Self::Channel2,
            AkaoChannel::Channel3 => Self::Channel3,
            AkaoChannel::Channel4 => Self::Channel4,
        }
    }
}

/// Describes a sound-domain command emitted by the field VM.
#[derive(Debug, Clone, PartialEq)]
pub enum SoundCommand {
    /// Requests sound-effect playback on the addressed channel.
    PlaySound {
        /// Sound channel that owns the playback.
        channel: SoundChannel,
        /// The resolved AKAO or `audio.fmt` sound-effect ID.
        effect_id: u16,
        /// Normalized stereo pan for this playback request.
        pan: SoundPan,
    },
    /// Play background music.
    PlayMusic {
        /// Music ID in the track list.
        track: u16,
    },
    /// Pauses or resumes the music for AKAO operations `0x98..=0x9B`.
    SetMusicPlaybackState { playing: bool },
    /// Set global sound-effect playback state.
    SetSoundPlaybackState { playing: bool },
    /// Set a sound-channel volume ratio.
    SetSoundChannelVolume { channel: SoundChannel, value: f32 },
    /// Fades a sound-effect channel to a volume ratio over a frame duration.
    TransitionSoundChannelVolume {
        channel: SoundChannel,
        duration: FrameDuration,
        value: f32,
    },
    /// Sets the stereo pan of a sound-effect channel from a raw AKAO pan.
    SetSoundChannelPan {
        channel: SoundChannel,
        pan: SoundPan,
    },
    /// Moves the stereo pan of a sound-effect channel to a target over a frame duration.
    TransitionSoundChannelPan {
        channel: SoundChannel,
        duration: FrameDuration,
        pan: SoundPan,
    },
    /// Sets the tempo of a sound-effect channel from a raw AKAO tempo.
    SetSoundChannelTempo {
        channel: SoundChannel,
        tempo: SoundTempo,
    },
    /// Moves the tempo of a sound-effect channel to a target over a frame duration.
    TransitionSoundChannelTempo {
        channel: SoundChannel,
        duration: FrameDuration,
        tempo: SoundTempo,
    },
    /// Sets the music volume to a raw value from AKAO `0xC0` or `CMUSC`.
    SetMusicVolume { value: u16 },
    /// Transition music volume to a target value.
    TransitionMusicVolume {
        duration: FrameDuration,
        target: u16,
    },
    /// Transition music volume from an explicit starting value.
    TransitionMusicVolumeFrom {
        duration: FrameDuration,
        start: u16,
        target: u16,
    },
    /// Sets the raw music balance from AKAO `0xC8`, which the PC driver ignores.
    SetMusicBalance { balance: u16 },
    /// Transition music balance to a target value.
    TransitionMusicBalance {
        duration: FrameDuration,
        target: u16,
    },
    /// Transition music balance from an explicit starting value.
    TransitionMusicBalanceFrom {
        duration: FrameDuration,
        start: u16,
        target: u16,
    },
    /// Sets the raw music tempo from AKAO `0xD0`.
    SetMusicTempo { value: u16 },
    /// Transition music tempo to a target value.
    TransitionMusicTempo {
        duration: FrameDuration,
        target: u16,
    },
    /// Transition music tempo from an explicit starting value.
    TransitionMusicTempoFrom {
        duration: FrameDuration,
        start: u16,
        target: u16,
    },
    /// Stop the current music playback.
    StopMusic,
    /// Requests a stop on the addressed sound channel.
    StopSound { channel: SoundChannel },
    /// Set the battle music track of the field.
    SetBattleMusic {
        /// Music ID in the `music.idx` table; `0` keeps the current music in
        /// battle.
        track: u16,
    },
    /// Set the post-battle music track and the last field music track.
    ///
    /// Every music request that the music lock does not block emits it before
    /// the playback command, also when a field quirk suppresses playback.
    SetPostBattleMusic {
        /// Music ID in the `music.idx` table; `0` stops music on the battle
        /// return.
        track: u16,
    },
    /// Set track `0` as the post-battle music track; the last field music
    /// track stays unchanged.
    MutePostBattleMusic,
    /// Crossfade to a music track.
    CrossfadeMusic {
        /// Music ID in the `music.idx` table.
        track: u16,
        /// Fade-out duration before the new track starts.
        fade_out: FrameDuration,
        /// Fade-in duration after the new track starts.
        fade_in: FrameDuration,
    },
}
