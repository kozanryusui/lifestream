# Purpose

Parse battle model and presentation resources in native units.

# Responsibilities

- Read split model resource counts and joint forests, and AI arena entry tables.
- Check joint forests, loose mesh references and paired vertex displacement counts.
- Decode arena draw styles, mesh pass partitions and effect sprite groups.
- Retain actor metadata and role-specific stream entry points, and decode typed instructions.
- Read packed motion banks, bounded native poses and typed camera lane programs.

# Key Files

- [ai_arena.rs](ai_arena.rs) reads party, enemy and formation script entries.
- [actor.rs](actor.rs) reads enemy, party and auxiliary script containers.
- [actor_program/mod.rs](actor_program/mod.rs) decodes instructions and raw marker scans.
- [descriptor.rs](descriptor.rs) reads model descriptors and joint records.
- [motion.rs](motion.rs) reads motion records and decodes native pose frames.
- [stage.rs](stage.rs) reads eight-byte stage companions.
- [sprite.rs](sprite.rs) reads grouped effect quads and texture-page keys.
- [lmd/mod.rs](lmd/mod.rs) reads binary/text LMD geometry and paired displacement vectors.
- [direct.rs](direct.rs) reads the joint meshes of direct `ENEMYnnn.DAT` containers.
- [stage_package.rs](stage_package.rs) reads the meshes and 8-bit TIM of direct `STAGEnn.DAT` packages.
- [camera/mod.rs](camera/mod.rs) reads camera pointer banks and eye/focus instructions.
- [camera/words.rs](camera/words.rs) decodes embedded camera word programs.

# Integration Links

- [Format crate](../lib.rs)

Run `cargo run -p tools -- vfs check --battle-models` to inspect the
installation through these parsers. Use `--battle-shadows` for `kage.dat` and
`mark.dat`, `--battle-sprites` for `.s`/`.spt` sprite tables, and
`--battle-cameras` for the three camera banks. `--battle-lmd` checks loose geometry,
including textured faces and hexadecimal word arrays, and the paired sky
displacements. Textured layout 1 remains unsupported.
