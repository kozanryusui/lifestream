# Field model family

The field model family of [PLAN.md](PLAN.md) (P7, local models and
animations) covers every member of `field/char.lgp` and the 22 TEX members of
`field/flevel.lgp`. It builds on the [field family](FIELD_FAMILY.md).

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| HRC, RSD, P, A, and TEX of `char.lgp`; the TEX members of `flevel.lgp`; lossless P, TEX, A, HRC, and RSD codecs | Battle model packages of `battle.lgp`, glTF exchange (P9), new model identities |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every field model,
texture, and animation decompiles to source without byte payloads and
rebuilds to identical bytes. Only documented normalizations may differ.

## Decisions

| Decision | Choice |
| --- | --- |
| Model folder names | Readable names, as for battle models: derived from the model labels of the fields that use the skeleton; the native stem stays as a key |
| Shared resources | Textures that several models use go to `textures/field/<name>/`; models reference them |
| Codec scope | The codecs serve every archive; the gate covers the field members, and `vfs check` reports the other archives for information |
| Research | Delegated to a research task, as for the field sections |
| Raw layer | Lossless raw types next to the consumer types in `lifestream-formats`; the consumer API that lifestream uses stays the same |
| Animations | Flat `animations/field/<stem>.anim` files: clips have no readable names, and 640 are shared between skeletons |
| Floats | Written in the shortest form that reads back to the same `f32`; NaNs as a token with their raw bits, such as `nan:ffffffff` |
| Stored memory addresses | P, TEX, and A pointer words that the game replaces at load compile to 0; the rebuild reports them as a documented normalization |
| Polygon leftovers and group edge-start words | The group edge-start word derives from the edge counts. The triangle trailing word (one value per mesh) and the edge-free leftover words (constant per group) stay typed source keys, because no proof excludes every reader |
