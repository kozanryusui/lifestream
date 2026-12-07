# Purpose

- Resolve normalized game paths to loose files and LGP archive members.

# Responsibilities

- Resolve supported installation layouts and normalize virtual paths.
- Index loose files and archives with deterministic precedence.
- Mount the localized sources of a layout at language-neutral paths and report the installed languages.
- Expose byte and parser-backed reads with contextual errors.

# Key Files

- [lib.rs](./src/lib.rs): VFS construction and file access.
- [root.rs](./src/root.rs): Installation-root resolution.
- [vfspath.rs](./src/vfspath.rs): Path normalization and components.
- [language.rs](./src/language.rs): Game languages and per-language values.
- [layout.rs](./src/layout.rs): Localized and unsupported sources of the Steam layouts.
- Usage: `let vfs = VFS::from_path("./ff7")?; let bytes = vfs.get(&VFSPath::from("ff7/data/field/maplist"))?;`

# Integration Links

- [Project](../../README.md).
- [Formats](../lifestream-formats/README.md).
- [Engine integration](../lifestream-app/src/vfs/README.md).
