# Purpose

This directory contains detailed documentation for each Final Fantasy 7 file format implemented in the `lifestream-formats` crate and used by the `lifestream` game engine.

# Responsibilities

- Describe each file format's binary or text layout in enough detail to write a parser from scratch.
- Document quirks, edge cases, and malformed files discovered during implementation.
- Cross-reference related formats (e.g. how FLD references HRC, RSD, P, TEX, and A files).
- Link to source code for each parser and its usage in the engine.

# Key Files

- [index.md](index.md) -- overview, shared conventions (byte order, common types, pixel formats, LZSS compression, FF7 text encoding)
- [lgp.md](lgp.md) -- LGP archive container format
- [fld.md](fld.md) -- FLD field file format (background, walkmesh, camera, scripts, models, encounters)
- [hrc.md](hrc.md) -- HRC skeleton/joint hierarchy (text format)
- [rsd.md](rsd.md) -- RSD resource descriptor (text format)
- [a.md](a.md) -- A animation keyframes (binary format)
- [p.md](p.md) -- P polygon mesh geometry (binary format)
- [tex.md](tex.md) -- TEX texture image (binary format)

# Integration Links

- Parent: [doc/](../)
- Parser implementations: [crates/lifestream-formats/src/](../../crates/lifestream-formats/src/)
- Engine usage: [crates/lifestream-field/src/field/](../../crates/lifestream-field/src)
- Virtual file system: [crates/lifestream-vfs/src/](../../crates/lifestream-vfs/src/)
