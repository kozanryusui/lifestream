# World map family

The world map family of [PLAN.md](PLAN.md) P10 covers every member of
`wm/world_us.lgp` that the world language does not cover, and the loose
terrain files `WM0.MAP` to `WM3.BOT`. The world events (`wm*.ev`) and messages
(`mes`) compile through `lang::world`. The family reuses the field model
codecs of the [field model family](FIELD_MODELS_FAMILY.md) and the TEX codec
of the [field family](FIELD_FAMILY.md). World behavior stays in the
executable; this family covers the resources, not new world features.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 977 model and texture members of `world_us.lgp`: 29 HRC, 228 RSD, 228 P, 77 A, and 415 TEX (model textures, 272 static terrain textures for 294 terrain IDs, the 108 animation frames, sky, overlay, map, and radar textures). The tables `wm.ta`, `field.tbl`, `atn.tbl`, and `enc_w.bin`. The loose terrain files `WM0.MAP`, `WM2.MAP`, `WM3.MAP`, `WM0.BOT`, `WM2.BOT`, and `WM3.BOT` (987 resources) | The executable-owned tables: terrain texture names and UV origins, the animation frame names and targets, the model registry with scales and clip lists, the story terrain replacement rules (see [FORMAT_COVERAGE.md](FORMAT_COVERAGE.md)). The French, German, and Spanish archives. New map families, new terrain blocks, glTF exchange (P9) |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every member and file
decompiles to source without byte payloads and rebuilds to identical bytes.
No byte needs a normalization: the reference LZSS
encoder and the derived block layout reproduce MAP and BOT, and every table
byte has a source value or a derivation.

## Decisions

| Decision | Choice |
| --- | --- |
| Terrain source | A text file for each mesh, `world/<program>/terrain/block_<nn>/mesh_<m>.terrain`, in the dense text table form of [ASSET_SCHEMAS.md](ASSET_SCHEMAS.md): `vertex` records (position, normal), and `triangle` records with three vertex IDs, three raw U/V pairs, the terrain type, the texture ID, and the other attribute bits as named fields. The UVs stay raw; the runtime UV adjustment is not applied. Normals stay in the source: no tested scheme derives more than 64.4% of the stock normals. The fourth position and normal words are always 0 and derive |
| Terrain blocks | `world/<program>/terrain/terrain.toml` lists the blocks in MAP order, including the overworld replacement blocks 63 to 68 with a `# replaces block <n>` comment. Mesh offsets, compressed sizes, stream alignment, and the zero padding derive. A block whose compressed meshes exceed `0xb800` bytes is a compile error, and so is a mesh outside the decoded slot (`4 + 12*T + 16*V <= 0x1200`, at most 122 vertices, at least one triangle) |
| BOT packets | `terrain.toml` lists each BOT packet as four block numbers; the compiler copies the compiled MAP blocks. Every stock BOT block is identical to a MAP block, so BOT has no data of its own |
| Compression | Okumura's binary-tree LZSS encoder with a zero-filled dictionary reproduces all 1,360 stock streams. It goes to `formats::common` and the terrain compiler uses it; MAP and BOT rebuild identical |
| Texture ID comments | Terrain texture IDs stay numbers with a `# <name>` comment. The registry table moves from `lifestream-worldmap` to `formats::world` so that lifestream and test2 read the same table. Done, together with the model registry |
| World models | `models/world/<model>/` with the field model source (`model.toml`, `skeleton.toml`, `parts/`, `textures/`); the folder below `models/world/` selects the family, so `model.toml` has no `kind` key. Folder names come from the executable registry names (`cloud`, `buggy`, `highwind`), with the native HRC stem as a key; all 29 skeletons and 77 clips belong to a registry entry. Clips go to `animations/world/<model>/` |
| Loose textures | Terrain, frame, sky, overlay, and map textures go to `textures/world/<stem>.toml` and `.png` with the texture source |
| Tables | `world/texture_animation/animation.toml` with the `wm.ta` sequences (divisor, VRAM position, frames), the 31 copied event directory records, and a 32 by 32 index PNG per legacy frame; `world/destinations.toml` (`field.tbl`, with `# <field>` comments; the three facing copies derive); `world/encounters.toml` (`enc_w.bin`, with `# formation` comments). `atn.tbl` has no source: the compiler generates `floor(atan(i / 256) * 4096 / (2 * pi))` for its 512 words |
| Research | Delegated to a research task, as for the earlier families |
| Raw layer | Lossless raw types and writers next to the consumer types in `formats::world`; the consumer parsers that lifestream uses stay as they are |
