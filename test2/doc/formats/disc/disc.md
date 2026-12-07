# Disc change and game over screens: `disc/`

The textures of the "insert disc" screens and the game over screen.

## Location

| Catalog path | Native file |
| --- | --- |
| `disc/<stem>.toml`, `<stem>.png` | Member `<stem>.tex` of `cd/disc_us.lgp` ([texture format](../common/texture.md)) |

| Textures | Size | Use |
| --- | --- | --- |
| `disk1_a`, `disk1_b`, `disk2_a`, ..., `disk3_b` | 256 by 256 | Disc change screen for discs 1 to 3, high resolution |
| `disk1_x`, `disk2_x`, `disk3_x` | 256 by 128 | Disc change screens, low resolution |
| `aeris`, `barr`, `cid`, `cloud`, `kets`, `red`, `tifa`, `vinc`, `yuff` with `_a`, `_b` (256 by 256), `_c`, `_d` (256 by 64) | | Character image of the disc change screen, high resolution. The screen picks the character from a timer. |
| The same names with `_x` | 256 by 256 | Character images, low resolution |
| `e_over_a`, `_b`, `_d`, `_e` (256 by 256), `_c`, `_f` (64 by 256) | | Game over screen, high resolution |
| `e_over_la` (256 by 256), `e_over_lb` (32 by 256) | | Game over screen, low resolution |

Graphics mode 2 (640 by 480) uses the high-resolution textures; modes 0 and
1 the low-resolution ones. Every texture has one palette row of 256
colors; the screens draw fixed regions with palette row 0.

## Invariants

- Each texture is one of the stems above, with its stock size and palette
  layout.

## Diagnostics

| Message | Severity | Cause |
| --- | --- | --- |
| ``no disc change or game over loader requests `<stem>.tex` `` | Error | Unknown stem |
| Texture reader messages | Error | See the [texture format](../common/texture.md#diagnostics) |
| Texture size or palette layout warnings | Warning | See the [menu page](../menu/menu.md#diagnostics) |

## Rebuild

Identical apart from the stored addresses, which compile to 0.

## Sources

- `test2/src/asset/disc.rs`
