# Purpose

- Parse audio-related FF7 data files.
- Provide typed lookup data that maps VM music IDs to symbolic track names.
- Parse the sound effect atlas (`audio.fmt`) and construct WAV blobs from `audio.dat`.

# Responsibilities

- Parse music indexes and sound-effect metadata.
- Combine sound metadata and sample data into playable WAV files with loop information.

# Key Files

- [`mod.rs`](./mod.rs): Audio format module entry point.
- [`tracklist.rs`](./tracklist.rs): Parser and lookup type for `music.idx`.
- [`sound_atlas.rs`](./sound_atlas.rs): Parser for `audio.fmt` and WAV construction from `audio.dat`. Provides `SoundAtlas` and `SoundEntry`.

# Integration Links

- Parent source overview: [`../README.md`](../README.md)
- Crate overview: [`../../README.md`](../../README.md)
- Workspace overview: [`../../../README.md`](../../../../README.md)
- Root overview: [`../../../../README.md`](../../../../README.md)
