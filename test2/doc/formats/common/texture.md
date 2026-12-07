# Texture: `<stem>.toml` and `<stem>.png`

A texture is an image for models, menus, effects, credits, and screens. The
PNG holds the pixels; the TOML holds the palette and the settings.

## Location

| Catalog path | Native file |
| --- | --- |
| `models/field/<model>/textures/`, `textures/field/`, `textures/flevel/` | `.tex` members of `field/char.lgp` and `field/flevel.lgp` |
| `models/world/<model>/textures/`, `textures/world/` | World model textures |
| `models/battle/<model>/textures/t<nn>` | Battle model textures (`<pkg>ac` to `<pkg>aj`) |
| `effects/**/<stem>.tex.toml` | Effect textures of `magic.lgp` and `battle/` |
| `menu/`, `credits/`, `disc/` | `menu_us.lgp`, `cr_us.lgp`, `disc_us.lgp` |

The family pages ([menu](../menu/menu.md), [credits](../credits/credits.md),
[disc](../disc/disc.md)) add the layout rules of their screens.

## Example

```toml
schema_version = 1
palette_rows = 1
colors_per_row = 16
color_key = true
clut_origin = [320, 480]
image_origin = [768, 256]
palette_extra_copy_0 = false
palette_extra_copy_1 = false
palette_unknown_2 = false
# ... palette_unknown_3 to palette_unknown_31
upload_keep_pure_black = false
upload_unknown_1 = false
# ... upload_unknown_2 to upload_unknown_7
upload_flip_rows = false
# ... upload_unknown_9 to upload_unknown_31
palette = [
    0x00000000, 0xff080808, 0xff202020, 0xff313131, 0xff41414a, 0xff291008, 0xff312018, 0xff392010,
    0xff180800, 0xff291008, 0xff391810, 0xff4a3931, 0xff6a6252, 0xff837b6a, 0xffa49c7b, 0xffbdb494,
]
```

## Structure

- `<stem>.png`: for `indexed` and `legacy` storage, an 8-bit grayscale image.
  The gray value of a pixel is its palette index (0 to 255), not a color. For
  `bgr555` storage, an 8-bit RGBA image.
- `<stem>.toml`: the keys below. The image size comes from the PNG.

## Parameters

### Pixels and palette

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `storage` | `"indexed"`, `"bgr555"`, `"legacy"` | `"indexed"` | `indexed`: the PNG pixels are palette indexes. `bgr555`: the PNG pixels are colors, 5 bits per channel; there is no palette. `legacy`: the texture does not load in the game (see below). |
| `palette` | List of `0xAARRGGBB` words | Empty | The colors, row after row. A pixel with index `i` shows color `active_palette_row * colors_per_row + i`. A color index past the end of the list shows opaque red. Alpha `0x00` is transparent, `0xFF` opaque, and `0xFE` takes `replacement_alpha`. Other alpha values give partial transparency. |
| `colors_per_row` | 16 or 256 | Required for indexed storage | Size of a palette row. Sets which colors a palette row covers. 16-color textures are the 4-bit textures of the original data, but every pixel is a full byte in the PNG. |
| `palette_rows` | 1 to 65535 | Required for indexed storage | Number of palette rows that the texture declares. Models and effects select a row to recolor the same pixels (for example the 16 rows of the hand atlases). The value can be larger than the rows that `palette` holds. |
| `active_palette_row` | 0 to `0xFFFFFFFF` | 0 | Palette row that the texture uses at load. Materials and effects can select another row while the texture is in use. |
| `color_key` | Boolean | Required | `true`: pixels with index 0 are transparent, whatever the alpha of color 0. `false`: index 0 shows its palette color. |
| `replacement_alpha` | -2147483648 to 2147483647 | 255 | Alpha for palette colors with alpha `0xFE`. 255 makes them opaque. A negative value keeps them at `0xFE`. For textures of P models (field, world, and battle models, effect meshes), the model material sets this value at load, so the file value has no effect. |
| `alpha_fe` | Boolean | Derived: `true` when a color other than black has alpha `0xFE` | Marks that the palette holds alpha-`0xFE` colors. No effect in the game is known; set it only to keep a stock value. |
| `upload_keep_pure_black` | Boolean | Required | Upload flag bit 0. `false`: opaque pure black (`0xFF000000`) shows as `(1, 1, 1)`, so it stays visible. `true`: pure black stays `(0, 0, 0)`. |
| `upload_unknown_1` to `upload_unknown_7` | Boolean each | Required | Upload flag bits 1 to 7. The game tests bits 0 to 7 together, so each of them also keeps pure black. Stock textures leave them `false`. |
| `upload_flip_rows` | Boolean | Required | Upload flag bit 8: the image is flipped vertically. |
| `upload_unknown_9` to `upload_unknown_31` | Boolean each | Required | Upload flag bits 9 to 31; no known effect. |

