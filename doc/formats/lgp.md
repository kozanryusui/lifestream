# LGP Archive Format

**Extension:** `.lgp`
**Type:** Binary archive container
**Byte order:** Little-endian

## Overview

LGP (Large Game Package) is the archive format used by Final Fantasy 7 to bundle game assets into a small number of large files. The game data directory contains several LGP archives (e.g. `char.lgp`, `flevel.lgp`, `magic.lgp`) each grouping related assets. Individual files within an LGP are accessed by name through a table of contents.

The Lifestream project accesses LGP archives through a virtual file system (VFS) that indexes all LGP contents alongside loose files. See [crates/lifestream-vfs/src/lib.rs](../../crates/lifestream-vfs/src/lib.rs) for the VFS implementation.

## File Structure

An LGP archive has the following top-level layout:

```
+---------------------------+
| Header (16 bytes)         |
+---------------------------+
| TOC Entries (27 * N)      |
+---------------------------+
| File data blocks          |  <-- TOC entries point here
+---------------------------+
| Lookup Table (3600 bytes) |
+---------------------------+
| Directory List Count (2)  |
+---------------------------+
| Directory Lists (var.)    |
+---------------------------+
| Product String (14 bytes) |  <-- last 14 bytes of file
+---------------------------+
```

## Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 12 | `char[12]` | Company | Null-padded company string (e.g. "SQUARESOFT") |
| 0x0C | 4 | `u32 LE` | File Count | Number of files stored in this archive |

## TOC Entry (27 bytes each)

Immediately after the header, `File Count` entries follow in sequence.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 20 | `char[20]` | Filename | Null-padded, case-insensitive file name |
| 0x14 | 4 | `u32 LE` | Data Offset | Absolute byte offset to the file's data block |
| 0x18 | 1 | `u8` | Unknown | Unknown (unused in parsing) |
| 0x19 | 2 | `u16 LE` | Directory Index | 1-based index into the directory list (0 = no directory) |

## File Data Block

Each TOC entry's Data Offset points to a file data block. The block starts with a local header followed by the raw file content.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 20 | `char[20]` | Filename | Null-padded duplicate of the file name |
| 0x14 | 4 | `u32 LE` | Length | Byte length of the file data that follows |
| 0x18 | Length | `u8[Length]` | Data | Raw file contents |

To read a file's data, seek to `Data Offset + 24` (skipping the 20-byte filename and 4-byte length) and read `Length` bytes.

## Lookup Table (LUT)

After all file data blocks, a fixed-size lookup table of 900 entries is stored. Each entry is 4 bytes.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Offset | Starting offset into the TOC |
| 0x02 | 2 | `u16 LE` | Count | Number of TOC entries for this hash bucket |

Conjecture: The LUT is used for fast filename lookups via a hash of the first two characters. It is not required for sequential enumeration.

## Directory Lists

After the LUT:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Directory List Count | Number of directory lists that follow |

Each directory list:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | `u16 LE` | Directory Count | Number of directory entries in this list |

Followed by `Directory Count` directory entries:

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 128 | `char[128]` | Directory Name | Null-padded directory path |
| 0x80 | 2 | `u16 LE` | TOC Index | Index of the associated TOC entry |

When a TOC entry has a non-zero Directory Index, the filename is expanded to `{directory_name}/{original_filename}` using the matching directory entry (where the directory list index is `Directory Index - 1`).

## Product Footer

The last 14 bytes of the file contain a null-padded product identifier string (e.g. "FINAL FANTASY7").

## Quirks and Notes

- **Filename normalization:** All filenames should be treated as case-insensitive. The Lifestream parser normalizes all names to lowercase and replaces backslashes with forward slashes.
- **Directory index is 1-based:** A Directory Index of 0 means the file has no directory prefix. A value of 1 refers to the first directory list (index 0 in a zero-based array).
- **Data offset calculation:** The actual file content starts at `Data Offset + 24`, not at `Data Offset` itself. The 24 bytes at `Data Offset` are the local filename (20 bytes) and length (4 bytes).
- **Blocked archives:** The VFS skips archives whose names contain `_sp.lgp`, `_gm.lgp`, or `_fr.lgp` (localized version for Spanish, German, and French).

## Cross-References

- [Index - Shared Conventions](index.md) -- common types and byte order
- [FLD](fld.md) -- field files are typically stored inside `flevel.lgp`
- [HRC](hrc.md), [RSD](rsd.md), [A](a.md), [P](p.md), [TEX](tex.md) -- model assets stored in `char.lgp` and `field/*.lgp`

## Source Code

- Parser: [crates/lifestream-formats/src/lgp.rs](../../crates/lifestream-formats/src/lgp/mod.rs)
- VFS integration: [crates/lifestream-vfs/src/lib.rs](../../crates/lifestream-vfs/src/lib.rs)
- Unpack command: [tools/src/lgp/unpack.rs](../../tools/src/lgp/unpack.rs)
