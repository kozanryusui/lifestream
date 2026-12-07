//! Checks selected game formats and reports failures separately from skipped files.
//!
//! Parser failures are collected across the scan and produce a failing exit status.
//! Field files and the model formats also pass a lossless roundtrip: their
//! lossless layer must write the stock bytes back.

/// Battle action projection coverage.
#[path = "actions.rs"]
mod actions;
/// Actor instruction corpus inspection.
#[path = "actor.rs"]
mod actor;
/// Battle descriptor and companion inspection.
#[path = "battle.rs"]
mod battle;
/// Battle camera pointer and instruction corpus inspection.
#[path = "camera.rs"]
mod camera;
mod co;
mod credits;
mod direct;
mod lmd;
mod media;
/// Battle motion bank inspection.
#[path = "motion.rs"]
mod motion;
#[path = "report.rs"]
mod report;
mod sound;
mod window;
#[path = "world.rs"]
mod world;

use crate::data::DataPath;

use report::{CheckOutcome, Report};

use anyhow::{bail, Result};
use clap::Args;
use lifestream_formats::battle::{CameraBank, LmdMesh, SpriteTable};
use lifestream_formats::common::compression::decompress_lzss;
use lifestream_formats::fld::FieldFile;
use lifestream_formats::kernel::TextArchive;
use lifestream_formats::*;
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeSet;

/// Selects the installation and format families to inspect.
#[derive(Args)]
pub struct Options {
    /// Output file name statistics
    #[arg(required = false, long = "filenames", action = clap::ArgAction::SetTrue)]
    output_filenames: bool,
    /// Check A files
    #[arg(required = false, long = "a", action = clap::ArgAction::SetTrue)]
    check_a: bool,
    /// Checks that `co.bin` writes its handicap table back.
    #[arg(required = false, long = "co", action = clap::ArgAction::SetTrue)]
    check_co: bool,
    /// Check maplist and field files
    #[arg(required = false, long = "fields", action = clap::ArgAction::SetTrue)]
    check_fields: bool,
    /// Check HRC files
    #[arg(required = false, long = "hrc", action = clap::ArgAction::SetTrue)]
    check_hrc: bool,
    /// Check kernel.bin and kernel2.bin
    #[arg(required = false, long = "kernel", action = clap::ArgAction::SetTrue)]
    check_kernel: bool,
    /// Check P?? files
    #[arg(required = false, long = "p", action = clap::ArgAction::SetTrue)]
    check_p: bool,
    /// Check RSD files
    #[arg(required = false, long = "rsd", action = clap::ArgAction::SetTrue)]
    check_rsd: bool,
    /// Check battle model descriptors and stage companions.
    #[arg(long = "battle-models")]
    check_battle_models: bool,
    /// Check battle motion banks and complete pose decoding.
    #[arg(long = "battle-motions")]
    check_battle_motions: bool,
    /// Checks that direct ENEMYnnn.DAT and STAGEnn.DAT packages write back byte for byte.
    #[arg(long = "battle-direct")]
    check_battle_direct: bool,
    /// Checks common battle shadow and marker geometry.
    #[arg(long = "battle-shadows")]
    check_battle_shadows: bool,
    /// Checks loose battle LMD geometry in binary and text form.
    #[arg(long = "battle-lmd")]
    check_battle_lmd: bool,
    /// Checks battle effect sprite groups and their bounded record counts.
    #[arg(long = "battle-sprites")]
    check_battle_sprites: bool,
    /// Checks battle camera pointers and typed eye/focus instructions.
    #[arg(long = "battle-cameras")]
    check_battle_cameras: bool,
    /// Check scene.bin
    #[arg(required = false, long = "scene", action = clap::ArgAction::SetTrue)]
    check_scene: bool,
    /// Check TEX files
    #[arg(required = false, long = "tex", action = clap::ArgAction::SetTrue)]
    check_tex: bool,
    /// Check TUT files
    #[arg(required = false, long = "tut", action = clap::ArgAction::SetTrue)]
    check_tut: bool,
    /// Check world terrain, events, messages, and auxiliary tables.
    #[arg(long = "world")]
    check_world: bool,
    /// Checks that movie camera files write back byte for byte.
    #[arg(long = "movie-cameras")]
    check_movie_cameras: bool,
    /// Checks that music tracks and movies have the properties their players need.
    #[arg(long = "media")]
    check_media: bool,
    /// Checks that `audio.fmt` and `audio.dat` write back byte for byte.
    #[arg(long = "sounds")]
    check_sounds: bool,
    /// Checks that `window.bin` writes its glyph width table back.
    #[arg(long = "window")]
    check_window: bool,
    /// Checks that the ending credits lines write back byte for byte.
    #[arg(long = "credits")]
    check_credits: bool,
}

