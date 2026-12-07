# Credits: `credits/`

The ending credits (the scrolling lines, their fonts, and the closing
caption) and the boot attract cards (the staff cards with the logo that
play before the title screen).

## Location

| Catalog path | Native file |
| --- | --- |
| `credits/people.txt` | Member `people.bin` of `cd/cr_us.lgp` |
| `credits/<stem>.toml`, `<stem>.png` | Member `<stem>.tex` of `cd/cr_us.lgp` ([texture format](../common/texture.md)) |

| Textures | Use |
| --- | --- |
| `font`, `font_ua`, `font_ub` | Large credits fonts (32 by 40 high-resolution pixels per glyph) |
| `font_s` | Small credits font (16 by 20), in three regions |
| `after_1` | Closing caption, both resolutions |
| `opback_a` to `opback_f` (high resolution), `opback1`, `opback2` (low) | Attract card background |
| `name1_a`, `name1_b` to `name8_a`, `name8_b` (high), `name1` to `name8` (low) | Attract card artwork: staff captions and names |
| `ff7logo_a` to `ff7logo_d` (high), `ff7logo` (low) | Logo and copyright |

## `people.txt`

```text
people 1
font_ub 1 80 "PRODUCER"
small_top_left 0 40 "MASATERU SUZUKI |KENJI KADONISHI"
```

`people 1`, then a line per credits line in scroll order:

```text
<style> <clut> <advance> "<text>"
```

| Field | Range | Effect |
| --- | --- | --- |
| `style` | `font`, `font_ub`, `font_ua`, `small_top_left`, `small_bottom_left`, `small_top_right` | Font of the line: the three large fonts, or one of the three regions of `font_s`. |
| `clut` | 0 to 255 | Palette row of the font: the stock fonts have rows 0 to 3 (white, red, green, blue). A row the font does not have draws with row 0. |
| `advance` | 0 to 65535 | Distance to the next line, in high-resolution pixels. The scroll moves 2 pixels per step, and low resolution halves the value. |
| `text` | Up to 47 characters | The characters `A` to `Z`, `1`, `2`, `3`, `:`, `,`, `.`, `&`, `(`, `)`, `'`, `“`, `”`, `-`, `Å`, `Á`, `Ä`, `Ó`, `Ö`, `É`, `È`, `Ü`, and space. `\|` moves the pen to the center of the view and starts the second column of a two-column line. |

The game centers each line in the 640-pixel view; a line with `|` starts at the left edge and draws its second column from the center. A line wider than the view starts left of the screen.

## Invariants

- Exactly 539 lines; the game reads exactly 539 records.
- Each texture is one that the credits or attract loaders request, with its
  stock size and palette layout, because the loaders draw fixed regions.
- Text fits the 640-pixel view.

## Diagnostics

| Message | Severity | Cause |
| --- | --- | --- |
| `the line needs a style, a CLUT row, and an advance before the text` | Error | Malformed line |
| `` `X` follows the text `` | Error | Extra text after the quoted text |
| ``the style needs one of `font`, ...`` | Error | Unknown style |
| `the CLUT row needs a number from 0 to 255` | Error | Bad `clut` |
| `the advance needs a number from 0 to 65535` | Error | Bad `advance` |
| ``` `X` have no font cells; `|` is the centre control ``` | Error | Unsupported characters |
| `the text has N characters; a line holds 47 before its terminator` | Error | Text too long |
| `the file has N lines instead of 539; the game reads exactly 539 records` | Error | Wrong line count |
| ``no credits or attract loader requests `<stem>.tex` `` | Error | Unknown texture |
| `the stock fonts have 4 palette rows; row N draws with row 0` | Warning | `clut` above 3 |
| `the advance N is odd; the scroll moves 2 pixels per step and lo-res halves the advance` | Warning | Odd advance |
| `the line covers N pixels; the 640-pixel view clips it` | Warning | Line too wide |
| Texture size or palette layout warnings | Warning | See the [menu page](../menu/menu.md#diagnostics) |

## Rebuild

The compiler writes the x start of every line as 0 and rebuilds the stock
bytes after each line's terminator, which the game does not read. Textures
rebuild identical apart from their stored addresses.

## Sources

- `test2/src/asset/credits.rs`
