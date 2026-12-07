# Sound effect family

The sound effect family of [PLAN.md](PLAN.md) P10 covers `sound/audio.fmt`
and `sound/audio.dat`.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 750 sound slots of `sound/audio.fmt` and their audio data in `sound/audio.dat`: 724 Microsoft ADPCM sounds, 90 of them looping, and 26 unused slots | The executable-owned sound tables: the 17 sounds loaded at start, the system sound IDs, the battle and field sound routing. New sound IDs above 750. Re-encoding audio; test2 has no ADPCM encoder |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): both files decompile to
source and rebuild to identical bytes. As for the music tracks, the sounds
become standard WAV files that audio tools edit, and test2 validates what
the game needs from them.

## Stock facts

Measured on the stock files:

- `audio.fmt` is 750 entries in sound ID order, 54,668 bytes. A used entry
  is 24 header bytes, an 18-byte `WAVEFORMATEX`, and 32 bytes of ADPCM
  data (samples per block and the seven standard coefficient pairs, equal
  in all 724 entries). An unused entry is 42 bytes.
- `audio.dat` holds the audio data in sound ID order without gaps; the
  data offset of every entry derives. The last sound ends at the file end.
- An unused entry has length 0, the running data offset, zero loop words,
  and an 18-byte `WAVEFORMATEX` filled with `0xcd`.
- Formats: mono or stereo, 44,100 Hz, 4 bits, block size 1024 (mono) or
  2048 (stereo). The average byte rate is 21,504 or 43,008 in 620 sounds
  and the standard rate (22,179 or 44,359) in 104 sounds, so it stays per
  sound.
- The header word at `0x0c` is 0 in every entry. Loop start and loop end
  are in decoded PCM bytes, aligned to sample frames, and inside the
  decoded length. Every sound with loop points has the loop flag.

## Decisions

| Decision | Choice |
| --- | --- |
| Sound files | `sound/<id>.wav`, the ID with three digits (`sound/001.wav` to `sound/750.wav`). Each is a standard WAV file: a `fmt ` chunk with the stock `WAVEFORMATEX` and ADPCM data unchanged, a `fact` chunk with the decoded frame count, and a `data` chunk with the stock bytes. A missing file is an unused slot |
| Loops | A looping sound gets a `smpl` chunk with the loop start and end in sample frames, where audio tools edit it. The `smpl` end is the last looped frame; the atlas end is exclusive, so the compiler adds a frame and converts to decoded PCM bytes (frames * 2 * channels), and sets the loop flag |
| Unused slots | Derive: the compiler writes the stock form of an unused entry |
| Compile | `audio.fmt` and `audio.dat` in ID order; lengths and offsets derive. Chunks other than `fmt `, `fact`, `data`, and `smpl` are ignored, so files that audio tools save with extra chunks compile |
| Validation | The game accepts only Microsoft ADPCM (tag 2) and decodes it through the Windows ACM driver, so PCM files are errors with a hint to convert them. Errors: mono or stereo, 4 bits, a block size that holds the block headers, samples per block and coefficient count that match the format, block predictors inside the coefficient table, a loop with `0 <= start < end <= frames`, and sound 750 above `0x20000` bytes without a loop (the streamed path rejects ID 750). Warnings: a format other than the stock profile (44,100 Hz, block size 1024 or 2048, the seven standard coefficients), which depends on the installed ACM driver, and a loop with a nonzero start whose end in PCM bytes is below the data length (the game's buffer lock can fail) |
| Sound names | None: the data has no names, and numeric IDs stay. Names that lifestream or the reverse-engineering notes know (system sounds, the sounds loaded at start) go into the schema documentation, not into file names |
| lifestream | Reads the compiled files through the existing [`SoundAtlas`] parser |
| Research | Delegated to a research task, as for the earlier families |
