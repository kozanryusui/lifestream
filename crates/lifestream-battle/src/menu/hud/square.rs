//! Draws the content of window 28 between Battle Square rounds.
//!
//! [`SquareRound`] owns the window state and [`BattleSquare`] in
//! [`BattleMode::BattleSquare`] the reel columns;
//! rendering redraws the text, the cursor and the reel icons when the drawn state
//! changes. The window owns a [`SquareArea`] whose children are the drawn entities.
//!
//! # Native layout
//!
//! The window spans the screen width at native `(0, 348, 640, 112)`; positions
//! below are native window-local pixels, which halve to logical pixels.
//!
//! | State | Content |
//! | --- | --- |
//! | Greeting | `GREAT!!` centered on Y 24 |
//! | Choice | `Keep goin'?` at `(32, 16)`, the choices at `(92, 56)`, `Current Battle Points` at `(352, 24)`, the points in ten digits at `(480, 56)`, the hand at `(40 + 144 * choice, 62)` |
//! | Prompt | `Slot start!` centered on Y 44 |
//! | Spinning | `n` columns from X `320 - 32 * n`, 64 pixels apart; row `r` of four at Y `-104 + 64 * r + 8 * (counter & 7)`, plus the fractional counter's share of the next 8 pixels, clipped to `(320 - 32 * n, 6, 64 * n, 100)` |
//! | Result | The landed handicap text at `(170, 24)`, `Then, go for it!` at `(274, 56)` |
//!
//! The greeting, prompt and handicap texts cycle through the eight font colors
//! with the window's menu frame.

use super::reels;
use crate::art::HandicapIconSprites;
use crate::{
    mode::BattleMode,
    square::{BattleSquare, SquareRound, SquareWindow},
};
use lifestream_app::game::GameMemory;
use lifestream_ui::{
    canvas::UiCanvas,
    resources::{FontColor, NumberColor, UiArtSet},
    LifestreamUi, NumberFormat, UiPointHighRes, UiPointLowRes, UiRectHighRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Marks the window-local origin of window 28 and records its drawn state.
#[derive(Component, Default)]
pub(crate) struct SquareArea {
    /// Drawn state of the children, or `None` before the first draw.
    shown: Option<SquareDraw>,
}

/// Lists the round state values that window 28 draws.
///
/// The cycling text color is the font color index `frame & 7`.
#[derive(Clone, PartialEq)]
enum SquareDraw {
    /// Draws nothing without a round or without the handicap icons while spinning.
    Empty,
    /// Draws `GREAT!!` in the cycling color.
    Greeting(u8),
    /// Draws the choice with the cursor on `No way!` when `quit` is set.
    Choice {
        /// Whether the cursor rests on `No way!`.
        quit: bool,
        /// Battle Square points from game memory.
        points: u32,
    },
    /// Draws `Slot start!` in the cycling color.
    Prompt(u8),
    /// Draws the reel columns.
    Spinning {
        /// Drawn fractional counters in column order.
        shown: Vec<f32>,
    },
    /// Draws the text of the landed handicap icon in the cycling color.
    Result {
        /// Landed handicap icon id of the last column.
        icon: Option<u8>,
        /// Cycling color index.
        color: u8,
    },
}

/// Defines the reel area top below the window top: native Y 354 - 348.
const AREA_TOP: i16 = 6;

/// Defines the reel area height in native pixels.
const AREA_HEIGHT: u16 = 100;

/// Redraws window 28 in [`Update`] from the round state when the drawn state changes.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    icons: Option<Res<HandicapIconSprites>>,
    game: Option<Res<GameMemory>>,
    fixed: Res<Time<Fixed>>,
    roots: Query<(&SquareRound, &BattleMode)>,
    mut areas: Query<(Entity, &mut SquareArea, &RenderLayers, Option<&Children>)>,
) {
    let round = roots
        .single()
        .ok()
        .and_then(|(round, mode)| Some((round, mode.square()?)));
    let points = game
        .as_ref()
        .map_or(0, |game| game.memory.battle_square_points());
    let draw = match round {
        None => SquareDraw::Empty,
        Some((round, square)) => {
            let color = (round.frame & 7) as u8;
            match &round.window {
                SquareWindow::Greeting => SquareDraw::Greeting(color),
                SquareWindow::Choice { quit } => SquareDraw::Choice {
                    quit: *quit,
                    points,
                },
                SquareWindow::Prompt => SquareDraw::Prompt(color),
                SquareWindow::Spinning(_) if icons.is_none() => SquareDraw::Empty,
                SquareWindow::Spinning(cadence) => SquareDraw::Spinning {
                    shown: square
                        .columns
                        .iter()
                        .enumerate()
                        .map(|(index, column)| {
                            cadence.drawn(index, column.counter, fixed.overstep_fraction())
                        })
                        .collect(),
                },
                SquareWindow::Result => SquareDraw::Result {
                    icon: square.columns.last().map(|column| column.landed().icon),
                    color,
                },
            }
        }
    };
    for (entity, mut area, layers, children) in &mut areas {
        if area.shown.as_ref() == Some(&draw) {
            continue;
        }
        area.shown = Some(draw.clone());
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        let Some((round, square)) = round else {
            continue;
        };
        let canvas = UiCanvas::new_child(layers.clone(), 0.0, entity).with_art(UiArtSet::Low);
        // The cycling texts select font color `frame & 7`.
        let cycling = FontColor::all()
            .get((round.frame & 7) as usize)
            .cloned()
            .unwrap_or(FontColor::White);
        match &round.window {
            SquareWindow::Greeting => {
                ui.centered_label(
                    &mut commands,
                    &canvas,
                    ui.text.game.battle.square.great,
                    cycling,
                    UiPointLowRes::new(160.0, 12.0),
                    0.0,
                    1.0,
                );
            }
            SquareWindow::Choice { quit } => {
                let square_text = &ui.text.game.battle.square;
                // A wider heading grows to the left of the screen edge.
                let points_x =
                    176.0_f32.min(312.0 - ui.label_width(&canvas, square_text.current_points));
                // The executable holds both choices in a slot, separated by spaces.
                let second = second_choice_offset(&ui, square_text.choices);
                for (text, x, y) in [
                    (square_text.keep_going, 16.0, 8.0),
                    (square_text.choices, 46.0, 28.0),
                    (square_text.current_points, points_x, 12.0),
                ] {
                    ui.label(
                        &mut commands,
                        &canvas,
                        text,
                        FontColor::White,
                        UiPointLowRes::new(x, y),
                        0.0,
                        1.0,
                    );
                }
                ui.number(
                    &mut commands,
                    &canvas,
                    points,
                    NumberFormat::digits(10),
                    NumberColor::Normal,
                    UiPointLowRes::new(240.0, 28.0),
                    0.0,
                );
                // The hand sits 26 logical pixels before the choice it points at.
                let choice = if *quit { second } else { 0.0 };
                ui.hand_cursor(
                    &mut commands,
                    &canvas,
                    (),
                    UiPointLowRes::new(20.0 + choice, 27.0),
                    1.0,
                );
            }
            SquareWindow::Prompt => {
                ui.centered_label(
                    &mut commands,
                    &canvas,
                    ui.text.game.battle.square.slot_start,
                    cycling,
                    UiPointLowRes::new(160.0, 22.0),
                    0.0,
                    1.0,
                );
            }
            SquareWindow::Spinning(_) => {
                let (Some(icons), SquareDraw::Spinning { shown }) = (icons.as_ref(), &draw) else {
                    continue;
                };
                draw_reels(&mut commands, &mut ui, &canvas, icons, square, shown);
            }
            SquareWindow::Result => {
                let text = square
                    .columns
                    .last()
                    .and_then(|column| {
                        ui.text
                            .game
                            .battle
                            .square
                            .handicaps
                            .get(usize::from(column.landed().icon))
                    })
                    .copied()
                    .unwrap_or_default();
                ui.label(
                    &mut commands,
                    &canvas,
                    text,
                    cycling,
                    UiPointLowRes::new(85.0, 12.0),
                    0.0,
                    1.0,
                );
                ui.label(
                    &mut commands,
                    &canvas,
                    ui.text.game.battle.square.go_for_it,
                    FontColor::White,
                    UiPointLowRes::new(137.0, 28.0),
                    0.0,
                    1.0,
                );
            }
        }
    }
}

