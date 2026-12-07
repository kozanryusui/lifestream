# Field family

The field family of [PLAN.md](PLAN.md) covers all nine sections of a field
file and the `field/flevel.lgp` archive. Field scripts, dialog, and music use
the [field language](languages/FIELD.md).

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| Field file header and sections 1 to 8, the field file container, `flevel.lgp` | Field models in `char.lgp` (HRC, RSD, P, TEX, A), the battle family, viewers, new fields |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every stock field
decompiles to source without byte payloads and rebuilds to identical
decompressed section bytes. Only the documented normalizations may differ.
The archive layout is canonical and may differ. Since the
[music and movie family](MEDIA_FAMILY.md), the compressed member is compared
too: the reference LZSS encoder reproduces 694 of the 702 stock streams, and
the other 8 come from another encoder and pass as normalized.

## Decisions

| Decision | Choice |
| --- | --- |
| Inventory | A list of resources with owner and status; no hashes and no release fingerprints |
| Container research | Delegated to a research task, as for the AKAO blocks |
| `fld` parsers | Split into a raw layer that keeps every byte and the consumer layer that lifestream uses; the consumer API stays the same |
| Section writers | binrw writers next to the raw readers in `lifestream-formats` |
| Compression | `formats::common::lzss::compress_lzss`; archive output with the LGP writer |
| Background pages | PNG through the workspace `image` crate |
| Verification | `test2 rebuild`, `tools vfs check --fields`, and a lifestream run of the built `flevel.lgp`; tests on the original game are done by the user |
