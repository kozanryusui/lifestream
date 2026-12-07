//! Turns battle defeats and field game over requests into the game over scene.
//!
//! Battle return writes [`GameOverRequest`]; field scripts write
//! [`FieldGameOverRequest`]. Both become [`SceneRequest::Goto`] for
//! [`Scene::GameOver`] after the battle return pops the battle scene, so the
//! director applies the pop first. Entering the screen stops every sound effect channel; the menu
//! crate draws the screen.

use lifestream_battle::BattleLifecycleSystems;
use lifestream_field::encounter::FieldGameOverRequest;
use lifestream_media::audio::StopSound;

use bevy::prelude::*;
use lifestream_app::scene::{Scene, SceneDirectorSystems, SceneRequest};
use lifestream_types::SoundChannel;

/// Requests the game over screen in place of the current scene.
///
/// Battle return produces it in [`Last`]; [`request`] consumes it in the same schedule.
#[derive(Message, Debug)]
pub(crate) struct GameOverRequest;

/// Registers the request message, the forwarding in [`Last`] and the sound stop on entry.
pub(super) fn configure(app: &mut App) {
    app.add_message::<GameOverRequest>()
        .add_systems(
            Last,
            request
                .after(BattleLifecycleSystems::Finish)
                .before(SceneDirectorSystems),
        )
        .add_systems(OnEnter(Scene::GameOver), stop_sound_effects);
}

/// Stops every sound effect channel when the game over screen opens.
///
/// The field bank is active again after a lost battle, so its paused loops
/// stop here instead of resuming on the game over screen.
fn stop_sound_effects(mut stops: MessageWriter<StopSound>) {
    for channel in SoundChannel::sound_effect_channels() {
        stops.write(StopSound { channel });
    }
}

/// Requests [`Scene::GameOver`] once for battle and field game over requests of this frame.
fn request(
    mut battles: MessageReader<GameOverRequest>,
    mut fields: MessageReader<FieldGameOverRequest>,
    mut scenes: MessageWriter<SceneRequest>,
) {
    if battles.read().count() + fields.read().count() > 0 {
        scenes.write(SceneRequest::Goto(Scene::GameOver));
    }
}
