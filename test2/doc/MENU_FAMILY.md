# Menu resource family

The menu resource family of [PLAN.md](PLAN.md) P10 covers the textures of
`menu/menu_us.lgp` and `lang-en/kernel/WINDOW.BIN`.

## Scope and gate

| In scope | Out of scope |
| --- | --- |
| The 50 TEX members of `menu/menu_us.lgp`: character portraits (normal and `_l` sizes), fonts (`usfont*`), window and battle atlases (`btl_win*`), and the other menu images (`buster`, `colo*`, `ketcy2*`, `zeni*`). The three sections of `WINDOW.BIN`: the border atlas, the cursor atlas, and the glyph width table | `menu_fr.lgp`, `menu_gm.lgp`, `menu_sp.lgp` (US release only). Executable-owned menu layouts, menu text in the executable, and the texture registration tables of the executable. New menu textures that no loader requests |

The gate is the container rebuild of
[BUILD_AND_VALIDATION.md](BUILD_AND_VALIDATION.md): every `menu_us.lgp`
member rebuilds to identical bytes, and the `WINDOW.BIN` glyph width table
rebuilds to identical decompressed bytes. The two TIM sections of
`WINDOW.BIN` rebuild empty (see Decisions).

## Stock facts

Measured on the stock files:

- `menu_us.lgp` holds 50 TEX files. Sizes: 19 are 256 by 256, 12 are 128
  by 128 (portraits), 12 are 64 by 64 (`_l` portraits), and 7 have other
  sizes. `tools vfs check --tex` already roundtrips every TEX file byte for
  byte, and the TEX source schema of [ASSET_SCHEMAS.md](ASSET_SCHEMAS.md#textures)
  covers them.
- `WINDOW.BIN` is 13,266 bytes: three sections, each with a 6-byte header
  (compressed length, decompressed length, type) and a gzip stream, then a
  2-byte zero terminator.

  | Section | Type | Decompressed | Content |
  | --- | --- | --- | --- |
  | 0 | 0 | 33,312 | TIM, 4 bits, 256 by 256, 16 palettes: window border tiles in rows 224 to 255, PlayStation font glyphs in rows 0 to 223 |
  | 1 | 0 | 32,800 | TIM, 4 bits, 256 by 252, 8 palettes of 32 colors: cursor and other menu elements |
  | 2 | 1 | 1,302 | A byte per glyph: pre-advance in bits 7 to 5, cursor advance in bits 4 to 0 |

- The gzip headers have timestamp 0, extra flags 0, and OS byte 3. zlib
  reproduces the streams of sections 1 and 2 but no zlib level reproduces
  section 0, so as for `KERNEL.BIN` the compressed streams cannot be the gate.
- The image block of the cursor atlas stores the length 16,140, which counts
  126 of its 252 rows. The game does not read it.

## Decisions

| Decision | Choice |
| --- | --- |
| Menu textures | `menu/<stem>.toml` and `menu/<stem>.png` with the existing TEX schema and codec. File stems are the member names |
| Window atlases | Not in the catalog. The game decompresses both TIM sections and discards them; borders and fonts come from the `btl_win` and `usfont` textures, and lifestream reads only the glyph widths. The compiler writes both sections empty, and the rebuild reports this as a documented normalization |
| Glyph widths | `menu/glyph_widths.txt`: header `glyph_widths 1`, then a line per glyph `<index> <pre_advance> <advance> # [<page>] <byte> [<character>]`. The two bit fields are separate numbers; the comment names the text page, the byte, and the character of base page glyphs. The table must have the stock 1302 entries: the game stores no length, and text indexes the six pages without a check |
| Compression | `window.bin` gzip streams are canonical; the gate compares the glyph width table |
| `menu_us.lgp` | Built with the existing LGP writer; the rebuild compares every member |
| Unread files | None: every `menu_us.lgp` member has a request path |
| Validation | Errors: what the texture codec rejects, glyph width lines out of order or outside their bit fields, and a table length other than 1302. Warnings for texture changes that load but change what the fixed cells show: dimensions, palette rows, or colors per row other than stock, and fewer than 13 palette rows in a `btl_win` atlas (the clock uses row `0x0c`) |
| lifestream | Reads the compiled files through the existing parsers ([`WindowBin`] and the TEX reader) |
| Research | Delegated to a research task, as for the earlier families |
