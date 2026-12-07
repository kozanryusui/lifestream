# Purpose

Run the startup attract sequence and the ending credits that field `las4_0`
starts after the final battle. Normal boot enters attract; a game-button press
fades to New Game / Continue. `--skip-intro` opens the choices immediately.

# Responsibilities

- Play `ending2.avi` and `ending3.avi` full screen with their audio.
- Scroll the staff lines of `cd/cr_us.lgp` with the music `roll` at the
  original pace.
- Reveal the closing caption under the strip wipe and fade to black.
- End at the title, or close the application with `--credits-quit`.
- Animate opening credit artwork with interpolated motion and fades, play
  startup logos, and repeat the attract loop until input opens the title.

# Key Files

- [lib.rs](lib.rs) registers the scene lifecycle and the end option.
- [sequence.rs](sequence.rs) owns the phases and the clock.
- [assets.rs](assets.rs) loads the lines, fonts and caption and lays out glyphs.
- [view.rs](view.rs) draws the credit view.
- [movie.rs](movie.rs) plays the full-screen movies.
- [attract/mod.rs](attract/mod.rs) registers the startup scene; its sequence,
  motion, data, assets and view modules own the loop and interpolation.

# Integration Links

- [Workspace overview](../../../README.md)
- [Line parser](../../lifestream-formats/src/credits.rs)
