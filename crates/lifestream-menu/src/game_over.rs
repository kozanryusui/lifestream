//! Shows the game over screen and returns to the title.
//!
//! The screen opens when [`Scene::GameOver`] becomes active. It sets the music
//! volume to full, so the game over music of a battle defeat keeps playing, and
//! draws the six game over image tiles in the 320 by 240 frame over black.
//! The image fades in over five fixed updates; any button press fades it out
//! over five updates, fades the music out over one second and requests
//! [`Scene::Title`].

use crate::host::MenuAbort;
use lifestream_app::player_input::{FixedPlayerInput, InputButton};
use lifestream_app::scene::{Scene, SceneCamera, SceneRequest};
use lifestream_app::vfs::VFS;
use lifestream_media::audio::AudioCommandMessage;
use lifestream_render::layer::UiPlane;
use lifestream_render::model::texture::image_from_tex_palette;
use lifestream_ui::camera::{frame_camera, UI_HEIGHT, UI_WIDTH};

use bevy::camera::visibility::RenderLayers;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use lifestream_formats::TEX;
use log::{info, warn};
use std::time::Duration;

/// Frame pixels per source pixel; the tile layout uses the 640 by 480 source screen.
const FRAME_SCALE: f32 = 0.5;

/// Music volume the screen sets when it opens, in sound-driver units `0..=0x7f`.
const FULL_MUSIC_VOLUME: u16 = 0x7f;

/// Music fade when the screen closes: `0x3c` sound-driver ticks at 60 Hz.
const MUSIC_FADE_OUT: Duration = Duration::from_secs(1);

/// Overlay alpha change per fixed update; `0x33 * 5 = 0xff` gives five-update fades.
const FADE_STEP: u16 = 0x33;

/// Image tiles as texture path, top-left position and size in source pixels.
///
/// Source pixels span the 640 by 480 screen with Y down; [`FRAME_SCALE`]
/// converts them to frame pixels. The image spans `576x432` source pixels at
/// `(32, 24)`: columns of 256, 256 and 64 pixels, rows of 256 and 176 pixels.
const TILES: [(&str, Vec2, Vec2); 6] = [
    (
        "ff7/data/cd/e_over_a.tex",
        Vec2::new(32.0, 24.0),
        Vec2::new(256.0, 256.0),
    ),
    (
        "ff7/data/cd/e_over_b.tex",
        Vec2::new(288.0, 24.0),
        Vec2::new(256.0, 256.0),
    ),
    (
        "ff7/data/cd/e_over_c.tex",
        Vec2::new(544.0, 24.0),
        Vec2::new(64.0, 256.0),
    ),
    (
        "ff7/data/cd/e_over_d.tex",
        Vec2::new(32.0, 280.0),
        Vec2::new(256.0, 176.0),
    ),
    (
        "ff7/data/cd/e_over_e.tex",
        Vec2::new(288.0, 280.0),
        Vec2::new(256.0, 176.0),
    ),
    (
        "ff7/data/cd/e_over_f.tex",
        Vec2::new(544.0, 280.0),
        Vec2::new(64.0, 176.0),
    ),
];

/// Holds the fade state while the game over screen owns the frame.
#[derive(Resource)]
struct GameOverScreen {
    /// Black overlay alpha for the fade-in, from 255 down to zero.
    fade_in: u16,
    /// Black overlay alpha for the fade-out; absence waits for a button press.
    fade_out: Option<u16>,
}

/// Marks entities of the game over screen; they despawn when the scene ends.
#[derive(Component)]
#[require(DespawnOnExit<Scene> = DespawnOnExit(Scene::GameOver))]
struct GameOverEntity;

/// Marks the black overlay sprite whose alpha carries both fades.
#[derive(Component)]
struct GameOverOverlay;

/// Registers the game over screen on [`Scene::GameOver`] and its fixed fades.
pub(crate) fn configure(app: &mut App) {
    app.add_systems(OnEnter(Scene::GameOver), open).add_systems(
        FixedUpdate,
        advance.run_if(resource_exists::<GameOverScreen>),
    );
}