### Settings without a visible effect

These keys keep the stock header. No visible effect in the PC game is known.
Leave the keys with a default out unless a stock value differs from it.

| Key | Type and range | Default | Content |
| --- | --- | --- | --- |
| `clut_origin`, `image_origin` | `[x, y]`, each 0 to `0xFFFFFFFF` | Required | PlayStation VRAM position of the palette and of the image. The PC game does not place textures by these values. |
| `texture_page` | 0 to `0xFFFFFFFF` | Derived from `image_origin` and `colors_per_row` | PlayStation texture page. Two battle textures store pages that differ from the derived value. |
| `render_mode` | 0 to `0xFFFFFFFF` | 4 | Material blend mode. For model textures, the material sets it at load. |
| `output_format_control`, `bits_per_color`, `max_alpha_bits`, `bits_per_pixel` | Words; pairs are `[min, max]` | 0, `[4, 8]`, 8, `[8, 32]` | Preferences for the GPU surface format. They do not change the colors. |
| `palette_extra_copy_0`, `palette_extra_copy_1` | Boolean each | Required | Palette allocation flag bits 0 and 1: each requests extra palette copies in memory. A `legacy` texture needs both `false`. |
| `palette_unknown_2` to `palette_unknown_31` | Boolean each | Required | Palette allocation flag bits 2 to 31; no known effect. A `legacy` texture needs them `false`. |
| `saved_palette_address`, `saved_pixel_address` | 0 to `0xFFFFFFFF` | Required for `legacy` | Memory addresses that the original exporter saved. Only `legacy` storage keeps them. |

## Invariants

- `clut_origin` and `image_origin` are required.
- Indexed storage: the PNG is 8-bit grayscale, `palette` has at least
  `colors_per_row` colors, and no pixel index reaches past the end of
  `palette`.
- BGR555 storage: the PNG is 8-bit RGBA. Each channel keeps its upper 5 bits
  (`value >> 3`). Alpha 128 and up sets the opaque bit; lower alpha clears
  it. A color with all channels 0 and the bit clear is transparent; a nonzero
  color with the bit set is semi-transparent in the original data.
- The image must not be empty: a texture with width or height 0 does not
  load.
- `legacy` storage reproduces two stock files (`battle/12.tex`,
  `magic/faiga/1.tex`) whose header is four bytes short. The game cannot
  load them. Do not use `legacy` for new textures.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `storage` is `indexed`, `bgr555`, or `legacy` `` | Unknown storage name |
| `` `colors_per_row` needs 16 or 256 `` | Other row size |
| `` a texture needs `clut_origin` and `image_origin` `` | Missing origin |
| `the palette needs at least one row` | `palette` shorter than `colors_per_row` |
| `the image uses index N, which the palette does not have` | A pixel index past the end of `palette` |
| `the texture image needs 8-bit grayscale indexes` | Indexed texture with another PNG type |
| `a BGR555 texture image needs 8-bit RGBA pixels` | BGR555 texture with another PNG type |
| `the texture image cannot be read: ...` | The PNG is damaged or missing |
| A [bit field](../README.md#conventions) error | A missing or misspelled `palette_` or `upload_` flag key |

## Rebuild

The palette and pixel memory addresses that the exporter saved in the header
compile to 0; the game replaces them at load. Everything else rebuilds
identical.

## Unknowns

- Whether the PC game needs power-of-two sizes. Every stock texture has
  power-of-two sides from 16 to 256 pixels.
- Any effect of `alpha_fe`, the VRAM origins, `texture_page`, and the
  surface-format preferences.

## Sources

- `test2/src/asset/model/texture.rs`
