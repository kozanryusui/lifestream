# Field list: `fields/maplist.toml`

The list of all fields by field ID, and the memory that the game reserves to
load each field. Exits, scripts, and the world map refer to fields by ID;
the decompiler writes the names from this list.

## Location

| Catalog path | Native files |
| --- | --- |
| `fields/maplist.toml` | `field/maplist` and `field/flevel.siz` in `field/flevel.lgp` |

## Example

```toml
schema_version = 1

[[field]]
name = "dummy"
allocation = 0

# ... (field IDs 1 to 115)

[[field]]
name = "md1stin"
allocation = 427053
```

## Parameters

| Key | Type and range | Default | Effect |
| --- | --- | --- | --- |
| `field[].name` | Up to 31 ASCII characters | Required | Field name. The position in the list is the field ID: the first record is ID 0. Field folders `fields/<name>/` and exit destinations use the name. |
| `field[].allocation` | 0 to `0xFFFFFFFF - 2000000` | None for the last records | Memory, in bytes, that the game reserves for the decompressed field file, minus the 2,000,000 bytes that it always adds. A field whose decompressed file is larger than `allocation + 2000000` overruns the buffer. |

## Invariants

- Names are unique.
- Only the last records may lack `allocation`; the native size list is
  shorter than the field list.
- Each compiled field needs a record with an `allocation`.
- Inserting or removing a record changes the ID of every later field and
  breaks exits, scripts, and world map entries that use IDs. Add new fields
  at the end.

## Diagnostics

| Message | Cause |
| --- | --- |
| `a field name needs at most 31 ASCII characters` | Name too long or not ASCII |
| ``only the last fields can lack an `allocation` `` | A record without `allocation` before one with it |
| ``` `fields/maplist.toml` has no field `X` ``` | A field folder whose name is not listed |
| ``` `fields/maplist.toml` has no allocation for `X` ``` | A compiled field without `allocation` |
| `the field file has N bytes; its allocation A plus 2000000 allows L` | The compiled field is too large for its allocation |

## Rebuild

Identical.

## Sources

- `test2/src/lang/field.rs` (`render_maplist`, `read_maplist`)
