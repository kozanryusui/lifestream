//! Materia screen entity handles live here.

use lifestream_ui::{
    canvas::UiCanvas,
    handles::{UiClippedTextStyle, UiCursorHandle, UiScreenHandle, UiWindowHandle},
    window::UiWindowSurface,
    LifestreamUi,
};

use bevy::prelude::Commands;
use lifestream_formats::EnemySkillSet;

/// Owns Materia windows, replaceable content roots, and cursors.
#[derive(Debug)]
pub(crate) struct MateriaMenuUi {
    /// Root owning every Materia window.
    pub(crate) screen: UiScreenHandle,
    /// Character and equipment window.
    pub header: UiWindowHandle,
    /// Selected-description window.
    pub(crate) description: UiWindowHandle,
    /// Selected-materia detail window.
    pub(crate) detail: UiWindowHandle,
    /// Party materia stock window.
    pub(crate) stock: UiWindowHandle,
    /// Collapsed common command window.
    pub command: UiWindowHandle,
    /// Nested Check ability-list window.
    pub(crate) ability_list: UiWindowHandle,
    /// Nested Check status window.
    pub(crate) ability_status: UiWindowHandle,
    /// Exchange selected-materia window.
    pub(crate) exchange_selected: UiWindowHandle,
    /// Exchange description window.
    pub(crate) exchange_description: UiWindowHandle,
    /// Exchange character-area window.
    pub(crate) exchange_characters: UiWindowHandle,
    /// Exchange stock window.
    pub(crate) exchange_stock: UiWindowHandle,
    /// Arrange action popup window.
    pub(crate) arrange_popup: UiWindowHandle,
    /// Trash confirmation window.
    pub(crate) trash_confirmation: UiWindowHandle,
    /// Replaceable character and equipment content.
    pub(crate) header_content: UiWindowSurface,
    /// Replaceable description content.
    pub(crate) description_content: UiWindowSurface,
    /// Replaceable detail content.
    pub(crate) detail_content: UiWindowSurface,
    /// Replaceable stock content.
    pub(crate) stock_content: UiWindowSurface,
    /// Replaceable nested Check ability-list content.
    pub(crate) ability_list_content: UiWindowSurface,
    /// Replaceable nested Check status content.
    pub(crate) ability_status_content: UiWindowSurface,
    /// Replaceable Exchange selected-materia content.
    pub(crate) exchange_selected_content: UiWindowSurface,
    /// Replaceable Exchange description content.
    pub(crate) exchange_description_content: UiWindowSurface,
    /// Replaceable Exchange character content.
    pub(crate) exchange_characters_content: UiWindowSurface,
    /// Replaceable Exchange stock content.
    pub(crate) exchange_stock_content: UiWindowSurface,
    /// Replaceable Arrange popup content.
    pub(crate) arrange_popup_content: UiWindowSurface,
    /// Replaceable Trash confirmation content.
    pub(crate) trash_confirmation_content: UiWindowSurface,
    /// Hand cursor positioned in screen-local native menu pixels.
    pub cursor: UiCursorHandle,
    /// Hand cursor positioned inside the Arrange action popup.
    pub(crate) arrange_cursor: UiCursorHandle,
    /// Hand cursor positioned inside the Check ability-list window.
    pub(crate) ability_cursor: UiCursorHandle,
    /// Hand cursor positioned inside the Trash confirmation window.
    pub(crate) trash_confirmation_cursor: UiCursorHandle,
    /// Blinking hand that marks the retained equipment or Exchange source.
    pub(crate) source_cursor: UiCursorHandle,
    /// Screen-local canvas used by cursors above overlapping windows.
    pub(crate) cursor_canvas: UiCanvas,
    /// White text clipped to the Enemy Skill name region.
    pub(crate) enemy_skill_text: UiClippedTextStyle,
    /// Enemy Skill name list of the selected materia while the detail window shows it.
    ///
    /// Detail content refreshes clear it, because the list lives in that content.
    pub(crate) enemy_skills: Option<EnemySkillScroll>,
}

/// Enemy Skill name list that scrolls through the learned skills.
#[derive(Debug)]
pub(crate) struct EnemySkillScroll {
    /// Content root that holds the names and moves up with the scroll phase.
    pub(crate) names: UiWindowSurface,
    /// Learned skills whose names the list shows.
    pub(crate) learned: EnemySkillSet,
    /// Scrolled rows whose names the content holds; `None` before the first build.
    pub(crate) cycle: Option<u64>,
}

impl MateriaMenuUi {
    /// Releases screen-owned materials and entities after the host hides this screen.
    pub(crate) fn unmount(&self, commands: &mut Commands, ui: &mut LifestreamUi) {
        ui.remove_clipped_text_style(&self.enemy_skill_text);
        commands.entity(self.screen.root).despawn();
    }
}
