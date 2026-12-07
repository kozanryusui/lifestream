//! Constructs battle command windows and cursor entities after scene setup.
//!
//! The screen is a child of the battle root. Shared UI assets supply chrome,
//! fonts and hand sprites; battle focus systems own visibility and positioning.

use super::{
    column_x,
    gil::{self, GilValue},
    help::{HelpLabel, HelpWindow},
    label::LabelHold,
    party_switch::SwitchArea,
    reels::ReelArea,
    square::SquareArea,
    CommandCursor, CommandLabel, DefendCursor, DigitSource, FocusWindow, FooterMark,
    FooterMarkKind, FooterRow, GroupMarker, LimitLevelIcon, LimitTint, LimitWindow, ListCell,
    ListCursor, ListDigits, ListField, ListIcon, MenuScreen, ScreenReady, SideWindow, TargetCursor,
    WidthShift, CHANGE_ROW, COMMAND_WIDTHS, DEFEND_ROW, LIMIT_WINDOW_HEIGHT,
};
use crate::art::BattlePanelSprites;
use crate::{
    camera::frame::{BottomAnchor, RelativeAnchor},
    combatant::party::PartyMember,
    menu::state::{CommandChoice, MenuState},
    message::hud::{MessageLabel, MessageScreen, MessageTint, MessageWindow},
    mode::BattleMode,
    state::BattleSceneRoot,
};
use lifestream_app::game::GameMemory;
use lifestream_app::vfs::VFS;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::UI_HEIGHT,
    canvas::UiCanvas,
    draw::UiDrawTarget,
    geometry::{UiPointCoordinates, UiRectLowRes},
    gradient::{UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    handles::UiScreenHandle,
    resources::{FontColor, UiArtSet},
    text::{effects::UiRainbowRate, mutable::UiTextFit},
    window::{UiWindowId, UiWindowSurface},
    LifestreamUi, UiPointLowRes, WindowMode,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_vfs::Language;
use log::error;

/// Builds selection presentation in [`Last`] after actor and menu construction.
///
/// Model previews and enemy-only scenes omit command UI. Scene teardown removes
/// the screen and all descendants through their parent relationship.
pub(crate) fn spawn(
    mut commands: Commands,
    mut ui: LifestreamUi,
    game: Res<GameMemory>,
    sprites: Res<BattlePanelSprites>,
    roots: Query<
        (Entity, Option<&BattleMode>),
        (With<BattleSceneRoot>, With<MenuState>, Without<ScreenReady>),
    >,
    party: Query<(), With<PartyMember>>,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
) {
    if party.is_empty() {
        return;
    }
    for (root, mode) in &roots {
        // The menu screen holds the command, list, help and panel windows, which
        // keep their distance to the window bottom.
        let screen = ui.spawn_screen(&mut commands, (MenuScreen, BottomAnchor));
        commands
            .entity(root)
            .add_child(screen.root)
            .insert((ScreenReady, LabelHold::default()));
        spawn_commands(&mut commands, &mut ui, &screen, &game);
        spawn_lists(&mut commands, &mut ui, &screen, &game, &sprites);
        spawn_limits(&mut commands, &mut ui, &screen, &game, &sprites);
        spawn_items(&mut commands, &mut ui, &screen, &game);
        spawn_messages(&mut commands, &mut ui, &screen, root, &game);
        let gil = spawn_gil(&mut commands, &mut ui, &screen, &game);
        if let Err(error) = gil::spawn_background(
            &mut commands,
            &gil,
            &vfs,
            &mut gil::BackgroundAssets {
                images: &mut images,
                meshes: &mut ui.meshes,
                materials: &mut ui.materials,
            },
        ) {
            error!("Gil Toss background unavailable: {error:#}");
        }
        spawn_reels(&mut commands, &mut ui, &screen, &game, mode);
        spawn_pause(&mut commands, &mut ui, &screen, root, &game);
    }
}

/// Builds the command and Defend windows with their labels and hands.
fn spawn_commands(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
) {
    // The window starts at the one-column width 60; [`present::command_widths`]
    // widens it to 109, 157 or 197 for two to four columns.
    let command = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 1 },
        UiRectLowRes::new(72.0, 170.0, 60.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::Commands,
    );
    for column in 0..COMMAND_WIDTHS.len() {
        for row in 0..4 {
            let label = ui.mutable_label(
                commands,
                &command.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(6.0 + column_x(column), 5.0 + row as f32 * 12.0),
                1.0,
                1.0,
            );
            // The Limit label steps its palette every second 60 Hz menu tick: 60 / 2 = 30 steps per second.
            commands.entity(label.root).insert((
                CommandLabel { row, column },
                // The next column starts 52 pixels after the first and 44 after the
                // others; 4 pixels keep the labels apart.
                UiTextFit {
                    max_width: if column == 0 { 48.0 } else { 40.0 },
                },
                WidthShift::default(),
                UiRainbowRate {
                    steps_per_second: 30.0,
                },
            ));
        }
    }
    ui.hand_cursor(
        commands,
        &command.surface,
        (CommandCursor, WidthShift::default()),
        UiPointLowRes::new(-18.0, 7.0),
        2.0,
    );
    // Change opens left of the command window and Defend at its right edge. Both
    // windows use record (24,170,56,24); the original opens them at x 24 and
    // x 72 + width - 8, 124 for one column, at y 0xa9 + 12 * row = 169 + 12 * row.
    for (change, x, label_x, focus, row) in [
        (true, 24.0, 8.0, FocusWindow::Change, CHANGE_ROW),
        (false, 124.0, 9.0, FocusWindow::Defend, DEFEND_ROW),
    ] {
        let window = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            // Like the lists, they draw over the command window, which stays open.
            UiWindowId::Battle { depth: 2 },
            UiRectLowRes::new(x, 169.0, 56.0, 24.0),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            focus,
        );
        commands.entity(window.root).insert(SideWindow {
            change,
            row: 0,
            columns: 1,
            z: window.z,
        });
        // The label starts at native window x + 8 (Change) or + 9 (Defend), y + 7.
        let label = ui.mutable_label(
            commands,
            &window.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(label_x, 7.0),
            1.0,
            1.0,
        );
        commands
            .entity(label.root)
            .insert(CommandLabel { row, column: 0 });
        ui.hand_cursor(
            commands,
            &window.surface,
            DefendCursor,
            UiPointLowRes::new(label_x - 24.0, 9.0),
            2.0,
        );
    }
}