/// Spawns the game over screen when [`Scene::GameOver`] becomes active.
///
/// Closes open menus and sets the music volume to full; the scene director has
/// released the field and the world map.
fn open(
    mut commands: Commands,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
    mut menus: MessageWriter<MenuAbort>,
    mut audio: MessageWriter<AudioCommandMessage>,
) {
    info!("Showing game over screen");
    menus.write(MenuAbort);
    audio.write(AudioCommandMessage::SetMusicVolume {
        value: FULL_MUSIC_VOLUME,
    });
    let layer = RenderLayers::layer(UiPlane::GameOver.id());
    commands.spawn((
        GameOverEntity,
        frame_camera(UiPlane::GameOver),
        SceneCamera {
            scene: Scene::GameOver,
            ready: true,
        },
    ));
    for (path, position, size) in TILES {
        let image = match vfs
            .get_parsed::<TEX>(path)
            .and_then(|tex| Ok((tex.height as f32, image_from_tex_palette(&tex, 0)?)))
        {
            Ok(image) => image,
            Err(error) => {
                warn!("Game over tile {path} is unavailable: {error:#}");
                continue;
            }
        };
        let (texture_height, mut image) = image;
        // The default sampler clamps at the edges, so tiles do not bleed into their neighbors.
        image.sampler = ImageSampler::Default;
        // Tiles span the full texture width; the bottom row shows the top
        // 176 / 256 = 0.6875 of the texture height. Rows below are white in the
        // bottom textures. The image keeps only the shown rows, so multisampled
        // edge pixels clamp to the last shown row and never sample white.
        let rows = (texture_height * size.y / 256.0) as u32;
        if rows < image.height() {
            let row_bytes = image.width() as usize * 4;
            if let Some(data) = image.data.as_mut() {
                data.truncate(rows as usize * row_bytes);
            }
            image.texture_descriptor.size.height = rows;
        }
        let (position, size) = (position * FRAME_SCALE, size * FRAME_SCALE);
        commands.spawn((
            GameOverEntity,
            Sprite {
                image: images.add(image),
                custom_size: Some(size),
                ..default()
            },
            // Tile positions use a top-left origin with Y down; the frame camera
            // places frame row 0 at the bottom with Y up.
            Transform::from_xyz(
                position.x + size.x / 2.0,
                UI_HEIGHT - position.y - size.y / 2.0,
                0.0,
            ),
            layer.clone(),
        ));
    }
    commands.spawn((
        GameOverEntity,
        GameOverOverlay,
        Sprite::from_color(Color::BLACK, Vec2::new(UI_WIDTH, UI_HEIGHT)),
        Transform::from_xyz(UI_WIDTH / 2.0, UI_HEIGHT / 2.0, 1.0),
        layer,
    ));
    commands.insert_resource(GameOverScreen {
        fade_in: 0xff,
        fade_out: None,
    });
}

/// Advances both fades, starts the fade-out on any button, and fades the music
/// out and opens the title when the fade-out ends.
fn advance(
    mut commands: Commands,
    mut screen: ResMut<GameOverScreen>,
    input: Res<FixedPlayerInput>,
    mut overlays: Query<&mut Sprite, With<GameOverOverlay>>,
    mut scenes: MessageWriter<SceneRequest>,
    mut audio: MessageWriter<AudioCommandMessage>,
) {
    let pressed = [
        InputButton::Up,
        InputButton::Down,
        InputButton::Left,
        InputButton::Right,
        InputButton::PagePrevious,
        InputButton::PageNext,
        InputButton::Ok,
        InputButton::Cancel,
        InputButton::Menu,
        InputButton::Switch,
        InputButton::Start,
        InputButton::Camera,
        InputButton::Target,
        InputButton::Assist,
    ]
    .into_iter()
    .any(|button| input.was_pressed(button));
    if pressed && screen.fade_out.is_none() {
        screen.fade_out = Some(0);
    }
    // The fade-in stops once the overlay alpha falls below 0x34.
    screen.fade_in = if screen.fade_in < 0x34 + FADE_STEP {
        0
    } else {
        screen.fade_in - FADE_STEP
    };
    if let Some(fade_out) = screen.fade_out.as_mut() {
        *fade_out += FADE_STEP;
        if *fade_out > 0xff {
            commands.remove_resource::<GameOverScreen>();
            audio.write(AudioCommandMessage::TransitionMusicVolume {
                duration: MUSIC_FADE_OUT,
                target: 0,
            });
            scenes.write(SceneRequest::Goto(Scene::Title));
            return;
        }
    }
    let alpha = screen.fade_in.max(screen.fade_out.unwrap_or(0));
    for mut sprite in &mut overlays {
        sprite.color = Color::BLACK.with_alpha(f32::from(alpha) / 255.0);
    }
}