/// Associates selection and filename predicates with a parser invocation.
type Checker = (
    bool,
    fn(&str) -> bool,
    fn(&str) -> bool,
    fn(&VFS, &VFSPath) -> CheckOutcome,
);

/// Scans selected formats and returns an error if any selected file fails.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let mut report = Report::default();

    let vfs = data.vfs()?;

    let checks: Vec<Checker> = vec![
        lossless::<A, AnimationFile>(args.check_a),
        (args.check_co, |_| false, co::matches_name, co::check),
        (
            args.check_kernel,
            Kernel1::is_supported_file_extension,
            Kernel1::is_supported_file_name,
            actions::kernel,
        ),
        lossless::<Kernel2, TextArchive>(args.check_kernel),
        checker::<MapList>(args.check_fields),
        lossless::<HRC, SkeletonFile>(args.check_hrc),
        lossless::<P, MeshFile>(args.check_p),
        lossless::<RSD, ResourceFile>(args.check_rsd),
        (
            args.check_scene,
            Scene::is_supported_file_extension,
            Scene::is_supported_file_name,
            actions::scene,
        ),
        (
            args.check_battle_models,
            battle::matches_extension,
            battle::matches_name,
            battle::check,
        ),
        (
            args.check_battle_motions,
            motion::matches_extension,
            motion::matches_name,
            motion::check,
        ),
        (
            args.check_battle_direct,
            |_| false,
            direct::matches_name,
            direct::check,
        ),
        (
            args.check_battle_shadows,
            |_| false,
            |name| matches!(name.to_ascii_lowercase().as_str(), "kage.dat" | "mark.dat"),
            lmd::check,
        ),
        (
            args.check_battle_lmd,
            LmdMesh::is_supported_file_extension,
            LmdMesh::is_supported_file_name,
            lmd::check,
        ),
        lossless::<SpriteTable, SpriteTable>(args.check_battle_sprites),
        (
            args.check_battle_cameras,
            CameraBank::is_supported_file_extension,
            CameraBank::is_supported_file_name,
            camera::check,
        ),
        lossless::<TEX, TextureFile>(args.check_tex),
        lossless::<MovieCamera, MovieCamera>(args.check_movie_cameras),
        (
            args.check_media,
            media::matches_extension,
            |_| false,
            media::check,
        ),
        (
            args.check_sounds,
            |_| false,
            sound::matches_name,
            sound::check,
        ),
        (
            args.check_window,
            |_| false,
            window::matches_name,
            window::check,
        ),
        (
            args.check_credits,
            |_| false,
            credits::matches_name,
            credits::check,
        ),
        checker::<TUT>(args.check_tut),
        (
            args.check_world,
            world::matches_extension,
            world::matches_name,
            world::check,
        ),
    ];

    let check_all = checks.iter().all(|c| !c.0);

    let fields = if check_all || args.check_fields {
        let path = VFSPath::from("ff7/data/field/maplist");
        match vfs.get_parsed::<MapList>(&path) {
            Ok(maplist) => {
                report.record("maplist", path.as_str(), CheckOutcome::Passed);
                maplist.fields
            }
            Err(error) => {
                report.record("maplist", path.as_str(), CheckOutcome::Failed(error));
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    let field_paths: BTreeSet<_> = fields
        .iter()
        .map(|field| format!("ff7/data/field/{field}"))
        .collect();
    let mut paths: Vec<_> = vfs.file_list().collect();
    paths.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    for vfspath in paths {
        if field_paths.contains(vfspath.as_str())
            || ((check_all || args.check_fields) && vfspath.as_str() == "ff7/data/field/maplist")
        {
            continue;
        }
        let ext = vfspath.extension();
        let filename = vfspath.filename();
        let mut outcome = CheckOutcome::Skipped;
        for check in checks.iter() {
            if (check_all | check.0) && (check.1(ext) || check.2(filename)) {
                outcome = check.3(&vfs, vfspath);
                break;
            }
        }
        report.record(ext, vfspath.as_str(), outcome);
    }

    for path in field_paths {
        let field_name = VFSPath::from(path);
        // Maplist includes unused destinations, so absence is reported as skipped.
        let outcome = if vfs.file_exists(&field_name) {
            match load_ok::<FLD>()(&vfs, &field_name) {
                CheckOutcome::Passed => match roundtrip_field(&vfs, &field_name) {
                    Ok(()) => CheckOutcome::Passed,
                    Err(error) => CheckOutcome::Failed(error),
                },
                outcome => outcome,
            }
        } else {
            CheckOutcome::Skipped
        };
        report.record("fld", field_name.as_str(), outcome);
    }

    report.finish(args.output_filenames)
}

/// Writes a lossless file type back to bytes.
trait Lossless: Parsable {
    /// Returns the bytes of the file.
    fn to_bytes(&self) -> Result<Vec<u8>>;

    /// Returns the stock bytes in the form that [`Lossless::to_bytes`] writes.
    fn stock_form(bytes: &[u8]) -> Result<Vec<u8>> {
        Ok(bytes.to_vec())
    }
}

impl Lossless for AnimationFile {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        AnimationFile::to_bytes(self)
    }
}

impl Lossless for TextArchive {
    // The stream compares decoded, because the LZSS encoding is canonical.
    fn to_bytes(&self) -> Result<Vec<u8>> {
        self.to_decoded()
    }

    fn stock_form(bytes: &[u8]) -> Result<Vec<u8>> {
        decompress_lzss(bytes)
    }
}

impl Lossless for SkeletonFile {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(self.to_text().into_bytes())
    }
}