/// Builds the Magic, Summon and Enemy Skill lists and their detail windows.
fn spawn_lists(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
    sprites: &BattlePanelSprites,
) {
    let list = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(0.0, 174.0, 251.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Magic,
        },
    );
    for index in 0..9 {
        let label = ui.mutable_label(
            commands,
            &list.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(
                21.0 + (index % 3) as f32 * 78.0,
                6.0 + (index / 3) as f32 * 16.0,
            ),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ListCell {
            index,
            field: ListField::MagicName,
        });
        // The marker sits 52 pixels right of the name, at native (73 + 78 * column, 182 + 16 * row).
        let marker = ui.atlas_sprite(
            commands,
            &list.surface,
            &sprites.group_marker,
            UiPointLowRes::new(
                73.0 + (index % 3) as f32 * 78.0,
                8.0 + (index / 3) as f32 * 16.0,
            ),
            1.0,
        );
        commands
            .entity(marker)
            .insert((GroupMarker { index }, Visibility::Hidden));
    }
    ui.hand_cursor(
        commands,
        &list.surface,
        ListCursor {
            columns: 3,
            x: -125.5 - 3.0 + 12.0,
            spacing: 78.0,
            top: 6.0,
            row_height: 16.0,
        },
        UiPointLowRes::new(-3.0, 8.0),
        2.0,
    );
    let detail = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(251.0, 174.0, 69.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Magic,
        },
    );
    spawn_footer(
        commands,
        ui,
        &detail.surface,
        sprites,
        &[FooterRow::All, FooterRow::Quadra],
    );
    // The Summon list draws one name column at native x 112 and its own MP footer.
    let summons = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(0.0, 174.0, 251.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Summon,
        },
    );
    for index in 0..3 {
        let label = ui.mutable_label(
            commands,
            &summons.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(56.0, 6.0 + index as f32 * 16.0),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ListCell {
            index,
            field: ListField::SummonName,
        });
    }
    ui.hand_cursor(
        commands,
        &summons.surface,
        ListCursor {
            columns: 1,
            x: -125.5 + 30.0 + 12.0,
            spacing: 0.0,
            top: 6.0,
            row_height: 16.0,
        },
        UiPointLowRes::new(30.0, 8.0),
        2.0,
    );
    let summon_detail = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(251.0, 174.0, 69.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Summon,
        },
    );
    spawn_footer(
        commands,
        ui,
        &summon_detail.surface,
        sprites,
        &[FooterRow::Quadra],
    );
    // The Enemy Skill list draws name columns at native x 24 and 144 and an MP
    // footer without use count rows.
    let skills = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(0.0, 174.0, 251.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::EnemySkill,
        },
    );
    for index in 0..6 {
        let label = ui.mutable_label(
            commands,
            &skills.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(
                24.0 + (index % 2) as f32 * 120.0,
                6.0 + (index / 2) as f32 * 16.0,
            ),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ListCell {
            index,
            field: ListField::SkillName,
        });
    }
    ui.hand_cursor(
        commands,
        &skills.surface,
        ListCursor {
            columns: 2,
            x: -125.5 + 12.0,
            spacing: 120.0,
            top: 6.0,
            row_height: 16.0,
        },
        UiPointLowRes::new(0.0, 8.0),
        2.0,
    );
    let skill_detail = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(251.0, 174.0, 69.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::EnemySkill,
        },
    );
    spawn_footer(commands, ui, &skill_detail.surface, sprites, &[]);
}

