# Menu textures and glyph widths: `menu/`

The textures of the menus and windows (fonts, window frames, portraits, the
Battle Square reel icons) and the glyph width table that spaces the text of
field dialogs, menus, and battle messages.

## Location

| Catalog path | Native file |
| --- | --- |
| `menu/<stem>.toml`, `<stem>.png` | Member `<stem>.tex` of `menu/menu_us.lgp` ([texture format](../common/texture.md)) |
| `menu/glyph_widths.txt` | Section 2 of `lang-en/kernel/WINDOW.BIN` |

## Textures

Graphics mode 2 (640 by 480) loads the textures without `_l` and the split
font and window pages (`_a` to `_d`); modes 0 and 1 load the `_l` versions
and the unsplit pages. `_h` and `_l` fonts and windows also switch between
the open menu (`_h`) and other screens (`_l`).

| Textures | Use |
| --- | --- |
| `usfont_*` | The text font (glyph cells) |
| `btl_win_*` | Window frames and window graphics, including the digits of the clock (palette row 12) |
| `cloud`, `barre`, `tifa`, `earith`, `red`, `yufi`, `ketc`, `bins`, `cido`, `pcloud`, `pcefi`, `choco` (and `_l`) | Character portraits by character ID 0 to 11 (Young Cloud, Sephiroth, and Chocobo last) |
| `buster` | Loaded for the title and Continue screens |
| `ketcy2`, `ketcy2a`, `ketcy2b` | Loaded at battle entry when Cait Sith is in the party (his slot reels) |
| `zeni`, `zeni_h` | Loaded at every battle entry; which screen draws them is not documented |
| `colo`, `coloa`, `colob`, `coloc` | The Battle Square handicap icons (loaded at every battle entry) |

The menus draw fixed cells of each texture with palette row 0 unless a
screen selects another row. A texture with another size or palette layout
than the stock texture draws the wrong cells.

## `glyph_widths.txt`

```text
glyph_widths 1
0 0 3 # 00 ' '
1 2 5 # 01 '!'
```

A line per glyph: `<index> <pre> <advance> # <page> <byte> '<character>'`.

| Field | Range | Effect |
| --- | --- | --- |
| `index` | 0 to 1301, in order | Glyph number: the base page first, then the pages that the text bytes `FA` to `FE` select. The comment names the page and byte. |
| `pre` | 0 to 7 | Pixels that the pen moves right before it draws the glyph, in logical screen pixels (320 by 240). |
| `advance` | 0 to 31 | Pixels that the pen moves after the glyph. It sets the spacing of the following character; it does not crop the glyph, which always draws its full cell. |

## Invariants

- Each texture is one that a menu loader requests.
- `btl_win` atlases need at least 13 palette rows for the clock digits.
- `glyph_widths.txt` has exactly 1302 lines in index order; text pages
  index the table without a check.

## Diagnostics

| Message | Severity | Cause |
| --- | --- | --- |
| ``no menu loader requests `<stem>.tex` `` | Error | Unknown stem |
| Texture reader messages | Error | See the [texture format](../common/texture.md#diagnostics) |
| `` `...` is not a glyph width line `` | Error | Line out of order or a value out of range |
| `the table has N glyphs instead of 1302; the text pages index the stock table` | Error | Wrong count |
| `the texture is W by H instead of W' by H'; the game draws fixed regions, so it shows other pixels` | Warning | Other size than stock |
| `the palette has N rows of C colors instead of N' rows of C'; a missing row draws with row 0` | Warning | Other palette layout than stock |
| `the palette has N rows; the clock digits draw with row 0x0c, so they draw with row 0` | Warning | `btl_win` atlas with fewer than 13 rows |

## Rebuild

`WINDOW.BIN` also holds two TIM images that the PC game discards; the
compiler writes them empty. Textures rebuild identical apart from their
stored addresses.

## Sources

- `test2/src/asset/menu.rs`
