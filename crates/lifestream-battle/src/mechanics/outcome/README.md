# Purpose

Own the transition from combat to battle result preparation.

# Responsibilities

- Sample terminal combatants after required action work.
- Latch ending before end-of-battle scripts execute.
- Hold ordinary selection while required end work continues.
- Save settled party resources and stock, then retain the result for subsequent owners.
- Assemble reward proposals and commit eligible growth after end-script work drains.

# Key Files

- [mod.rs](mod.rs) coordinates fixed ending progress.
- [state.rs](state.rs) samples combatants and normalizes result flags.
- [reward.rs](reward.rs) owns enemy reward values and proposal assembly.
- [growth.rs](growth.rs) selects growth recipients and retains applied EXP/AP changes.
- [persist.rs](persist.rs) saves party state and stock and advances the outcome count.

# Integration Links

- [Battle ownership](../../README.md)
- [Result progression](../../result/README.md)
- [Command settlement](../turn/finish.rs)
- [Party reward factors](../combatant/reward.rs)
- [End script execution](../ai/end.rs)
