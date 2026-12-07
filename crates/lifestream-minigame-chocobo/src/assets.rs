//! Loads the chocobo race course, models, animations and textures.
//!
//! The scene loads everything from `ff7/data/minigame/chocobo` when it
//! starts and drops it when it ends. Course geometry stays in course units
//! on Y-up axes, which match Bevy world axes; model meshes stay in Bevy
//! mesh-local axes, native `(x, -y, -z)`.

use crate::data::{
    CLASS_TEXTURES, CLASS_Z_TEXTURES, KAO_TEXTURES, LONG_INSTANCES, LONG_SPRITE_TEXTURES,
    SHORT_INSTANCES, SHORT_SPRITE_TEXTURES,
};
use crate::tables::ModelInstance;
use lifestream_render::model::{
    archive::{ArchiveLoader, ArchiveStores, SkeletonModel},
    texture::{blend, image_from_tex_colors, image_from_tex_palette},
    ModelLightingMode, ModelMaterial,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{
    common::image::Color,
    minigame::chocobo::{ChocoboCourse, ChocoboCourseId, ChocoboData},
    MaterialBlendMode, TEX,
};
use lifestream_state::ChocoboRaceSetup;
use lifestream_vfs::VFS;
use std::{collections::BTreeMap, sync::Arc};

/// Archive directory of the chocobo members.
const DIRECTORY: &str = "ff7/data/minigame/chocobo";

/// Course data member.
const COURSE_MEMBER: &str = "chocobo.wat";

/// Returns the animation target namespace of a skeleton member.
pub(crate) fn namespace(skeleton: &str) -> String {
    format!("chocobo/{skeleton}")
}

/// Members of the automatic and manual control indicators.
const CONTROL_MODE_MEMBERS: [&str; 2] = ["bz.tex", "ca.tex"];

/// Palette index of the control indicator background.
///
/// The English files hold a transparent color here. The translated files hold
/// an opaque near-black color, `(17, 17, 17)` or `(1, 1, 1)`, so the loader
/// makes the index transparent in every language.
const CONTROL_MODE_BACKGROUND: usize = 14;

/// Texture rows that hold the control indicator graphic; solid white rows follow in every language.
const CONTROL_MODE_ROWS: usize = 112;

/// Sprite textures of the long course that draw additively.
const LONG_ADDITIVE_SPRITES: [usize; 3] = [3, 6, 0x21];
/// Sprite texture of the short course that draws additively.
const SHORT_ADDITIVE_SPRITE: usize = 0;

/// Number of screen streams; see [`crate::view::screen`].
const SCREEN_STREAMS: usize = 27;

/// Holds the images and the blending of a screen stream.
pub(crate) struct ScreenStream {
    /// Images by texture palette; empty for untextured or absent streams.
    pub images: Vec<Handle<Image>>,
    /// Whether the stream blends with the vertex alpha.
    pub translucent: bool,
}

/// Holds the loaded chocobo race assets.
#[derive(Resource)]
pub(crate) struct ChocoboAssets {
    /// Course of the race.
    pub course: ChocoboCourse,
    /// Animated models by instance index; `None` for instances whose
    /// members do not load.
    pub instances: Vec<Option<Arc<SkeletonModel>>>,
    /// Skeleton member by instance index; it names the animation targets.
    pub skeletons: Vec<&'static str>,
    /// Whether an instance draws additively, by instance index.
    pub additive: Vec<bool>,
    /// Sprite materials by sprite texture index.
    pub sprite_materials: Vec<Handle<ModelMaterial>>,
    /// Material of the opaque course polygons.
    pub opaque: Handle<ModelMaterial>,
    /// Material of the semi-transparent course polygons; it adds the full
    /// vertex color.
    pub translucent: Handle<ModelMaterial>,
    /// Screen streams of the HUD, the ticket screen and the result screen.
    pub screen: Vec<ScreenStream>,
}

impl ChocoboAssets {
    /// Loads the assets of a race: the course, the models and the screen
    /// textures of the race class.
    pub(crate) fn load(
        vfs: &VFS,
        setup: &ChocoboRaceSetup,
        stores: &mut ArchiveStores<'_>,
    ) -> Result<Self> {
        let course = &setup.course;
        let mut loader = ArchiveLoader::new(vfs, DIRECTORY);
        let data = ChocoboData::parse(&loader.bytes(COURSE_MEMBER)?)?;
        let (instances, sprite_names, additive_sprite): (
            &[ModelInstance],
            &[&str],
            fn(usize) -> bool,
        ) = match course {
            ChocoboCourseId::Long => (&LONG_INSTANCES, &LONG_SPRITE_TEXTURES, |index| {
                LONG_ADDITIVE_SPRITES.contains(&index)
            }),
            ChocoboCourseId::Short => (&SHORT_INSTANCES, &SHORT_SPRITE_TEXTURES, |index| {
                index == SHORT_ADDITIVE_SPRITE
            }),
        };
        let mut cache: BTreeMap<&str, Arc<SkeletonModel>> = BTreeMap::new();
        let mut models = Vec::with_capacity(instances.len());
        for instance in instances {
            if let Some(model) = cache.get(instance.skeleton) {
                models.push(Some(model.clone()));
                continue;
            }
            let model = loader
                .skeleton(
                    instance.skeleton,
                    instance.animations,
                    &namespace(instance.skeleton),
                    stores,
                )
                .with_context(|| format!("chocobo model {}", instance.skeleton))?;
            let model = Arc::new(model);
            cache.insert(instance.skeleton, model.clone());
            models.push(Some(model));
        }
        let mut sprite_materials = Vec::with_capacity(sprite_names.len());
        for (index, name) in sprite_names.iter().enumerate() {
            let image = loader.texture(name, &mut stores.images)?;
            // Additive sprites add their full texture color.
            let (alpha_mode, alpha, bias) = if additive_sprite(index) {
                (AlphaMode::Add, 1.0, 0.0)
            } else {
                blend(&MaterialBlendMode::Disabled).unwrap_or((AlphaMode::Opaque, 1.0, 0.0))
            };
            let mut material = ModelMaterial::new(alpha_mode, alpha, bias, Some(image));
            material.set_lighting_mode(ModelLightingMode::Unlit);
            sprite_materials.push(stores.materials.add(material));
        }
        let mut opaque = ModelMaterial::new(AlphaMode::Opaque, 1.0, 0.0, None);
        opaque.set_lighting_mode(ModelLightingMode::Unlit);
        // Semi-transparent course polygons add their full vertex color.
        let mut translucent = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, None);
        translucent.set_lighting_mode(ModelLightingMode::Unlit);
        let screen = load_screen(&loader, setup, &mut stores.images)?;
        Ok(Self {
            screen,
            course: data.course(course).clone(),
            instances: models,
            additive: instances.iter().map(|instance| instance.additive).collect(),
            skeletons: instances.iter().map(|instance| instance.skeleton).collect(),
            sprite_materials,
            opaque: stores.materials.add(opaque),
            translucent: stores.materials.add(translucent),
        })
    }

    /// Returns the frame count of an instance's animation.
    pub(crate) fn clip_frames(&self, instance: usize, clip: usize) -> i32 {
        self.instances
            .get(instance)
            .and_then(Option::as_ref)
            .and_then(|model| model.frames.get(clip))
            .map(|frames| *frames as i32)
            .unwrap_or(0)
    }

    /// Returns the frame count of an instance's first animation.
    pub(crate) fn object_frames(&self, instance: usize) -> i32 {
        self.instances
            .get(instance)
            .and_then(Option::as_ref)
            .and_then(|model| model.frames.first())
            .map(|frames| *frames as i32)
            .unwrap_or(0)
    }
}

