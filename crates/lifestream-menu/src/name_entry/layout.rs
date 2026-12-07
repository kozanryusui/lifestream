//! Name-entry screen layout constants.
//!
//! Coordinates use the `320x240` logical UI viewport with top-left origins
//! inside each window. Rendering converts these values to the center-origin,
//! Y-up local space used by [`lifestream_ui::window::UiWindowContentRoot`].

/// Logical width of the name-entry viewport.
pub(super) const SCREEN_WIDTH: u16 = 320;
/// Prompt window height in logical UI pixels.
pub(super) const PROMPT_HEIGHT: u16 = 34;
/// Name preview window height in logical UI pixels.
pub(super) const NAME_HEIGHT: u16 = 60;
/// Bottom window Y origin in logical UI pixels.
pub(super) const BOTTOM_Y: i16 = 92;
/// Grid window width in logical UI pixels.
pub(super) const GRID_WIDTH: u16 = 236;
/// Command window X origin in logical UI pixels.
pub(super) const COMMAND_X: i16 = 233;
/// Command window width in logical UI pixels.
pub(super) const COMMAND_WIDTH: u16 = 87;
/// Bottom window height in logical UI pixels.
pub(super) const BOTTOM_HEIGHT: u16 = 147;
/// Vertical distance of the nine Japanese grid rows in logical window pixels.
pub(super) const JAPANESE_GRID_STEP_Y: f32 = 14.0;
/// Y coordinate of the first grid character in logical UI pixels.
pub(super) const GRID_FIRST_Y: f32 = 13.0;
/// Horizontal distance between grid characters in logical UI pixels.
pub(super) const GRID_STEP_X: f32 = 16.0;
/// Vertical distance between grid characters in logical UI pixels.
pub(super) const GRID_STEP_Y: f32 = 17.0;
/// X coordinate of the command text in logical UI pixels.
pub(super) const COMMAND_TEXT_X: f32 = 20.0;
/// Y coordinate of the first command row in logical UI pixels.
pub(super) const COMMAND_FIRST_Y: f32 = 73.0;
/// Y of the first of the five Japanese commands in logical window pixels.
pub(super) const JAPANESE_COMMAND_FIRST_Y: f32 = 56.0;
/// Vertical distance between command rows in logical UI pixels.
pub(super) const COMMAND_STEP_Y: f32 = 17.0;
/// X coordinate of the first name byte in logical UI pixels.
pub(super) const NAME_FIRST_X: f32 = 84.0;
/// Y coordinate of the name text in logical UI pixels.
pub(super) const NAME_Y: f32 = 22.0;
/// Horizontal distance between name bytes in logical UI pixels.
pub(super) const NAME_STEP_X: f32 = 11.0;
/// Y coordinate of the underline row in logical UI pixels.
pub(super) const UNDERLINE_Y: f32 = 37.0;
/// Width of a name underline segment in logical UI pixels.
pub(super) const UNDERLINE_WIDTH: f32 = 9.0;
/// Height of a name underline segment in logical UI pixels.
pub(super) const UNDERLINE_HEIGHT: f32 = 1.0;
