# Remaining resources

This family closes the last gaps of the [inventory](../src/inventory.rs)
outside the minigames and the files that the game does not read: the actor
stream rebuild, `lang-en/battle/co.bin`, and `cd/disc_us.lgp`.

## Scope and gate

| Part | In scope | Gate |
| --- | --- | --- |
| A | The 415 battle actor members (`*ab` of `battle.lgp` and the loose `.b` files) | Every member rebuilds identical, or each byte difference has proof from the executable that the game does not read it or treats both forms the same |
| B | `lang-en/battle/co.bin`: the Battle Square handicap table and the TIM member | The handicap table rebuilds to identical decompressed bytes |
| C | The 62 TEX members of `cd/disc_us.lgp`: disc change screens (`disk1_*` to `disk3_*`), game over screens (`e_over_*`), and the character images (`aeris_*`, `barr_*`, `cid_*`, `cloud_*`, `kets_*`, `red_*`, `tifa_*`, `vinc_*`, `yuff_*`) | Every member rebuilds identical apart from the stored addresses, which are 0 as in the earlier texture families |

Out of scope: `disc_fr.lgp`, `disc_gm.lgp`, `disc_sp.lgp` (US release only),
and executable-owned tables (handicap labels and palettes, the disc change
and game over layouts).

## Stock facts

### A: actor streams

`test2 rebuild --language actor` gives 39 identical and 375 normalized
members. Every normalized member decodes to the same source. The byte
differences have five causes (`languages/ACTOR.md`):

| Cause | Stock bytes | Compiler output |
| --- | --- | --- |
| Block gaps | Gaps before a 4-byte boundary sometimes hold other bytes | Zeros |
| Empty streams | The 4 zero bytes of streams without a block are in stock order | Fixed order at the end of the file |
| Second spellings | Two bytes have a second encoding for `place.front` and `finish` | The first encoding |
| `model.mesh` flag | Nonzero values other than 1 | 1 |
| Unreached bytes | Bytes that no stream reaches (228 in `hbab`) | Left out |

The doc states that these have no effect in the game. That statement
predates the rule that a difference needs proof from the executable.

### B: `co.bin`

5,696 bytes with the gzip section framing of `KERNEL.BIN`:

| Section | Id | Decompressed | Content |
| --- | --- | --- | --- |
| 0 | 1 | 15,904 | 4-bit TIM, 160 by 192. The loader decompresses it and does not keep it; the menu draws the icons from `colo*.tex` |
| 1 | 0 | 10,752 | 128 sets × 3 candidates × 7 rounds of `u32`: points in bits 0 to 23, icon id in bits 24 to 31 |

`lifestream-formats` reads the table (`CO`) and has no writer. The section ids
select the destination in a `0x10000`-byte workspace without a range check.

### C: `disc_us.lgp`

62 TEX files, all with 1 palette row of 256 colors: 38 are 256 by 256, 18
are 256 by 64, 3 are 256 by 128, 1 is 32 by 256, and 2 are 64 by 256.
The game reads
`e_over_*` (game over, module `0x1a`) and `disk*` (disc change prompt). No
document names the reader of the character images.

## Decisions

| Decision | Choice |
| --- | --- |
| A: proof first | Research each of the five causes. A cause the game cannot observe becomes a documented normalization. A cause the game can observe gets a source form (for example a spelling keyword or a flag value) so that the member rebuilds identical |
| A: inventory | The actor rows become done when every member is identical or normalized with proof |
| B: source | `battle/battle_square.txt`: header `battle_square 1`, then a line per set and candidate, `<set> <candidate> <points>:<icon> ×7`, with an icon name comment. The 128 sets stay, also duplicate sets: the play-time clock selects any of them |
| B: TIM member | Not in the catalog, if research confirms that the PC game discards it; the compiler writes the section empty, as for the `WINDOW.BIN` atlases. Section order and ids stay stock |
| B: writer | `CO::to_bytes` in `lifestream-formats` with the shared gzip section writer, and a roundtrip check `tools vfs check --co` |
| B: language | New asset module `asset::battle_square` in the `battle` catalog folder, built into `lang-en/battle/co.bin` |
| C: textures | `disc/<stem>.toml` and `.png` with the TEX schema; layout warnings through `archive_texture`, as for menu and credits. A member that no loader requests stays out, after research |
| C: language | New asset module `asset::disc` and language `disc`, built into `cd/disc_us.lgp` |
| Validation | B errors: a line out of order, a missing set or candidate, points above `0xffffff`, an icon above 255. B warnings: an icon id without a handicap effect or label (the stock table uses 0 to 23 except 11). C: the texture errors and layout warnings of the earlier families |
| lifestream | Reads the compiled files through the existing parsers; no change unless the research finds a difference |
| Research | Delegated to Sol, as for the earlier families |
