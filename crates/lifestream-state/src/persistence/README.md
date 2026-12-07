# Purpose

- Encode and restore native saves and autosave snapshots.

# Responsibilities

- Decode and encode native save containers, their side-file extensions, and autosave snapshots.
- Validate saved structures before restoring memory.
- Preserve persistent and reserved data while resetting the appropriate transient state.
- Expose previews and resume destinations without activating gameplay.
- Leave filesystem publication and destination activation to hosts.

# Key Files

- [native_capture.rs](./native_capture.rs): field resume placement applied before native encoding.
- [pc_save.rs](./pc_save.rs): Selected native-slot loading, encoding, preview refresh, and container writing.
- [native_view.rs](./native_view.rs): Saved preview and native resume destination types.
- [pc_save_tests.rs](./pc_save_tests.rs): Existing byte-preservation and failure-atomicity checks.
- [snapshot.rs](./snapshot.rs): Validated memory-region snapshots and exact restoration.
- [savemap_snapshot](./savemap_snapshot/mod.rs): Canonical savemap projection.
- [config_serde.rs](./config_serde.rs): Canonical configuration Serde adapter.
- [extension.rs](./extension.rs): Lifestream slot data of the side file next to native containers.
- [autosave.rs](./autosave.rs): Current autosave payload, placement, and format identity.

# Integration Links

- [Game state source overview](../README.md)
- [Savemap codec](./savemap_snapshot/README.md)
- [Savemap block layout](../../../lifestream-formats/src/game/savemap.rs)
- [Configuration](../configuration/README.md)
