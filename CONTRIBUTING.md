# Contributing to Lifestream

This guide summarizes the rules for changes to Lifestream.
[AGENTS.md](./AGENTS.md) holds the complete rule set.

Lifestream does not accept pull requests for bug fixes or features for now.
Report bugs and request features as issues, as described in
[Reporting issues](./README.md#reporting-issues). Pull requests that fix
translations are welcome.

## Before you start

- Read [README.md](./README.md) and the README of the crate you change.
  [crates/README.md](./crates/README.md) lists the crates and their owners.
- Run `git config core.hooksPath tools/hooks` once. The pre-commit hook runs
  `tools/check-public.sh`, which rejects personal paths, e-mail addresses
  other than the GitHub noreply addresses, and new files at the repository
  root. Add a new root entry to the allowlist in `.gitignore` first.
- Commit with the GitHub noreply e-mail address
  (`git config user.email <id>+<name>@users.noreply.github.com`).
- Discuss large changes and new crate dependencies in an issue first.

## Code rules

- Write Rust and format it with `cargo fmt`.
- Do not use `unwrap()`, `expect()`, `panic!`, `todo!` or `unimplemented!`.
  The workspace lints deny them. Handle `Result` and `Option` explicitly.
- Use `get` for indices that come from game data, scripts, saves or user
  input. Plain indexing is allowed only where the surrounding code
  establishes the bound.
- An error fallback (`unwrap_or`, `let _ =`) either belongs to the documented
  contract or logs the error.
- Use `lifestream-fixed` for Q12 and angle arithmetic instead of inline shifts
  or float divisions.
- Prefer types that make invalid states impossible over `Option` or error
  returns.
- Parse binary formats with `binrw` and text formats with `nom` in
  `lifestream-formats`. Convert parser output to engine types once, at first
  use.
- Keep the code simple: no speculative abstractions, no one-line helpers used
  once, no trivial getters and setters.
- Lifestream does not reproduce glitches, memory corruption bugs or
  softlocks of the original.

## Documentation

- Every `.rs` file starts with a `//!` header that states the purpose of the
  module. Module declarations (`mod x;`) carry no `///` comment.
- Every item visible outside its module has a `///` comment. It starts with a
  present-tense summary sentence and documents the contract: units,
  coordinate spaces, invariants, who produces and consumes a value.
- Link named items with rustdoc syntax ([`Item`]).
- Write short, plain sentences. Omit filler words and comments that restate
  the code or the item name.
- Cite original constants in raw form (`0x1000`) and show derivations of magic
  numbers.

## Checks

Run these before you submit a change:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets
cargo doc --workspace --no-deps
cargo test --workspace
```

All of them must finish without warnings. Then run the narrowest
[tools](./tools/README.md) check that covers your change, for example:

| Change | Check |
| --- | --- |
| Parsers | `cargo run -p tools -- vfs check` with the format flag |
| Field opcodes | `cargo run -p tools -- field-vm check` |
| Field script behavior | `field-vm trace-diff` of a scene trace before and after the change |
| Battle effects | Battle viewer captures (`battle_stage --capture-ticks`) before and after the change |
| Scene transitions | `cargo run -p tools -- smoke --scenes` with the relevant scripts of `tools/scenes/` |

Describe in the pull request what you checked and what the results were.

## Commits

Keep commits focused on one change. Write the subject in the imperative mood,
for example "Fix the shop scroll at the last row".
