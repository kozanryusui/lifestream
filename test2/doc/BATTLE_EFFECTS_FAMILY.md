# Battle effect family

The battle effect family is the last part of the battle family of
[PLAN.md](PLAN.md). It covers every member of `battle/magic.lgp` and the loose
files of `battle/`, and reuses the descriptor, motion, P, and TEX codecs of
the [battle model family](BATTLE_MODELS_FAMILY.md). Effect behavior stays in
the executable; this family covers the effect resources, not new effects.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 5,252 members of `magic.lgp`: 36 named model packages (23 effect models with actor streams, 13 Knights of the Round packages) with their `.d`, `.tnn`, `.pnn`, and `.a00` members; the Limit motion banks (`.a00`); effect meshes (`.rsd`, `.p`), textures (`.tex`), and sprite tables (`.s`) of the root and of `blue/`, `effect/`, `item/`, `limit*/`, `magic/`, `special/`, `summon/`, and `weapon/`; loose LMD geometry; the leftover development files (`.geo`, `.hrc`, `.shp`, `.anm`, `.script`). The 15 loose files of `battle/`: `enemy012.dat` and `enemy331.dat` (direct enemy packages), `STAGE57.DAT` (direct stage package), `kage.dat` and `mark.dat` (shadow and marker geometry), `sky_a.lmd`, `sky_c.lmd`, `sky_b.ply`, `sky_d.ply`, and the textures `rain7.tex` and `seffect1.tex` to `seffect3.tex` | Effect programs, timing, and the render descriptors of the executable (executable-owned; see [FORMAT_COVERAGE.md](FORMAT_COVERAGE.md)); new effect identities; glTF exchange (P9) |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every member and file
decompiles to source without byte payloads and rebuilds to identical bytes.
Only documented normalizations may differ, such as the stored addresses of
the [battle model family](BATTLE_MODELS_FAMILY.md).

## Decisions

| Decision | Choice |
| --- | --- |
| Named model packages | The 23 effect models keep their `models/battle/<name>/` folders and get `skeleton.toml`, `parts/`, `textures/`, and `clips/` as the battle.lgp packages. The Knights packages get `models/battle/knight_<nn>/` folders |
| Limit motion banks | `limits/<name>/clips/anim_<n>.motion` with the battle clip source; the folder name is the native stem, such as `limbr2`, because the game data has no readable names for them |
| Effect resources | `effects/<folder>/` mirrors the archive folders and keeps the native stems, because the executable requests the resources by those names. RSDs stay native `.rsd` text, because 160 of them use comment placement, name case, and independent mesh, material, and group names that the field part schema does not hold; the compiler checks their references. Meshes use the mesh source, textures the texture source, sprite tables a new `<stem>.sprites` text source, LMD and PLY geometry new TOML sources |
| Motion leftovers | Bits after the last frame compile to 0, except the bits that a neighbouring four-byte clip reads as its pose: a `tail` record of the clip keeps those that are 1 (39 bits in 9 Limit clips) |
| Direct packages | `enemy012.dat`, `enemy331.dat`, and `STAGE57.DAT` decompile to package folders like the split packages (joints, meshes, motions, the embedded 8-bit TIM as a PNG with its palette), with a key that selects the direct container |
| Development leftovers | The Lisp text files (`.geo`, `.script`) and the HRC text stay text sources. `bomb_a.shp` and `honou.anm` have no known reader and fields of unknown meaning; they stay out of the catalog and come from the stock archive |
| Research | Delegated to a research task, as for the earlier families |
| Raw layer | Lossless raw types next to the consumer types in `lifestream-formats`; the consumer parsers that lifestream uses stay as they are |
