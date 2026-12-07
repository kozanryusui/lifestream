# Credits family

The credits family of [PLAN.md](PLAN.md) P10 covers `cd/cr_us.lgp`, which
holds the ending credits lines and fonts and the boot attract artwork.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 43 members of `cd/cr_us.lgp`: `people.bin` (the ending credits lines), the four credits fonts (`font`, `font_ua`, `font_ub`, `font_s`), the closing caption `after_1`, and the boot attract artwork (`ff7logo*`, `name*`, `opback*`) | `cr_fr.lgp`, `cr_gm.lgp`, `cr_sp.lgp` (US release only). Executable-owned tables: the glyph advance table, the attract card positions and motions, the movie list, timing and music. The `.cam` files of `cd/`, which belong to the movie family |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every `cr_us.lgp`
member rebuilds to identical bytes, apart from the stored addresses of the
TEX files, which are 0 as in the menu and model families.

## Stock facts

Measured on the stock files:

- `cr_us.lgp` holds 42 TEX files and `people.bin`. `tools vfs check --tex`
  already roundtrips every TEX file, and the TEX source schema of
  [ASSET_SCHEMAS.md](ASSET_SCHEMAS.md#textures) covers them.
- Every member has a reader: mode 1 (ending credits) loads `people.bin`, the four
  fonts and `after_1`; mode 0 (attract) loads `opback*`, `name*` and
  `ff7logo*`, choosing the `_a` to `_f` variants in graphics mode 2.
- Every font region has the same characters: `A` to `Z` in cells `0x00` to `0x19`, then `1 2 : , . & ( ) ' “ ” - 3 Å Á Ä Ó Ö É È Ü` and space (`0x2f`).
- `people.bin` holds 539 records of 64 bytes without a header: style,
  CLUT row, x start, 48 glyph bytes ended by `0x7f`, and the advance to the
  next record. The game reads exactly `0x21b` (539) records.
  - Styles: 203 × 0, 25 × 1, 5 × 2, 162 × 3, 139 × 4, 5 × 5. CLUT rows 0
    to 3. Advances 80, 60, 40, 36 and 18.
  - The x start is 0 in every record; the game replaces it with the
    centring start when it loads the file.
  - The longest line has 38 glyph bytes. No line uses a byte above `0x30`.
  - The bytes after `0x7f` are leftovers of earlier lines: the file was
    written from a 48-byte buffer that each line overwrites up to its
    `0x7f`. This model reproduces all 539 records, so the compiler rebuilds
    the leftovers without storing them in the source.

## Decisions

| Decision | Choice |
| --- | --- |
| Textures | `credits/<stem>.toml` and `credits/<stem>.png` with the existing TEX schema and codec. File stems are the member names |
| Credit lines | `credits/people.txt`: header `people 1`, then a line per record `<style> <clut> <advance> "<text>"`. Style names: `font`, `font_ub`, `font_ua`, `small_top_left`, `small_bottom_left`, `small_top_right`. The text uses the characters of the font cells and `\|` for the centre control `0x30`. Phase A found that every font region has the same 48 characters, so no cell needs an escape |
| Unstored fields | The x start is not in the source and compiles to 0. The leftover bytes after `0x7f` are not in the source; the compiler rebuilds them with the buffer model |
| `cr_us.lgp` | Built with the existing LGP writer; the rebuild compares every member |
| Unread files | None: every member has a reader |
| `disc_us.lgp` | Its disc change and game over screens share the `cd/` folder; they are not part of this family and stay listed as missing |
| Validation | Errors: an unknown texture name, what the texture codec rejects, an unknown style, a CLUT row outside 0 to 255, a line longer than 47 glyph bytes, a character without a font cell, an advance outside 0 to 65535, and a record count other than 539. Warnings: texture dimensions or palette layout other than stock, a CLUT row above the 4 rows of the stock fonts (it draws with row 0), an odd advance (the scroll moves 2 pixels per step and lo-res halves the advance), and a line wider than the 640-pixel view |
| lifestream | Reads the compiled files through the existing parsers ([`CreditLines`] and the TEX reader) |
| Research | Delegated to a research task, as for the earlier families |
