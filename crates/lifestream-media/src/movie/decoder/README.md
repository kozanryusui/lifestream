# Purpose

- Keep WebM, VP8, and pixel-format details away from scene movie runtimes.
- Open movie bytes loaded from the VFS and expose engine-owned video stream metadata.
- Provide the timing data needed to report the shown movie frame to `MVieF`.

# Responsibilities

- Inspect WebM video streams and expose playback metadata.
- Decode video on a worker thread into validated frame planes.
- Bound queued frames and deliver them without blocking scene updates.

# Key Files

- [`mod.rs`](./mod.rs) - Decoder module boundary and exported runtime decoder type.
- [`webm.rs`](./webm.rs) - WebM demux opening, stream identification, and movie metadata extraction.
- [`vp8.rs`](./vp8.rs) - VP8 packet decode and `Yuv420P` plane extraction.

# Integration Links

- Movie module: [`../mod.rs`](../mod.rs)
- Field movie runtime: [`../../../../lifestream-field/src/field/movie/README.md`](../../../../lifestream-field/src/movie/README.md)
- Workspace root overview: [`../../../../README.md`](../../../../../README.md)
