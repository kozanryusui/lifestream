# Purpose

- Implement PHS and scripted party selection using authoritative party records.

# Responsibilities

- Provide party selection and character inspection for PHS and scripted hosts.
- Own reserve navigation, source selection, and screen resources.
- Commit validated party exchanges through game operations.
- Enforce the party sizes of the host's mode and report completion or cancellation.

# Key Files

- [state.rs](./state.rs): selectors, reserve roster, required size, and instructions.
- [actions.rs](./actions.rs) and [navigation.rs](./navigation.rs): input, sounds, transactions, and close outcomes.
- [windows.rs](./windows.rs) and [render.rs](./render.rs): window geometry, screen ownership, summaries, and portraits.
- [inspection.rs](./inspection.rs) and [cursor.rs](./cursor.rs): equipment/progress details and hand placement.
- [scripted.rs](./scripted.rs): scripted input and resource cleanup.
- [mod.rs](./mod.rs): screen exports and system registration.

# Integration Links

- [Menu lifecycle](../README.md)
- [PHS host](../party/phs.rs)
- [Game transactions](../../../lifestream-app/src/game/party/party_selection.rs)
- [Memory validation](../../../lifestream-state/src/party/selection.rs)
