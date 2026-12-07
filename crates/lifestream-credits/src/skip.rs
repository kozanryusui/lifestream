//! Asks to skip the ending credits when Cancel is pressed.
//!
//! While [`CreditsSkip`] allows it, Cancel during the credits opens a window
//! "Skip the credits?" with Yes and No on the overlay UI plane. Yes ends the
//! credits at once as their last movie would; No and Cancel close the window.

use crate::sequence::{finish, CreditsRun, Phase};
use crate::{CreditsEnd, CreditsFinished};

use bevy::app::AppExit;
use bevy::prelude::*;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_app::scene::SceneRequest;
use lifestream_ui::resources::FontColor;
use lifestream_ui::window::UiWindowId;
use lifestream_ui::{LifestreamUi, UiPointLowRes, UiRectLowRes, WindowMode};

/// Window of the question in low-resolution pixels, centered in the 320 by 240 frame.
const WINDOW: (f32, f32, f32, f32) = (92.0, 90.0, 136.0, 60.0);

/// Decides whether Cancel can skip the ending credits.
///
/// Plugins set it, for example for randomizer games; vanilla keeps it off,
/// as the original offers no skip.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CreditsSkip {
    /// Whether Cancel opens the skip question.
    pub allowed: bool,
}

/// Holds the open skip question.
#[derive(Resource)]
pub(crate) struct SkipQuestion {
    /// Root of the window.
    root: Entity,
    /// Whether the hand points at Yes.
    yes: bool,
}

/// Spawns the question window with the hand at the choice.
fn spawn_question(commands: &mut Commands, ui: &mut LifestreamUi, yes: bool) -> Entity {
    let (x, y, width, height) = WINDOW;
    let screen = ui.spawn_screen(commands, ());
    let surface = ui
        .spawn_screen_window(
            commands,
            &screen,
            UiWindowId::Notification,
            UiRectLowRes::new(x, y, width, height),
            WindowMode::Normal,
            (),
        )
        .surface;
    for (text, line) in [("Skip the credits?", 0.0), ("Yes", 1.0), ("No", 2.0)] {
        // The hand spans x 6 to 30 at scale 1.5, so the choices start right of it.
        let indent = if line > 0.0 { 36.0 } else { 8.0 };
        ui.label(
            commands,
            &surface,
            text,
            FontColor::White,
            UiPointLowRes::new(indent, 6.0 + 16.0 * line),
            1.0,
            1.0,
        );
    }
    ui.hand_cursor(
        commands,
        &surface,
        (),
        UiPointLowRes::new(6.0, if yes { 24.0 } else { 40.0 }),
        1.5,
    );
    screen.root
}

/// Opens, moves and answers the skip question.
///
/// Runs in [`Update`] while the credits run, before their sequence advances.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ask(
    mut commands: Commands,
    mut ui: LifestreamUi,
    input: Res<PlayerInput>,
    skip: Res<CreditsSkip>,
    question: Option<ResMut<SkipQuestion>>,
    run: Option<ResMut<CreditsRun>>,
    end: Res<CreditsEnd>,
    (mut scenes, mut exits, mut finished): (
        MessageWriter<SceneRequest>,
        MessageWriter<AppExit>,
        MessageWriter<CreditsFinished>,
    ),
) {
    let Some(mut run) = run else {
        return;
    };
    if matches!(run.phase, Phase::Done) {
        return;
    }
    let Some(mut question) = question else {
        if skip.allowed && input.was_pressed(InputButton::Cancel) {
            let root = spawn_question(&mut commands, &mut ui, false);
            commands.insert_resource(SkipQuestion { root, yes: false });
        }
        return;
    };
    let close = |commands: &mut Commands, root: Entity| {
        commands.entity(root).despawn();
        commands.remove_resource::<SkipQuestion>();
    };
    if input.was_pressed(InputButton::Cancel) {
        close(&mut commands, question.root);
    } else if input.was_pressed(InputButton::Ok) {
        close(&mut commands, question.root);
        if question.yes {
            run.phase = Phase::Done;
            finish(&end, &mut scenes, &mut exits, &mut finished);
        }
    } else if input.was_pressed(InputButton::Up) || input.was_pressed(InputButton::Down) {
        question.yes = !question.yes;
        commands.entity(question.root).despawn();
        question.root = spawn_question(&mut commands, &mut ui, question.yes);
    }
}

/// Removes an open question when the credits end.
pub(crate) fn clear(mut commands: Commands, question: Option<Res<SkipQuestion>>) {
    if let Some(question) = question {
        commands.entity(question.root).despawn();
        commands.remove_resource::<SkipQuestion>();
    }
}
