# Purpose

- Own the shared BGM and SFX backends for the `lifestream` crate.
- Load FF7 music assets into one custom Bevy-playable clip type.
- Load FF7 sound effects from `audio.fmt` / `audio.dat` and provide on-demand WAV construction with loop support.
- Keep music and sound effect playback reusable outside the field module.
- Keep shared sound-effect channel configuration in one resource that audio playback paths can reuse.
- Keep sound-channel ownership for currently playing sound effects so live channel updates can retarget the active sink.
- Own movie audio playback from movie WebM bytes at the music volume, including the hold while its scene is suspended.

# Responsibilities

- Load music, sound effects, and movie audio from game assets.
- Own playback channels, looping, transitions, and playback status.
- Apply script audio controls and application volume preferences.
- Decode audio streams through Bevy and release finished playback.

# Key Files

- [`mod.rs`](./mod.rs): `LifestreamAudioPlugin`, shared audio command message, and playback state resource.
- [`channel.rs`](./channel.rs): `SoundChannels` resource with separate field and battle banks, `SoundChannelPlayback` metadata for active SFX entities, typed channel configuration accessors for all sound channels, immediate channel-volume, pan, and tempo application, timed channel-volume, pan, and tempo transitions, and zero-volume transition stop behavior.
- [`commands.rs`](./commands.rs): Shared audio command message and dispatch into BGM operations.
- [`bgm.rs`](./bgm.rs): BGM control state, playback operations, pause and resume behavior, and volume transitions.
- [`track_cache.rs`](./track_cache.rs): One-time track list initialization, music id resolution, VFS path lookup, decoded clip handle cache, and the music substitutes of the randomizer.
- [`clip.rs`](./clip.rs): Encoded BGM clip asset, source format enum, and clip construction from encoded bytes.
- [`audio_stream.rs`](./audio_stream.rs): Shared Symphonia runtime stream opening for both BGM and SFX decoders.
- [`decoder.rs`](./decoder.rs): Custom Bevy audio decoder for BGM with Symphonia packet streaming, exact internal loop handling, and sample-accurate seek discard.
- [`movie_clip.rs`](./movie_clip.rs): Movie WebM audio clip asset, Symphonia reader, decoder, audio-owned movie playback state and the movie audio hold.
- [`sfx_clip.rs`](./sfx_clip.rs): Sound effect clip asset with loop start + loop end support, startup ramping, and a custom Symphonia decoder.
- [`sfx_cache.rs`](./sfx_cache.rs): `SoundEffectCache` resource — loads `audio.fmt`/`audio.dat` at init, builds and caches `SfxClip` handles on demand, lists the playback kind of every sound, and applies the sound substitutes of the randomizer.
- [`sfx_commands.rs`](./sfx_commands.rs): `PlaySound` and `StopSound` for channel-owned SFX control, typed menu-sound construction, fixed Bevy spatial listener setup for script-authored pan, and the SFX dispatch systems that record which sound channel owns each active SFX entity and preserve already-playing loops on repeated same-channel requests.

- [`pause.rs`](./pause.rs): `PauseAudio` requests that pause and resume every active music and sound sink.
- [`voices.rs`](./voices/mod.rs): Scope-owned finite and looping sound voices that occupy a sound channel or a preloaded sound buffer and replace the earlier playback in that slot, in issue order ([`order.rs`](./voices/order.rs)).

# Integration Links

- Parent source overview: [`../README.md`](README.md)
- Field VM action bridge: [`../field/vm/action/README.md`](../../../lifestream-field/src/vm/README.md)
- VFS integration: [`../vfs/README.md`](../../../lifestream-app/src/vfs/README.md)
- Crate overview: [`../../README.md`](../../../../lifestream/README.md)
- Workspace overview: [`../../../README.md`](../../../../README.md)
- Root overview: [`../../../../README.md`](../../../../README.md)