/// Builds window 24 with the Limit header, level icons, red interiors, names and hand.
fn spawn_limits(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
    sprites: &BattlePanelSprites,
) {
    // Window 24 lists the selected level's Limits at native (176, 368 + 30 * row).
    let limits = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(80.0, 174.0, 136.0, LIMIT_WINDOW_HEIGHT),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Limit,
        },
    );
    commands.entity(limits.root).insert(LimitWindow {
        rows: 0,
        z: limits.z,
        content: limits.surface.content_root,
    });
    // The header captions sit at native (85,178) and (114,178), the level icon at (140,176).
    for (sprite, x) in sprites.limit_header.iter().zip([5.0, 34.0]) {
        ui.atlas_sprite(
            commands,
            &limits.surface,
            sprite,
            UiPointLowRes::new(x, 4.0),
            1.0,
        );
    }
    for (level, sprite) in sprites.limit_levels.iter().enumerate() {
        let icon = ui.atlas_sprite(
            commands,
            &limits.surface,
            sprite,
            UiPointLowRes::new(60.0, 2.0),
            1.0,
        );
        commands.entity(icon).insert(LimitLevelIcon { level });
    }
    // The red interior adds 0x90 red to the whole window, inset 3 pixels on each side.
    let red = UiGradientCorners::from_argb(0xff90_0000, 0xff90_0000, 0xff90_0000, 0xff90_0000);
    for (rows, height) in [(1, 19.0), (2, 35.0), (3, 51.0)] {
        let tint = ui.gradient_rects(
            commands,
            &limits.surface,
            &[UiGradientRect::new(0.0, 0.0, 130.0, height, red.clone())],
            UiGradientBlendMode::Additive,
            UiPointLowRes::new(3.0, 3.0),
            0.5,
        );
        commands.entity(tint).insert(LimitTint { rows });
    }
    for index in 0..3 {
        let label = ui.mutable_label(
            commands,
            &limits.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(8.0, 10.0 + index as f32 * 15.0),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ListCell {
            index,
            field: ListField::LimitName,
        });
    }
    ui.hand_cursor(
        commands,
        &limits.surface,
        ListCursor {
            columns: 1,
            x: -68.0 - 18.0 + 12.0,
            spacing: 0.0,
            top: 10.0,
            row_height: 15.0,
        },
        UiPointLowRes::new(-18.0, 12.0),
        2.0,
    );
}

