# Field background: `background/`

The pre-rendered picture of a field, built from tiles. Tiles come from
texture pages, sit on four layers, and can appear or disappear with the
background states that scripts and [trigger lines](navigation.md) change.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/background/background.toml` | Section 8 header, layers, and texture slots |
| `fields/<field>/background/tiles.tiles` | Section 8 tiles |
| `fields/<field>/background/pages/page_NN.png` | Section 8 texture pages |
| `fields/<field>/background/palettes.toml` | Section 3 palettes and the transparency flags of section 8 |
| `fields/<field>/background/legacy.tiles` | Section 5 (not drawn) |

## Layers

| Layer | Content | Draw order |
| --- | --- | --- |
| 0 | Base picture | Behind everything |
| 1 | Overlay tiles that sort with the models by `depth` (parts of the scene in front of characters) | By tile `depth` |
| 2, 3 | Parallax layers; [navigation](navigation.md) sets how they scroll | By tile `sprite` depth |

Tile positions are background pixels, measured from the field center, in
the same space as the camera bounds of `navigation.toml`.

## `background.toml`

```toml
schema_version = 1
pixel_format = 1

[layer0]
width = 528
height = 528

[layer1]
width = 640
height = 480
paletted_pages = [3, 5]
refresh_pages = [15, 16]
direct_pages = [26, 27]
direct_transparent_pages = [33, 34]

[[page]]
slot = 0
format = 1
image = "pages/page_00.png"
```

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `pixel_format` | 1 or 2 | Required | 1: the background uses palettes. 2: it uses direct colors (the 14 stock fields without palette rows). |
| `unused_mode` | 0 to 65535 | `pixel_format` | No effect. |
| `base_present` | Boolean | `true` | Whether layer 0 exists. Every stock field has it. |
| `[layer0]` | Table | Required | Layer 0. |
| `[layer1]`, `[layer2]`, `[layer3]` | Tables | Absent | A missing table means the layer does not exist. Layer 1 exists in every stock field. |
| `layerN.width`, `layerN.height` | 0 to 65535 | Required | Layer size in pixels. Overlay layers store 640 by 480. No visible effect is known. |
| `layer1.refresh_pages`, `layer3.refresh_pages` | `[start, end]`, end excluded, each 0 to 65535 | Required for the layer | Pages whose colors the game rebuilds after a script changes a palette. Pages outside the range keep their old colors until the field reloads. |
| `layer1.paletted_pages`, `direct_pages`, `direct_transparent_pages`, `layer3.direct_pages` | `[start, end]` | Required for the layer | No effect. |
| `page[].slot` | 0 to 41 | Required | Page number that tiles use. |
| `page[].format` | 1 or 2 | Required | 1: paletted page; the PNG is 8-bit grayscale and the gray value is the color index. 2: direct-color page; the PNG is RGBA. |
| `page[].image` | Path | Required | The 256 by 256 PNG of the page, relative to `background/`. |
| `page[].big` | Boolean | `false` | Tiles drawn from this page are 32 by 32 pixels instead of 16 by 16. |

Direct-color pages store 5 bits per channel; the PNG holds them scaled to 8
bits. Alpha holds the kind of pixel: 0 is transparent (the color must be
black), 255 is opaque, 127 is a color with the semi-transparency bit set.

## `tiles.tiles`

```text
tiles 1
# layer x y page sx sy page2 sx2 sy2 alt blend palette sprite state format meta depth [uv= size= legacy=]
0 -240 64 0 0 0 0 0 0 - blend 0 4095 1/1 1 0 0 size=16,16
0 -224 64 0 16 0 0 0 0 - blend 0 4095 0/0 1 0 0
```

A line per tile, 17 columns, then optional `key=value` columns. Tiles are
grouped by layer, layer 0 first, and keep their stock order within a layer.

| Column | Range | Effect |
| --- | --- | --- |
| `layer` | 0 to 3 | Layer of the tile. |
| `x`, `y` | -32768 to 32767 | Position of the tile's top left corner, in background pixels. |
| `page`, `sx`, `sy` | 0 to 65535 | Page and source position, in page pixels, of the tile picture. |
| `page2`, `sx2`, `sy2` | 0 to 65535 | Second page and source position. Layers 1 to 3 draw from these instead when `alt` is set. |
| `alt` | `alt` or `-` | `alt`: the tile is semi-transparent; it draws from `page2` with the `blend` mode. Layer 0 ignores it. |
| `blend` | `blend`, `add`, `subtract`, `add_quarter`, `none`, or a number | Mix with the picture behind, for `alt` tiles: `blend` mixes the tile with the picture behind, `add` adds the tile color, `subtract` darkens the picture behind with the tile, `add_quarter` adds a weaker share of the tile color. `none` (`0xFFFF`) and the numbers 34, 60, and 349 occur in stock data. |
| `palette` | 0 to 65535 | Palette row for paletted pages. |
| `sprite` | 0 to 65535 | Depth of layer 2 and 3 tiles: a larger value is farther. 4095 and above put the tile behind all models. Layers 0 and 1 ignore it. |
| `state` | `register/mask`, register 0 to 63 | The tile shows only while background state `register` has a bit of `mask` set; scripts set the bits with `background.show` and `background.hide`. `0/0` always shows. Layer 0 tiles always show. |
| `format` | 0 to 4 | Pixel format stored with the tile. No effect is known; the page's `format` decides how it draws. |
| `meta` | 0 to 255 | No effect. |
| `depth` | 0 to 4294967295 | Depth of layer 1 tiles in units of 1/10,000,000 of the renderer depth range: a smaller value is nearer. A model in front of the tile's depth covers it; a model behind is covered. Other layers ignore it. |

| Option | Effect |
| --- | --- |
| `uv=u,v` | Source position in units of 1/10,000,000 of the page width, when it differs from the position that the columns give. The game draws from `uv`; three stock tiles differ. |
| `size=w,h` | Stored size words when they differ from the layer default (0, 16, 32, 32). No effect. |
| `legacy=x,y` | Source position of an unused older draw path. No effect. |

## `palettes.toml`

```toml
schema_version = 1
transparent_rows = [0, 1, 2, 3]