impl Lossless for ResourceFile {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        Ok(self.to_text().into_bytes())
    }
}

impl Lossless for MeshFile {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        MeshFile::to_bytes(self)
    }
}

impl Lossless for SpriteTable {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        SpriteTable::to_bytes(self)
    }
}

impl Lossless for MovieCamera {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        MovieCamera::to_bytes(self)
    }
}

impl Lossless for TextureFile {
    fn to_bytes(&self) -> Result<Vec<u8>> {
        TextureFile::to_bytes(self)
    }
}

/// Registers a consumer parser `T` and the lossless layer `L` of the same format.
///
/// A file passes when the consumer parser reads it and the lossless layer
/// writes it back byte for byte.
fn lossless<T: Parsable, L: Lossless>(enabled: bool) -> Checker {
    (
        enabled,
        T::is_supported_file_extension,
        T::is_supported_file_name,
        |vfs, path| {
            let result = (|| -> Result<()> {
                let file = vfs.get(path)?;
                T::from_bytes(&file)?;
                let written = L::from_bytes(&file)?.to_bytes()?;
                compare(&L::stock_form(&file)?, &written)
            })();
            match result {
                Ok(()) => CheckOutcome::Passed,
                Err(error) => CheckOutcome::Failed(error),
            }
        },
    )
}

/// Fails when the bytes of a lossless writer differ from the stock bytes.
pub(super) fn compare(stock: &[u8], written: &[u8]) -> Result<()> {
    if let Some(offset) = stock.iter().zip(written).position(|(a, b)| a != b) {
        bail!("the lossless writer differs from the stock file at byte {offset}");
    }
    if stock.len() != written.len() {
        bail!(
            "the lossless writer gives {} bytes instead of {}",
            written.len(),
            stock.len()
        );
    }
    Ok(())
}

/// Registers a parser's predicates and failure-reporting invocation.
fn checker<T: Parsable>(enabled: bool) -> Checker {
    (
        enabled,
        T::is_supported_file_extension,
        T::is_supported_file_name,
        load_ok::<T>(),
    )
}

/// Adapts a format parser into a reported check without aborting the scan.
fn load_ok<T: Parsable>() -> fn(&VFS, &VFSPath) -> CheckOutcome {
    |vfs, path| match vfs.get_parsed::<T>(path) {
        Ok(_) => CheckOutcome::Passed,
        Err(error) => CheckOutcome::Failed(error),
    }
}

/// Reads a field file without loss, writes it back, and compares the decompressed bytes.
fn roundtrip_field(vfs: &VFS, path: &VFSPath) -> Result<()> {
    let stock = decompress_lzss(&vfs.get(path)?)?;
    let written = FieldFile::from_decompressed(&stock)?.to_decompressed()?;
    if let Some(offset) = stock.iter().zip(&written).position(|(a, b)| a != b) {
        bail!("written field file differs from the stock file at byte {offset}");
    }
    if stock.len() != written.len() {
        bail!(
            "written field file has {} bytes instead of {}",
            written.len(),
            stock.len()
        );
    }
    Ok(())
}