/// Builds the item list with its names, stocks, icons and hand.
fn spawn_items(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
) {
    let items = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(0.0, 174.0, 320.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::List {
            choice: CommandChoice::Item,
        },
    );
    for index in 0..3 {
        // The colon sits at native (183, 182 + 16 * row), the count two slots at x 189.
        for (field, x) in [(ListField::ItemName, 65.0), (ListField::Stock, 183.0)] {
            let label = ui.mutable_label(
                commands,
                &items.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(x, 6.0 + index as f32 * 16.0),
                1.0,
                1.0,
            );
            commands
                .entity(label.root)
                .insert(ListCell { index, field });
        }
        spawn_digits(
            commands,
            &items.surface,
            DigitSource::Stock(index),
            2,
            UiPointLowRes::new(189.0, 8.0 + index as f32 * 16.0),
        );
        let icon = commands
            .spawn((
                ListIcon {
                    row: index,
                    shown: None,
                },
                Transform::from_translation(items.surface.top_left_position(
                    UiPointLowRes::new(47.0, 4.0 + index as f32 * 16.0).logical_point(),
                    1.0,
                )),
                Visibility::Inherited,
                items.surface.render_layers().clone(),
            ))
            .id();
        commands.entity(items.surface.content_root).add_child(icon);
    }
    ui.hand_cursor(
        commands,
        &items.surface,
        ListCursor {
            columns: 1,
            x: -160.0 + 20.0 + 12.0,
            spacing: 0.0,
            top: 6.0,
            row_height: 16.0,
        },
        UiPointLowRes::new(20.0, 8.0),
        2.0,
    );
}

/// Builds the help window on the menu screen and the message window on its own screen under `root`.
fn spawn_messages(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    root: Entity,
    game: &GameMemory,
) {
    // Help and message backgrounds blend over the scene at alpha 0x80.
    let help = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 3 },
        UiRectLowRes::new(0.0, 142.0, 320.0, 24.0),
        WindowMode::Transparent,
        game.memory.window_corner_colors(),
        HelpWindow,
    );
    let label = ui.mutable_label(
        commands,
        &help.surface,
        "",
        FontColor::White,
        UiPointLowRes::new(160.0, 6.0),
        1.0,
        1.0,
    );
    commands.entity(label.root).insert(HelpLabel);
    // Messages stay visible after the ending hides the menu screen.
    let message_screen = ui.spawn_screen(commands, MessageScreen);
    commands.entity(root).add_child(message_screen.root);
    let message = ui.spawn_screen_window_with_colors(
        commands,
        &message_screen,
        UiWindowId::Battle { depth: 3 },
        UiRectLowRes::new(16.0, 8.0, 288.0, 24.0),
        WindowMode::Transparent,
        game.memory.window_corner_colors(),
        MessageWindow,
    );
    // The red interior adds 0x70 red to the window, inset 3 pixels on each side.
    let red = UiGradientCorners::from_argb(0xff70_0000, 0xff70_0000, 0xff70_0000, 0xff70_0000);
    let tint = ui.gradient_rects(
        commands,
        &message.surface,
        &[UiGradientRect::new(0.0, 0.0, 282.0, 18.0, red)],
        UiGradientBlendMode::Additive,
        UiPointLowRes::new(3.0, 3.0),
        0.5,
    );
    commands.entity(tint).insert(MessageTint);
    let label = ui.mutable_label(
        commands,
        &message.surface,
        "",
        FontColor::White,
        UiPointLowRes::new(144.0, 6.0),
        1.0,
        1.0,
    );
    commands.entity(label.root).insert(MessageLabel);
}