/// Loads the screen streams of a race.
///
/// Classes B and A blend the class textures `2` and `3` and add stream `26`
/// with an opaque class texture `3`. The control indicators and the stamina
/// gauge exist only when the player rides.
fn load_screen(
    loader: &ArchiveLoader<'_>,
    setup: &ChocoboRaceSetup,
    images: &mut Assets<Image>,
) -> Result<Vec<ScreenStream>> {
    let blended_class = setup.class.blends_class_streams();
    let class_textures = &CLASS_TEXTURES[setup.class.index()];
    let mut streams: Vec<ScreenStream> = Vec::with_capacity(SCREEN_STREAMS);
    let mut add = |member: Option<&str>, translucent: bool| -> Result<()> {
        let images = match member {
            Some(member) => palette_images(loader, member, images)?,
            None => Vec::new(),
        };
        streams.push(ScreenStream {
            images,
            translucent,
        });
        Ok(())
    };
    for (index, member) in class_textures.iter().enumerate() {
        add(Some(member), blended_class && (index == 2 || index == 3))?;
    }
    for member in &CLASS_Z_TEXTURES {
        add(Some(member), false)?;
    }
    for member in &KAO_TEXTURES[..4] {
        add(Some(member), false)?;
    }
    // Stream 18 stays empty; stream 19 holds the minimap of the course.
    add(None, false)?;
    let minimap = match setup.course {
        ChocoboCourseId::Long => KAO_TEXTURES[5],
        ChocoboCourseId::Short => KAO_TEXTURES[6],
    };
    add(Some(minimap), true)?;
    for member in &KAO_TEXTURES[7..] {
        add(setup.player_rides.then_some(*member), false)?;
    }
    add(None, false)?;
    add(None, true)?;
    add(blended_class.then_some(class_textures[3]), false)?;
    Ok(streams)
}

/// Loads a texture member with an image per palette.
fn palette_images(
    loader: &ArchiveLoader<'_>,
    member: &str,
    images: &mut Assets<Image>,
) -> Result<Vec<Handle<Image>>> {
    let tex: TEX = loader.parsed(member)?;
    if CONTROL_MODE_MEMBERS.contains(&member) {
        let mut colors = tex
            .palette(0)
            .with_context(|| format!("screen texture {member} has no palette"))?
            .to_vec();
        if let Some(background) = colors.get_mut(CONTROL_MODE_BACKGROUND) {
            *background = Color {
                b: 0,
                g: 0,
                r: 0,
                a: 0,
            };
        }
        let mut image = image_from_tex_colors(&tex, &colors)
            .with_context(|| format!("screen texture {member}"))?;
        // The sprite samples 0.88 of the height, 112.64 rows, so linear
        // filtering reaches the first white row below the graphic.
        let start = tex.width * CONTROL_MODE_ROWS * 4;
        if let Some(rows) = image.data.as_mut().and_then(|data| data.get_mut(start..)) {
            rows.fill(0);
        }
        return Ok(vec![images.add(image)]);
    }
    let palettes = tex.palettes().len().max(1);
    (0..palettes)
        .map(|palette| {
            let image = image_from_tex_palette(&tex, palette)
                .with_context(|| format!("screen texture {member}"))?;
            Ok(images.add(image))
        })
        .collect()
}
