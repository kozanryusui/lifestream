# Music and movie family

The music and movie family of [PLAN.md](PLAN.md) P10 covers the music and
movie resources and makes the field file compression match the stock streams.
The minigames stay out of scope: their modding potential is small. Sound
effects and credits have their own families: [sound](SOUND_FAMILY.md) and
[credits](CREDITS_FAMILY.md).

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| Music: `music/music.idx` (track names by music ID), the 94 OGG tracks of `music_ogg/`, and the 4 WAV tracks of `music/`. Movies: the 103 movies of `movies/` and the 2 of `lang-en/movies/` (Matroska with VP8 and Vorbis, despite the `.avi` names), the 123 movie cameras of `cd/moviecam.lgp`, and `list.txt`. Field compression: the LZSS streams of `field/flevel.lgp` | The executable-owned tables: movie names per disc and movie ID routing, the field and world music commands. New music IDs and movie IDs. Re-encoding audio or video. The MIDI files and SF2 sound fonts of `midi/`, which the PC game does not play; they stay out of the catalog and pass through from stock. Minigames, sound effects, credits |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every resource
decompiles to source and rebuilds to identical bytes. OGG, WAV, and
Matroska files are standard formats with editors of their own, so the
media files themselves are the source: test2 copies them and validates what
the game needs from them. They are the only byte payloads that this family
accepts.

## Decisions

| Decision | Choice |
| --- | --- |
| Track list | `music/tracks.toml` lists the 98 track names in music ID order, with the ID as a comment; it compiles to `music.idx` with CRLF lines. The compiler checks the count of 98, the name length of at most 19 bytes, and that every name has an OGG or WAV track. The PC game takes the OGG track names from the executable, so a renamed OGG entry only changes lifestream; the WAV tracks (IDs 15, 65, 88, 97) follow the list |
| Music tracks | `music/<name>.ogg` and `music/<name>.wav`, copied unchanged. The compiler validates the Vorbis stream and the loop comments (`LOOPSTART`/`LoopStart`, `LOOPLENGTH`, `LoopEnd`, in sample frames) against the track length, and the WAV format (PCM or Microsoft ADPCM) and its `smpl` loop. Loop points stay in the files, where audio tools edit them |
| Movies | `movies/<name>.avi` and `movies/en/<name>.avi`, copied unchanged. The compiler validates the Matroska container, a VP8 video track, and an optional Vorbis audio track. The movie clock follows the frame rate of each movie (101 stock movies run at 15 and 4 at 30 frames per second) |
| Movie cameras | `movies/<name>.camera`: a dense text table with a record per movie frame: three axis vectors, position, screen anchor, focal length, and the unexplained word at `0x26` (0 or 1 in stock data). The word at `0x12` repeats the Z component of the Z axis and derives. The executable pairs movies and cameras by its own tables, not by name (`bike.avi` uses `bikeget.cam`), so the compiler does not compare record and frame counts |
| `list.txt` | A DOS directory listing of the cameras from 1997 without a reader; it stays out of the catalog like the battle development leftovers |
| Field compression | The field rebuild compares compressed bytes. `compress_lzss` (Okumura's encoder) reproduces 694 of 702 stock field streams. Six others (`blackbgb`, `frcyo`, `fship_4`, `las0_8`, `las2_1`, `uutai1`) use an LZRW1-style hash encoder; `lifestream-formats` gets it, and `field.toml` selects it with `compression = "hash"`. The live `elm` and `smkin_5` members were rewritten by an earlier encoder of this project; their stock streams use the reference encoder, so no third encoder comes |
| Research | Delegated to a research task, as for the earlier families |
