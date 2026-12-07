# Battle model family

The battle model family of [PLAN.md](PLAN.md) (the rest of P8) covers every
member of `battle/battle.lgp`. It builds on the
[battle data family](BATTLE_DATA_FAMILY.md). The actor streams (`*ab`) use the
[actor language](languages/ACTOR.md); this family covers the other members and
packs the archive.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 11,119 members of `battle.lgp`: 481 descriptors (`*aa`), 481 actor streams (`*ab`, archive packing only), 787 textures (`.Tnn`), 8,979 meshes (`.Pnn` and `.Wnn`), 391 motion banks (`*da`); enemy, party, effect, and stage packages; name comments on native IDs in the existing sources | `magic.lgp` and the loose files of `battle/` (effect meshes, sprite tables, LMD, PLY, direct `ENEMYnnn.DAT` and `STAGE57.DAT` packages): the [battle effect family](BATTLE_EFFECTS_FAMILY.md). glTF exchange (P9) and new package identities |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every member
decompiles to source without byte payloads and rebuilds to identical bytes.
Only documented normalizations may differ, such as the existing actor stream
normalizations of [ACTOR.md](languages/ACTOR.md#rebuilding-stock-files).

## Decisions

| Decision | Choice |
| --- | --- |
| ID comments | Sources keep native IDs. The decompilers add a comment with the resolved name where a source uses an ID, such as `attack = 17 # Bite`. The compiler ignores the comments |
| Folders | Each package is a folder of `models/battle/<name>/`, as the actor streams already do: enemy names, party member names, effect model names. Stages go to `models/stage/stage_<nn>/`, because the game data has no arena names |
| Package files | `skeleton.toml` holds the joint forest and the base motion slot count, as the field models have `skeleton.toml`; the other descriptor words derive from the package kind and files. `parts/p<nn>.mesh` and `weapons/w<nn>.mesh` use the field mesh source; `textures/t<nn>` use the field texture source; `clips/anim_<n>.motion` use the names that actor streams already use. Stage folders have `model.toml` with the stage record |
| Codecs | The P and TEX codecs of the field model family serve the battle members; this family adds the descriptor and packed motion codecs |
| Motions | The source holds signed raw poses, the rotation precision, and the encoding choices that poses do not determine: five forced mode-7 deltas, 14 byte limits, one payload length, and the marker of the four-byte records. The compiler applies the stock mode rule (smallest numeric mode) and the shortest translation form |
| Motion normalizations | Bits after the last decoded frame of a record compile to 0 (3,245 records); the legacy first payload word compiles to the frame count (17 records). No decode reads a changed bit |
| Descriptor address | The descriptor word that the loader overwrites (`+0x30`) compiles to 0, as the stored addresses of the field models |
| Research | Delegated to a research task, as for the earlier families |
| Raw layer | Lossless raw types next to the consumer types in `lifestream-formats`; the consumer parsers that lifestream uses stay as they are |
