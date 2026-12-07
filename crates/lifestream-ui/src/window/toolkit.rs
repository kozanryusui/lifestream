//! Window and screen toolkit methods live here.
//!
//! [`LifestreamUi`](crate::LifestreamUi) spawns screens, windows, replaceable content, and position animations.

use super::{
    entity::spawn_window_with_colors,
    layout::{window_root_translation, UiWindowId},
    state::{SpawnedUiWindow, UiWindowInitialPhase},
    surface::UiWindowSurface,
};
use crate::{
    animation::{UiAnimationToken, UiTranslationAnimation, UiWindowRectAnimation},
    draw::UiDrawTarget,
    geometry::UiRectCoordinates,
    handles::{UiScreenHandle, UiWindowHandle},
    LifestreamUi, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;
use std::time::Duration;

impl LifestreamUi<'_, '_> {
    /// Spawns a screen root with caller-owned lifecycle components.
    pub fn spawn_screen<ScreenBundle>(
        &mut self,
        commands: &mut Commands,
        screen_bundle: ScreenBundle,
    ) -> UiScreenHandle
    where
        ScreenBundle: Bundle,
    {
        let root = commands
            .spawn((screen_bundle, Transform::default(), Visibility::Inherited))
            .id();
        UiScreenHandle { root }
    }

    /// Spawns an open chrome-bearing UI window with a marker bundle on its root.
    pub fn spawn_window<RootBundle, R>(
        &mut self,
        commands: &mut Commands,
        window: UiWindowId,
        rect: R,
        mode: WindowMode,
        root_bundle: RootBundle,
    ) -> UiWindowSurface
    where
        RootBundle: Bundle,
        R: UiRectCoordinates,
    {
        self.spawn_window_handle(
            commands,
            window,
            rect,
            mode,
            &WindowCornerColors::default(),
            root_bundle,
        )
        .surface
    }

    /// Spawns an open chrome-bearing UI window and returns its root and content surface.
    ///
    /// Every toolkit window spawn goes through this function; `colors` selects
    /// the background corner colors.
    pub(crate) fn spawn_window_handle<RootBundle, R>(
        &mut self,
        commands: &mut Commands,
        window: UiWindowId,
        rect: R,
        mode: WindowMode,
        colors: &WindowCornerColors,
        root_bundle: RootBundle,
    ) -> UiWindowHandle
    where
        RootBundle: Bundle,
        R: UiRectCoordinates,
    {
        let logical_rect = rect.logical_rect();
        let layer = window.render_layers();
        let z = window.z_position();
        let art = window.art_set();
        let SpawnedUiWindow { root, content_root } = spawn_window_with_colors(
            commands,
            &self.gui,
            &mut self.meshes,
            &mut self.gradient_materials,
            window,
            &logical_rect,
            mode,
            UiWindowInitialPhase::Open,
            colors,
        );
        commands.entity(root).insert(root_bundle);
        UiWindowHandle {
            root,
            surface: UiWindowSurface::new(
                content_root,
                logical_rect.width,
                logical_rect.height,
                layer,
                art,
            ),
            z,
        }
    }

    /// Spawns an open window beneath a screen root.
    pub fn spawn_screen_window<RootBundle, R>(
        &mut self,
        commands: &mut Commands,
        screen: &UiScreenHandle,
        window: UiWindowId,
        rect: R,
        mode: WindowMode,
        root_bundle: RootBundle,
    ) -> UiWindowHandle
    where
        RootBundle: Bundle,
        R: UiRectCoordinates,
    {
        self.spawn_screen_window_with_colors(
            commands,
            screen,
            window,
            rect,
            mode,
            &WindowCornerColors::default(),
            root_bundle,
        )
    }

    /// Spawns an open window beneath a screen using savemap corner colors.
    pub fn spawn_screen_window_with_colors<RootBundle, R>(
        &mut self,
        commands: &mut Commands,
        screen: &UiScreenHandle,
        window: UiWindowId,
        rect: R,
        mode: WindowMode,
        colors: &WindowCornerColors,
        root_bundle: RootBundle,
    ) -> UiWindowHandle
    where
        RootBundle: Bundle,
        R: UiRectCoordinates,
    {
        let handle = self.spawn_window_handle(commands, window, rect, mode, colors, root_bundle);
        commands.entity(screen.root).add_child(handle.root);
        handle
    }

    /// Spawns a replaceable content group under `surface`.
    pub fn spawn_content(
        &mut self,
        commands: &mut Commands,
        surface: &UiWindowSurface,
    ) -> UiWindowSurface {
        let root = commands
            .spawn((
                Transform::default(),
                Visibility::Inherited,
                surface.render_layers().clone(),
            ))
            .id();
        commands.entity(surface.content_root).add_child(root);
        surface.with_content_root(root)
    }

    /// Animates a window between logical top-left positions.
    /// Width and height must stay unchanged because this animation moves only the root transform.
    pub fn animate_window_position<From, To>(
        &self,
        commands: &mut Commands,
        handle: &UiWindowHandle,
        from: From,
        to: To,
        duration: Duration,
        token: UiAnimationToken,
    ) where
        From: UiRectCoordinates,
        To: UiRectCoordinates,
    {
        let from = from.logical_rect();
        let to = to.logical_rect();
        commands
            .entity(handle.root)
            .insert(UiTranslationAnimation::linear(
                window_root_translation(&from, handle.z),
                window_root_translation(&to, handle.z),
                duration,
                token,
            ));
    }

    /// Animates window position and size between logical rectangles.
    pub fn animate_window_rect<From, To>(
        &self,
        commands: &mut Commands,
        handle: &UiWindowHandle,
        from: From,
        to: To,
        duration: Duration,
        token: UiAnimationToken,
    ) where
        From: UiRectCoordinates,
        To: UiRectCoordinates,
    {
        commands
            .entity(handle.root)
            .insert(UiWindowRectAnimation::linear(
                from.logical_rect(),
                to.logical_rect(),
                duration,
                token,
                handle.z,
            ));
    }
}
