# Purpose

- Expose the standalone VFS as a Bevy resource for game loaders.

# Responsibilities

- Handle `VFSRequestLoad` with the localized index of the Steam 2013 layout and advance startup only after successful construction.
- Normalize string paths and log read errors with filenames.
- Expose raw bytes, parser-backed reads, and existence checks.
- Read file contents on demand without a file-content cache.

# Key Files

- [mod.rs](./mod.rs): Resource, load request, startup listener, and plugin.

# Integration Links

- [Engine source](../README.md).
- [Core VFS](../../../lifestream-vfs/README.md).
- [Field loaders](../../../lifestream-field/src/README.md).
- [Game memory](../game/README.md).
