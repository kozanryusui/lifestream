//! Loads the gun-fire meshes and the ground glow for actor attachment particles.
//!
//! Preparation loads the `MAGIC/MGUN` meshes `JO_FIR` (muzzle flash) and `JO_TAM`
//! (shell casing) and builds the `SEFFECT1` ground glow quad before battle
//! acceptance. Registration stores [`GunfireAssets`] on the scene root; the
//! attachment particle workers borrow its handles until scene teardown.

use crate::{
    catalog::BATTLE_SCALE,
    effect::asset::{
        blend::{EffectBlend, MeshBlend},
        mesh::{self, MeshAssets, MeshMaterialPolicy},
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    texture::image_from_tex_palette, ModelDepth, ModelLightingMode, ModelMaterial,
};

use anyhow::{ensure, Result};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use lifestream_formats::TEX;
use log::error;
use std::mem;

/// Holds the gun-fire assets until scene registration consumes them.
pub(crate) struct PreparedGunfire {
    /// Preparation-owned `JO_FIR` muzzle flash geometry; registration takes it.
    flash: Option<MeshAssets>,
    /// Preparation-owned `JO_TAM` shell casing geometry; registration takes it.
    shell: Option<MeshAssets>,
    /// `SEFFECT1` atlas decoded with palette row 3 for the ground glow.
    glow_texture: Image,
    /// Ground glow square in Bevy local battle units, 2 native units above the ground.
    glow: Mesh,
}

/// Retains the gun-fire meshes and materials throughout a battle scene.
///
/// [`register`] stores the handles on the scene root. Attachment particle workers
/// borrow them until the scene retires.
#[derive(Component)]
pub(crate) struct GunfireAssets {
    /// Additive `JO_FIR` muzzle flash groups in descriptor order.
    pub flash: Vec<(Handle<Mesh>, Handle<ModelMaterial>)>,
    /// Additive `JO_TAM` shell casing groups in descriptor order.
    pub shell: Vec<(Handle<Mesh>, Handle<ModelMaterial>)>,
    /// Ground glow square geometry.
    pub glow_mesh: Handle<Mesh>,
    /// Additive, unlit `SEFFECT1` material for the ground glow.
    pub glow_material: Handle<ModelMaterial>,
}

/// Loads the gun-fire meshes and the ground glow before scene acceptance.
///
/// Both descriptors use the native geometry multiplier `25` and additive blending.
/// `JO_TAM.P` sits in the battle root, apart from its descriptor.
pub(crate) fn prepare(vfs: &VFS) -> Result<PreparedGunfire> {
    let policy = || MeshMaterialPolicy {
        blend: MeshBlend::Fixed(EffectBlend::Additive),
        depth: ModelDepth::Automatic,
        palette: 0,
        cull: false,
    };
    let flash = mesh::load(
        vfs,
        "ff7/data/battle/magic/mgun/jo_fir.rsd",
        "ff7/data/battle/magic/mgun",
        "ff7/data/battle/magic/mgun",
        25.0,
        None,
        policy(),
    )?;
    let shell = mesh::load(
        vfs,
        "ff7/data/battle/magic/mgun/jo_tam.rsd",
        "ff7/data/battle",
        "ff7/data/battle",
        25.0,
        None,
        policy(),
    )?;
    let atlas: TEX = vfs.get_parsed("ff7/data/battle/seffect1.tex")?;
    ensure!(
        atlas.width >= 64 && atlas.height >= 256,
        "ground glow exceeds its atlas"
    );
    // CLUT word 0x78c7 >> 6 = 483 selects palette row 3 above the atlas origin 480.
    let palette = usize::try_from((0x78c7u32 >> 6).saturating_sub(atlas.palette_origin_y))?;
    let glow_texture = image_from_tex_palette(&atlas, palette)?;
    // Native corners (+-1000, -2, +-1000) map through (x, -y, -z) to Bevy battle units.
    let corner = |x: f32, z: f32| [x * BATTLE_SCALE, 2.0 * BATTLE_SCALE, -z * BATTLE_SCALE];
    let positions = [
        corner(-1000.0, -1000.0),
        corner(1000.0, -1000.0),
        corner(-1000.0, 1000.0),
        corner(1000.0, 1000.0),
    ];
    // Texel rectangle (0,192)-(63,255), sampled at texel centers.
    let u = |x: f32| (x + 0.5) / atlas.width as f32;
    let v = |y: f32| (y + 0.5) / atlas.height as f32;
    let uvs = [
        [u(0.0), v(192.0)],
        [u(63.0), v(192.0)],
        [u(0.0), v(255.0)],
        [u(63.0), v(255.0)],
    ];
    let order = [0, 1, 2, 1, 3, 2];
    let mut glow = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
    glow.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        order
            .iter()
            .map(|index| positions[*index])
            .collect::<Vec<_>>(),
    );
    glow.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        order.iter().map(|index| uvs[*index]).collect::<Vec<_>>(),
    );
    glow.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 6]);
    glow.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; 6]);
    Ok(PreparedGunfire {
        flash: Some(flash),
        shell: Some(shell),
        glow_texture,
        glow,
    })
}

/// Registers the gun-fire assets on the scene root during scene construction in [`Last`].
pub(crate) fn register(
    In((root, mut prepared)): In<(Entity, PreparedGunfire)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    let (Some(flash), Some(shell)) = (prepared.flash.take(), prepared.shell.take()) else {
        error!("Battle gun-fire registration aborted: meshes are absent");
        return;
    };
    let mut parts = |assets: MeshAssets| -> Vec<_> {
        assets
            .register(&mut meshes, &mut images)
            .iter()
            .map(|part| (part.mesh.clone(), materials.add(part.material.clone())))
            .collect()
    };
    let flash = parts(flash);
    let shell = parts(shell);
    let texture = images.add(mem::take(&mut prepared.glow_texture));
    // The request adds source and destination; the doubled RGB 0x80 is white.
    let mut glow_material = ModelMaterial::new(AlphaMode::Add, 1.0, 0.0, Some(texture));
    glow_material.set_lighting_mode(ModelLightingMode::Unlit);
    commands.entity(root).insert(GunfireAssets {
        flash,
        shell,
        glow_mesh: meshes.add(prepared.glow.clone()),
        glow_material: materials.add(glow_material),
    });
}
