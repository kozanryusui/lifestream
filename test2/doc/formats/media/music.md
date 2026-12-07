# Music: `music/`

The music tracks and the list that gives each track its music ID. Field
`song` values, scripts, and battles play music by ID.

## Location

| Catalog path | Native file |
| --- | --- |
| `music/tracks.toml` | `music/music.idx` |
| `music/<name>.ogg` | `music_ogg/<name>.ogg` |
| `music/<name>.wav` | `music/<name>.wav` |

The tracks are ordinary audio files; audio tools edit them, and the
compiler copies them unchanged.

## `tracks.toml`

```toml
schema_version = 1

tracks = [
    "oa", # 1, OGG
    "ob", # 2, OGG
    "dun2", # 3, OGG
]
```

| Key | Type | Effect |
| --- | --- | --- |
| `tracks` | 98 names, each 1 to 19 ASCII letters, digits, or signs | Track of each music ID: the first name is music ID 1. Music ID 0 stops the music. The comment gives the ID and the file kind. |

The PC game takes the names of the OGG tracks from the executable, so
renaming an OGG entry only changes lifestream. The WAV tracks (IDs 15, 65,
88, 97) follow the list.

## Track files

- An OGG track needs Vorbis audio. Loop comments `LOOPSTART` or
  `LoopStart` and `LOOPLENGTH` or `LoopEnd` (in sample frames) make the
  track loop from the start point; the loop must lie inside the track.
  Without loop comments, the track plays once.
- A WAV track needs PCM (format tag 1) or Microsoft ADPCM (format tag 2).
  The first loop of its `smpl` chunk makes it loop; the loop must fit the
  track.

## Invariants

- Exactly 98 names.
- Each name has exactly one file: `<name>.ogg` or `<name>.wav`.
- Every track file has a name in the list.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `tracks` needs 98 track names; the game reads music IDs 1 to 98 `` | Wrong count |
| ``track name `X` needs 1 to 19 ASCII letters, digits, or signs`` | Bad name |
| `no OGG or WAV file for X` | Missing file |
| ``track `X` has both an OGG and a WAV file`` | Two files |
| ``` `tracks.toml` does not list `X`; the game never plays it ``` | File without a name |
| A message from the audio reader | Not Vorbis, a loop outside the track, or an unsupported WAV format |

## Rebuild

Identical.

## Sources

- `test2/src/asset/music.rs`, `crates/lifestream-formats/src/media/`