/// Draws the reel columns with the drawn counters `shown` and their edge shading.
fn draw_reels(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    icons: &HandicapIconSprites,
    square: &BattleSquare,
    shown: &[f32],
) {
    let Ok(count) = u16::try_from(square.columns.len()) else {
        return;
    };
    let Ok(left) = i16::try_from(320 - 32 * u32::from(count)) else {
        return;
    };
    let clip = UiRectHighRes::new(left, AREA_TOP, 64 * count, AREA_HEIGHT);
    for (index, (column, drawn)) in square.columns.iter().zip(shown).enumerate() {
        let (counter, part) = reels::split(*drawn);
        for row in 0..4 {
            let Some(icon) = icons.icons.get(usize::from(column.row(row, counter).icon)) else {
                continue;
            };
            // Screen row Y 244 + 64 * r is 104 native pixels above the window top at Y 348.
            let y = -104.0 + 64.0 * row as f32 + 8.0 * (f32::from(counter & 7) + part);
            ui.clipped_textured_rect(
                commands,
                canvas,
                icon,
                &icons.uv,
                32.0,
                32.0,
                UiPointHighRes::new(f32::from(left) + 64.0 * index as f32, y),
                clip,
                0.0,
            );
        }
    }
    reels::shade(commands, ui, canvas, left, 64 * count);
}

/// Returns the offset of the second choice from the start of the choice row in logical pixels.
///
/// The row holds both choices as one text, and a run of spaces separates them.
fn second_choice_offset(ui: &LifestreamUi, choices: &str) -> f32 {
    let Some(gap) = choices.find("  ") else {
        return 72.0;
    };
    let second = choices.get(gap..).and_then(|rest| {
        rest.find(|character: char| character != ' ')
            .map(|start| gap + start)
    });
    second
        .and_then(|start| choices.get(..start))
        .map_or(72.0, |prefix| ui.label_advance(prefix, &UiArtSet::Low))
}
