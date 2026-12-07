# Purpose

- Own native save activation and live-state capture alongside Lifestream autosaves.
- Store field or world targets and shared memory snapshots in `.las` files.

# Responsibilities

- Handle confirmed native browser requests through core filesystem contracts.
- Capture and safely publish native saves, their `.lifestream` side files, and transition autosaves.
- Prepare saved memory and field or world destinations before activation.
- Coordinate Continue and startup loading, with rollback for failed field activation.

# Key Files

- [native_write.rs](./native_write.rs): confirmed-slot requests, memory preparation, and published-container outcomes.
- [Core native saves](../../../crates/lifestream-app/src/game/save/mod.rs): directory access, file identities, container and side-file reads and publication.
- [native_load.rs](./native_load.rs): destination resolution, field rollback, and browser outcomes.
- [activation.rs](./activation.rs): saved-field preparation and entry into destination setup.
- [`publication.rs`](./publication.rs) - Temporary-file ownership and collision-safe final naming.
- [`mod.rs`](./mod.rs) - [`SavePlugin`](./mod.rs) registration and save module boundary.
- [`resources.rs`](./resources.rs) - CLI-backed autosave folder, startup save path, startup field, startup walkmesh, and startup disc resources.
- [`target.rs`](./target.rs) - Saved field placement for destination setup.
- [`file.rs`](./file.rs) - `.las` header handling, CBOR payload encoding, filesystem loading, and filename creation.
- [`load.rs`](./load.rs) and [`startup_field.rs`](./startup_field.rs) - Startup save routing and destination completion.
- [`write.rs`](./write.rs) - Field and world autosaves after destination gameplay starts.

# Integration Links

- Parent source overview: [`../README.md`](../README.md)
- Executable CLI: [`../main.rs`](../main.rs)
- Field map transitions: [`../field/map/README.md`](../../../crates/lifestream-field/src/map/README.md)
- Persistent game memory: [`../game/README.md`](../../../crates/lifestream-app/src/game/README.md)
- Shared memory snapshots: [`../../../state/src/README.md`](../../../crates/lifestream-state/src/README.md)
