# Sound effects: `sound/<id>.wav`

The sound effects of fields, battles, menus, and the world map. Scripts,
attacks, and triggers play them by sound ID.

## Location

| Catalog path | Native file |
| --- | --- |
| `sound/<id>.wav` | Slot `<id>` of `sound/audio.fmt` and its data in `sound/audio.dat` |

`<id>` has three digits, `001` to `750`, and equals the sound ID. A missing
file is an unused slot. The files are ordinary WAV files that audio tools
edit.

## Format

| Part | Effect |
| --- | --- |
| `fmt ` chunk | The audio format of the slot, stored unchanged. |
| `data` chunk | The encoded audio, stored unchanged. |
| `smpl` chunk, first loop | The sound loops from the loop start to the last looped frame. Without a loop, the sound plays once. |
| Other chunks (`fact`, ...) | Ignored. |

The game plays only Microsoft ADPCM, which it decodes through the Windows
ACM driver. Convert other audio first, for example with
`ffmpeg -i <in> -c:a adpcm_ms <out>.wav`.

## Invariants

- Microsoft ADPCM, mono or stereo, 4 bits, 100 to 100,000 Hz.
- A block size that holds the block headers and agrees with the samples per
  block, at least 7 coefficient pairs, block predictors inside the
  coefficient table, and a last block at least as long as its header.
- The loop lies inside the sound.
- Sound 750 without a loop must be at most `0x20000` bytes: longer sounds
  without a loop are streamed, and the streamed path rejects ID 750.

## Diagnostics

| Message | Severity | Cause |
| --- | --- | --- |
| `` `X` is not a sound ID from 1 to 750 `` | Error | Bad file name |
| `sound N has more than one file` | Error | Two files for one ID |
| A format error from the WAV reader | Error | Any violation of the invariants above |
| A format other than the stock profile (44,100 Hz, 1024-byte blocks per channel, the standard coefficients) | Warning | Playback depends on the installed ACM driver |
| A loop with a nonzero start that ends before the end of the data | Warning | The game's buffer lock can fail |

## Rebuild

The compiler stores the loop in decoded PCM bytes with an exclusive end.
Both native files rebuild identical.

## Sources

- `test2/src/asset/sound.rs`
