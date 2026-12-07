# Field root: `field.toml`

The root file of a field: its scale, its music slots, and its list of
script entities. The other files of the field folder hold the rest of the
field file.

## Location

| Catalog path | Native file |
| --- | --- |
| `fields/<field>/field.toml` | Section 0 header and music blocks, and the container settings of the field file in `field/flevel.lgp` |

## Example

```toml
name = "md1stin"
creator = "kita"
scale = 512

[[music]]
name = "track0"
slot = 0
song = 2 # ob

[[entity]]
name = "dir"

[[entity]]
name = "cl"
```

## Parameters

### Field settings

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `name` | Up to 8 bytes | Required | Name stored in the script header. No effect is known. |
| `creator` | Up to 8 bytes | Required | Author name of the original tool. No effect. |
| `scale` | 0 to 65535 | Required | Scale of the field world. 512 is the common value. Character speeds and radii grow with it: walking moves `scale * 2 / 256` field units per frame (at 30 frames per second) and running four times that; the default collision radius is `scale * 30 / 512` and the talk radius `scale * 80 / 512` field units; script speeds (`move.speed`) are multiplied by `scale / 512`. |

### Music slots

`[[music]]` records in slot order. Scripts play a slot by its name
(`music.play(track=track0)`).

| Key | Type and range | Effect |
| --- | --- | --- |
| `name` | Script name | Name of the slot in the scripts. |
| `slot` | 0 to 65535 | Slot number. Slots start at 0 without gaps. |
| `song` | 0 to 254 | Music that the slot plays: the music ID, which is the line of the track in [`music/tracks.toml`](../media/music.md). 0 stops the music. |
| `tutorial` | `tutorial1` to `tutorial9` | Instead of a song, the slot holds that entry of the field's `tutorial.tasm`. Four stock fields have such slots. `tutorial.start` does not play them; it plays the `tutorials/` files. |

A slot has `song` or `tutorial` or neither; a slot without both plays no
music.

### Entities

`[[entity]]` records in entity order. An entity is a script object: a
character, a door, a trigger line, or a controller. The order is the entity
number that the game uses; scripts refer to entities by name. The [field
language](../../languages/FIELD.md) defines their entries.

| Key | Type | Default | Effect |
| --- | --- | --- | --- |
| `name` | Script name | Required | Name of the entity in the scripts, and the stem of `entities/<name>.fasm`. |
| `native_name` | Up to 8 bytes | `name` | Name stored in the field file. No effect in the game; the decompiler writes it when the stored name is empty, repeated, or not a valid script name. |
| `code_of` | Entity name | None | The entity has no code of its own and runs the code of the named entity, which must be the next record. It has no entity file. |

An entity without an entity file and without `code_of` does nothing.

### Container settings

The optional `[file]` table keeps the container layout of a few stock
fields. No effect in the game.

| Key | Default | Content |
| --- | --- | --- |
| `script_length_excess` | 0 | Bytes that the script section length counts beyond the section |
| `background_length_excess` | 0 | Bytes that the background section length counts beyond the section |
| `script_padding` | 0 | Zero bytes after the script section |
| `footer` | `"FINAL FANTASY7"` | ASCII text after the last section |
| `compression` | `"reference"` | LZSS encoder of the archive member: `"reference"` or `"hash"` (six stock fields). Both decompress to the same bytes. |

## Invariants

- Music slots start at 0 without gaps, and a slot is defined once.
- A `tutorial` slot needs a `tutorial.tasm` with that entry.
- Entity names are unique and cannot differ only in letter case.
- A `code_of` target is the next entity record.

## Diagnostics

| Message | Cause |
| --- | --- |
| `` `name` must be a text of up to 8 bytes `` (also `creator`) | Text too long |
| `` `scale` must be 0 to 65535 `` | Out of range |
| ``every `[[entity]]` needs a `name` `` | Missing entity name |
| ``every `[[music]]` needs a `name` `` | Missing slot name |
| ``music slot `X` needs a `slot` of 0 to 65535`` | Missing or bad slot number |
| `song N is not 0 to 254` | Song out of range |
| ``music slot `X` has a `song` number or a `tutorial` name, not both`` | Both keys, or a key of the wrong type |
| `music slot N is defined twice` | Duplicate slot |
| `music slot N is not defined; the slots start at 0 without gaps` | Gap in the slots |
| ``a music slot names a tutorial, but the field has no `tutorial.tasm` `` | Missing tutorial file |
| ``` `tutorial.tasm` has no entry `X` ``` | Unknown tutorial entry |
| `` `footer` needs ASCII text `` | Non-ASCII footer |

## Rebuild

The compiler writes each song slot as a 16-byte music block that holds only
the song number; the game reads nothing else of it. Stock fields with music
data in their blocks rebuild normalized for that reason.

## Sources

- `test2/src/lang/field/source.rs`, `test2/src/asset/field.rs`
