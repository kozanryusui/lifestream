# Battle data family

The battle data family of [PLAN.md](PLAN.md) (P8 without models) covers
`battle/scene.bin`, `kernel/KERNEL.BIN`, and `kernel/kernel2.bin`. It builds
on the [field model family](FIELD_MODELS_FAMILY.md). The AI scripts and
battle cameras use the [battle AI](languages/BATTLE_AI.md) and
[camera](languages/CAMERA.md) languages.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| Scene collections (enemies, formations, setup cameras, attacks, names, AI arenas), `scene.bin` packing, every `KERNEL.BIN` section including the `scene.bin` block lookup, `kernel2.bin` text | Battle models and motions of `battle.lgp`, battle effects, new formation or enemy identities |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every stock collection,
kernel section, and text table decompiles to source without byte payloads
and rebuilds to identical decompressed bytes. Only documented
normalizations may differ. The compressed streams and the block layout are
canonical; the compiler derives the kernel's block lookup from the layout it
writes.

## Decisions

| Decision | Choice |
| --- | --- |
| Scope | Scene, kernel, and kernel2 together, because a changed scene layout changes the kernel lookup table |
| Compression | gzip streams are canonical; the gate compares decompressed records and sections. `kernel2.bin` compares compressed, because the reference LZSS encoder reproduces its stream |
| Names | Folders and identifiers use the game names of enemies, attacks, items, and other records, made unique as for field models |
| Research | Delegated to a research task, as for the field sections and field models |
| KERNEL text | The `KERNEL.BIN` text sections compile from the `kernel2.bin` text sources in canonical layout; the PC game replaces them at startup, so the rebuild reports this as a documented normalization |
| References | Records reference each other by native ID, and the compiler checks the IDs |
| Raw layer | Lossless raw types next to the consumer types in `lifestream-formats`; the consumer parsers that lifestream uses stay as they are, because they are gameplay projections of the same bytes |
