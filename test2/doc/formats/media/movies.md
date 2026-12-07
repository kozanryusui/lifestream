# Movies and movie cameras: `movies/`

The full-motion videos, and for each the camera path that places field
models over the video while it plays.

## Location

| Catalog path | Native file |
| --- | --- |
| `movies/<name>.avi` | `movies/<name>.avi` |
| `movies/en/<name>.avi` | `lang-en/movies/<name>.avi` (`ending2`, `jenova_e`) |
| `movies/<name>.camera` | Member `<name>.cam` of `cd/moviecam.lgp`, and its copy in `movies/moviecam.lgp` |

Scripts select movies by ID; the game's movie table maps IDs to files and
cameras (IDs from `0x14` depend on the disc). The decompiled field scripts
name the file in a comment.

## Video files

A movie is a Matroska or WebM file with a VP8 video track (`V_VP8`, or
`V_MS/VFW/FOURCC` with FourCC `VP80`) and only Vorbis audio tracks. Video
tools edit it; the compiler copies it unchanged.

## `<name>.camera`

```text
camera 1
f -3603 -1949 -1 452 -838 -3984 1895 -3505 952 868 654 2352 0 0 3678
```

`camera 1`, then an `f` line per movie frame, in frame order.

| Values | Range | Effect |
| --- | --- | --- |
| 1 to 9: X, Y, Z axes | -32768 to 32767 each | Camera orientation for the frame, in units of 1/4096, as in the [field camera](../field/camera.md). |
| 10 to 12: position | -2147483648 to 2147483647 each | Camera position for the frame, in field units. |
| 13, 14: screen anchor | -32768 to 32767 each | Screen offset, in pixels. |
| 15: focal length | -32768 to 32767 | Zoom for the frame; 0 keeps the previous projection. |

While the movie plays with its camera enabled (the script command
`movie.camera`), the field camera follows these records frame by frame, so
field models stay aligned with the video.

## Invariants

- One `f` line per movie frame; the camera should have as many records as
  the movie has frames.

## Diagnostics

| Message | Cause |
| --- | --- |
| A message from the movie reader | Not Matroska or WebM, no VP8 video track, or a non-Vorbis audio track |
| A line that is not `f` with 15 numbers | Malformed camera record |

## Rebuild

Each native camera record has a word that the compiler derives from the Z
axis, and a final word that the game does not read, which the compiler
writes as 0. Stock files rebuild identical.

## Sources

- `test2/src/asset/movie.rs`
