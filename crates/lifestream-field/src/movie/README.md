# Purpose

- Own field movie playback state emitted by the field VM.
- Load movie camera packet files from `cd/moviecam.lgp`.
- Drive movie camera poses through wall-clock interpolation.
- Coordinate field-scene composition while a movie is active.

# Responsibilities

- Own movie playback, decoded-frame presentation, and audio handoff.
- Synchronize optional camera animation, pace the fixed field frame by one-shot
  movies, and report playback progress to the field VM.
- Coordinate movie and field composition through completion and map transitions,
  including the movie's uniform-scale placement in the field frame, the same
  scale and position as the field view, and the black mask outside the movie
  while a movie surface exists.
- Release decoder and scene resources when playback ends or is replaced.

# Key Files

- [`mod.rs`](./mod.rs) - Plugin wiring, local movie message types, and movie completion messages.
- [`runtime.rs`](./runtime.rs) - Playback request handling, camera loading, active movie state, video upload, fixed one-shot completion writeback, map-jump-aware visual cleanup, and surface teardown.
- [`camera.rs`](./camera.rs) - Movie camera packet sampling, pose-hold handling, and time-based interpolation.
- [`keyframe.rs`](./keyframe.rs) - Movie camera row conversion, invalid-pose representation, interpolated pose construction, and focal-sentinel handling.
- [`surface.rs`](./surface.rs) - Movie plane texture upload, frame placement of the movie quad and mask over the original view, and surface teardown.

# Integration Links

- Parent field module: [`../README.md`](../README.md)
- Field camera system: [`../camera/README.md`](../camera/README.md)
- Frame rules and frame cameras: [`../../../../lifestream-ui/src/README.md`](../../../lifestream-ui/src/README.md)
- Field background system: [`../background/README.md`](../background/README.md)
- Field VM integration: [`../vm/README.md`](../vm/README.md)
- Field script host movie commands: [`../vm/host/movie.rs`](../vm/host/movie.rs)
- Field VM integration: [`../vm/README.md`](../vm/README.md)
- Crate source overview: [`../../README.md`](../README.md)
- Workspace root overview: [`../../../../README.md`](../../../../README.md)
- Movie decoding and material: [`../../../../lifestream-media/src/movie/mod.rs`](../../../lifestream-media/src/movie/mod.rs)