[[row]]
colors = [0x0c85, 0x0864, 0x0863, ...]
```

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `transparent_rows` | List of 0 to 19 | Empty | Palette rows in which color index 0 is transparent. In other rows, index 0 shows its color. |
| `colors_per_row` | 0 to 256 | 256 | Colors in each row. |
| `origin` | `[x, y]` | `[0, 480]` | No effect. |
| `size_bias` | Integer | 0 | No effect. Keeps a stock size error (`onna_4`: -512). |
| `row[].colors` | List of 16-bit words | | The colors: bits 0 to 4 red, 5 to 9 green, 10 to 14 blue (each 0 to 31), bit 15 semi-transparency. The word `0x0000` is transparent; `0x8000` is opaque black. |

Scripts can copy, change, and restore palette rows while the field runs
(`palette.load`, `palette.multiply`). Pages in `refresh_pages` show the
changes.

## `legacy.tiles`

An older tile table that the PC game loads but never draws. It keeps the
stock words so that fields rebuild byte for byte; edits have no visible
effect. Records: `list n` (0 to 3 in order), `run key index count` (key
`0x7ffe` marks a depth boundary), `base` (4 words), `depth` (1), `overlay`
(7), `parallax` (5).

## Invariants

- `background.toml` has a `[layer0]` table; a page slot is defined once.
- Tiles are grouped by layer, and every layer that has tiles has its
  `[layerN]` table.
- The page that a tile draws from exists: `page` for layer 0 and for tiles
  without `alt`, `page2` for `alt` tiles. Pages 42 and above do not draw.
- A paletted tile's `palette` row should exist in `palettes.toml`.
- Pages are 256 by 256 pixels.

## Diagnostics

| Message | Cause |
| --- | --- |
| ``` `background.toml` needs a `[layer0]` table ``` | Missing layer 0 |
| `slot N has two pages` | Duplicate page slot |
| `the tile draws from page N, which `background.toml` does not define` | Missing page |
| `` `tiles.tiles` has tiles of layer N, but `background.toml` has no `[layerN]` `` | Missing layer table |
| `tiles must be ordered by layer` | Tiles of a lower layer after a higher one |
| `a tile needs 17 columns: ...` | Wrong column count |
| ``column 10 `X` needs `alt` or `-` `` | Bad `alt` column |
| `` `X` is no blend selector `` | Bad `blend` column |
| `column N = V is outside MIN to MAX` | Value out of range |
| ``state `X` needs `register/mask` with a register from 0 to 63`` | Bad `state` column |
| `the pixel format needs a number from 0 to 4` | Bad `format` column |
| ``unknown tile option `X` `` | Unknown `key=value` column |
| `a row needs N colors` | Palette row of another length |
| ``the file needs the header `...` `` | Wrong header in `tiles.tiles` or `legacy.tiles` |
| `the file needs the run lists 0 to 3` | Missing legacy list |

## Rebuild

Identical.

## Unknowns

- The effect of the tile `format` column and of `blend` values other than
  0 to 3 on `alt` tiles.
- The exact strength of `add_quarter` and the exact result of `subtract` on
  PC: the PC draws `subtract` as the inverted tile color blended over the
  picture.

## Sources

- `test2/src/asset/field/background.rs`, `tiles.rs`, `palettes.rs`, `legacy.rs`
