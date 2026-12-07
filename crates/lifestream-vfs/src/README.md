# Purpose

- Resolve normalized game paths to loose files and LGP archive members.

# Responsibilities

- Resolve data roots and maintain the virtual file index.
- Normalize paths and apply deterministic archive and loose-file precedence.
- Mount the localized sources of a layout at language-neutral paths and report the installed languages.
- Read bounded file content through format parsers or byte access.
- Preserve source-path context in construction and read failures.

# Key Files

- [lib.rs](./lib.rs): VFS construction and file access.
- [root.rs](./root.rs): Installation-root resolution.
- [vfspath.rs](./vfspath.rs): Path normalization and components.
- [language.rs](./language.rs): Game languages and per-language values.
- [layout.rs](./layout.rs): Localized sources of the 2013 Steam layout.
- Usage: `let vfs = VFS::localized("./ff7", &STEAM, Language::En)?; let bytes = vfs.get(&VFSPath::from("ff7/data/lang/kernel/kernel2.bin"))?;`
- Tools usage with English physical paths: `let vfs = VFS::from_path("./ff7")?; let bytes = vfs.get(&VFSPath::from("ff7/data/field/maplist"))?;`

# Integration Links

- [Project](../../../README.md).
- [Formats](../../lifestream-formats/README.md).
- [Engine integration](../../lifestream-app/src/vfs/README.md).