/// Builds the Gil Toss window and returns its surface.
fn spawn_gil(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
) -> UiWindowSurface {
    // The Gil Toss window spans logical (50,174)..(214,232).
    let gil = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(50.0, 174.0, 164.0, 58.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::Gil,
    );
    // A question wider than the 164-pixel window uses the room to its left.
    let question = ui.text.game.battle.raise.question;
    let question_x = 10.0_f32
        .min(158.0 - ui.label_width(&gil.surface, question))
        .max(4.0);
    ui.mutable_label(
        commands,
        &gil.surface,
        question,
        FontColor::White,
        UiPointLowRes::new(question_x, 6.0),
        1.0,
        1.0,
    );
    // Window-local positions per language: caption X, middle caption Y and value X.
    let (caption_x, after_y, value_x) = match ui.text.language {
        Language::En | Language::Fr | Language::Ja => (22.0, 28.0, 82.0),
        Language::Es => (16.0, 31.0, 82.0),
        Language::De => (16.0, 31.0, 92.0),
    };
    for (row, (caption, value)) in [
        (ui.text.game.battle.raise.gil, GilValue::Selected),
        (ui.text.game.battle.raise.after, GilValue::Remaining),
        (ui.text.game.battle.raise.on_hand, GilValue::Total),
    ]
    .into_iter()
    .enumerate()
    {
        let y = [19.0, after_y, 43.0][row];
        ui.mutable_label(
            commands,
            &gil.surface,
            caption,
            FontColor::Normal,
            UiPointLowRes::new(caption_x, y),
            1.0,
            1.0,
        );
        // The amounts use ten battle-window digit slots at screen Y 195, 207 and
        // 219, which is window-local Y 21, 33 and 45.
        spawn_digits(
            commands,
            &gil.surface,
            DigitSource::Gil(value),
            10,
            UiPointLowRes::new(value_x, [21.0, 33.0, 45.0][row]),
        );
    }
    gil.surface
}

/// Builds the reel window and, in Battle Square battles, window 28.
fn spawn_reels(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
    mode: Option<&BattleMode>,
) {
    // Window 27 spans the screen width; the reels center themselves inside it.
    // Like the lists, it covers the command window, which stays open beneath it.
    let reels = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 2 },
        UiRectLowRes::new(0.0, 174.0, 320.0, 56.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::Reels,
    );
    let area = commands
        .spawn((
            ReelArea::default(),
            Transform::from_translation(
                reels
                    .surface
                    .top_left_position(UiPointLowRes::new(0.0, 0.0).logical_point(), 1.0),
            ),
            Visibility::Inherited,
            reels.surface.render_layers().clone(),
        ))
        .id();
    commands.entity(reels.surface.content_root).add_child(area);
    // Window 28 spans the screen width like the reel window.
    if mode.is_some_and(|mode| mode.square().is_some()) {
        let square = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            UiWindowId::Battle { depth: 1 },
            UiRectLowRes::new(0.0, 174.0, 320.0, 56.0),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            FocusWindow::Square,
        );
        let area = commands
            .spawn((
                SquareArea::default(),
                Transform::from_translation(
                    square
                        .surface
                        .top_left_position(UiPointLowRes::new(0.0, 0.0).logical_point(), 1.0),
                ),
                Visibility::Inherited,
                square.surface.render_layers().clone(),
            ))
            .id();
        commands.entity(square.surface.content_root).add_child(area);
    }
    // Window 9 of the party switch prompt spans the screen width at native
    // (0, 348, 640, 120), in front of the party panel.
    let switch = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Battle { depth: 1 },
        UiRectLowRes::new(0.0, 174.0, 320.0, 60.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::PartySwitch,
    );
    let area = commands
        .spawn((
            SwitchArea::default(),
            Transform::from_translation(
                switch
                    .surface
                    .top_left_position(UiPointLowRes::new(0.0, 0.0).logical_point(), 1.0),
            ),
            Visibility::Inherited,
            switch.surface.render_layers().clone(),
        ))
        .id();
    commands.entity(switch.surface.content_root).add_child(area);
}

/// Builds the pause window on its own screen under `root` and the target hands on the menu screen.
fn spawn_pause(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    root: Entity,
    game: &GameMemory,
) {
    // The pause window keeps its relative height in the visible area: its
    // center row `83 + 24 / 2 = 95` stays at `95 / 240` of the visible height.
    let pause_screen = ui.spawn_screen(commands, RelativeAnchor(95.0 / UI_HEIGHT));
    commands.entity(root).add_child(pause_screen.root);
    let pause = ui.spawn_screen_window_with_colors(
        commands,
        &pause_screen,
        UiWindowId::Battle { depth: 3 },
        UiRectLowRes::new(140.0, 83.0, 48.0, 24.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        FocusWindow::Pause,
    );
    ui.centered_label(
        commands,
        &pause.surface,
        ui.text.game.battle.pause,
        FontColor::White,
        UiPointLowRes::new(24.0, 6.0),
        1.0,
        1.0,
    );
    let canvas = UiCanvas::new_child(
        RenderLayers::layer(UiPlane::Battle.id()),
        UI_HEIGHT,
        screen.root,
    )
    .with_art(UiArtSet::Low);
    let hand = (
        ui.meshes.add(ui.gui.cursor.hand.low.build_quad_mesh()),
        ui.gui.cursor.hand_material.clone(),
    );
    let refused = (
        ui.meshes.add(ui.gui.cursor.refused.build_quad_mesh()),
        ui.gui.cursor.refused_material.clone(),
    );
    for index in 0..10 {
        ui.hand_cursor(
            commands,
            &canvas,
            TargetCursor {
                index,
                hand: hand.clone(),
                refused: refused.clone(),
            },
            UiPointLowRes::new(0.0, 0.0),
            // The refused anchor overlaps the help window, `Battle { depth: 3 }` at
            // 300 + 40 + 3 * 10 = 370, so the hands draw above every battle window.
            UiPlane::CONTENT_Z + 80.0,
        );
    }
}

/// Builds the "MP needed" footer of a Magic, Summon or Enemy Skill detail window.
///
/// Positions follow the original footer origin at native (264, 174): the header
/// at (+3, 0), the cost and current MP at (+0, +18) and (+25, +18) around the
/// slash at (+21, +18), and the Quadra Magic and All use count rows at +28 and
/// +39 with their counts at (+19, +30) and (+19, +42). `rows` lists the rows whose caption the window
/// shows: both for Magic and [`FooterRow::Quadra`] for Summon, whose remaining
/// uses show in the All row without a caption. Enemy Skill passes no rows and
/// draws no use counts.
fn spawn_footer(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    sprites: &BattlePanelSprites,
    rows: &[FooterRow],
) {
    ui.atlas_sprite(
        commands,
        surface,
        &sprites.mp_needed,
        UiPointLowRes::new(16.0, 0.0),
        1.0,
    );
    spawn_digits(
        commands,
        surface,
        DigitSource::Cost,
        3,
        UiPointLowRes::new(13.0, 18.0),
    );
    ui.atlas_sprite(
        commands,
        surface,
        &sprites.slash,
        UiPointLowRes::new(34.0, 18.0),
        1.0,
    );
    spawn_digits(
        commands,
        surface,
        DigitSource::Mp,
        3,
        UiPointLowRes::new(38.0, 18.0),
    );
    if rows.is_empty() {
        return;
    }
    // The Quadra Magic row comes first; the All row below it also holds the
    // remaining uses of a summon.
    for (row, label_y, count_y) in [
        (FooterRow::Quadra, 28.0, 30.0),
        (FooterRow::All, 39.0, 42.0),
    ] {
        if rows.contains(&row) {
            let label = ui.mutable_label(
                commands,
                surface,
                "",
                FontColor::White,
                UiPointLowRes::new(8.0, label_y),
                1.0,
                1.0,
            );
            commands.entity(label.root).insert((
                FooterMark {
                    row,
                    kind: FooterMarkKind::Label,
                },
                Visibility::Hidden,
            ));
        }
        spawn_digits(
            commands,
            surface,
            DigitSource::Uses(row),
            2,
            UiPointLowRes::new(32.0, count_y),
        );
        for (sprite, x, kind) in [
            (&sprites.unlimited, 32.0, FooterMarkKind::Unlimited),
            (&sprites.times, 48.0, FooterMarkKind::Times),
        ] {
            let mark = ui.atlas_sprite(
                commands,
                surface,
                sprite,
                UiPointLowRes::new(x, count_y),
                1.0,
            );
            commands
                .entity(mark)
                .insert((FooterMark { row, kind }, Visibility::Hidden));
        }
    }
}

/// Spawns an empty [`ListDigits`] root whose digit sprites start at `point`.
fn spawn_digits(
    commands: &mut Commands,
    surface: &UiWindowSurface,
    source: DigitSource,
    slots: u32,
    point: UiPointLowRes,
) {
    let root = commands
        .spawn((
            ListDigits {
                source,
                slots,
                shown: None,
            },
            Transform::from_translation(surface.top_left_position(point.logical_point(), 1.0)),
            Visibility::Inherited,
            surface.render_layers().clone(),
        ))
        .id();
    commands.entity(surface.content_root).add_child(root);
}
