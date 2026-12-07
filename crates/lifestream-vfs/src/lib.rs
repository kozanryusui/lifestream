//! Resolves normalized game paths to loose files and LGP archive members.
//!
//! Construction opens every scanned source and validates the archive tables.
//! Member headers are checked when a member is read. Archives override loose files;
//! sorted traversal makes the last source path win within either category.
//!
//! Archives in `minigame` mount below a directory named after the archive,
//! such as `ff7/data/minigame/chocobo/`, because several minigame archives
//! use the same member names.
//!
//! # Languages
//!
//! A [`Layout`] names the sources that exist once per [`Language`]. The VFS
//! indexes them in one of two ways:
//!
//! | Constructor | Localized sources |
//! |---|---|
//! | [`VFS::localized`] | Every installed variant mounts at the language-neutral directory of its source. Lookups resolve the variant of the selected language. |
//! | [`VFS::from_path`], [`VFS::from_data_path`] | Variants mount at their own path. A variant of another language is skipped when it would mount at the same path as the English variant. |
//!
//! Neither constructor indexes the files in [`Layout::ignored`].

#![deny(
    clippy::indexing_slicing,
    reason = "the crate reads with `get`, so an out-of-range index cannot panic"
)]

mod language;
mod layout;
mod root;
mod vfspath;

pub use language::{ByLanguage, Language};
pub use layout::{Layout, LocalizedSource, STEAM};
pub use root::{default_install_roots, resolve_data_root};
pub use vfspath::VFSPath;

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::{Parsable, LGP};
use log::{debug, info, warn};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};
use walkdir::WalkDir;

/// Data directory whose archives mount below their own archive name.
const MINIGAME_DIRECTORY: &str = "minigame";

/// Index of the game files under a data root, from loose files and LGP archives.
///
/// Construction scans the root once; reads then resolve a normalized
/// [`VFSPath`] without rescanning. The index does not change after
/// construction.
pub struct VFS {
    /// Scanned sources, shared with the views of the other languages.
    index: Arc<Index>,
    /// Language whose localized paths lookups resolve.
    pub language: Language,
    /// Languages that have a variant of every localized source, in [`Language::ALL`] order.
    pub installed: Vec<Language>,
}

/// Sources of a scanned data root.
struct Index {
    /// Opened LGP archives that [`VFSFile::Catalog`] entries index.
    lgps: Vec<LGP>,
    /// Source of every language-neutral path.
    files: HashMap<VFSPath, VFSFile>,
    /// Source of every language-neutral path of a localized source, per language.
    ///
    /// Only [`VFS::localized`] fills these maps.
    localized: ByLanguage<HashMap<VFSPath, VFSFile>>,
}

/// Source of an indexed virtual file.
enum VFSFile {
    /// The actual file of the VFS is stored on the file system at the wrapped file location.
    Direct(PathBuf),
    /// The actual file of the VFS is stored in an LGP file catalog.
    /// The wrapped value gives the index in the lgps vector where the LGP is stored.
    Catalog(usize),
}

/// Placement of localized sources during indexing.
enum Mounts {
    /// Variants mount at the language-neutral directory of their source.
    Neutral,
    /// Variants mount at their own path.
    Physical,
}

impl VFS {
    /// Resolves an installation or data root and indexes its game files with English physical paths.
    ///
    /// Localized sources keep their own paths, such as `ff7/data/lang-en/`.
    /// Archives of other languages that share a mount directory with the
    /// English archive, such as `menu_fr.lgp`, are skipped.
    pub fn from_path<P: AsRef<Path>>(path: P) -> Result<VFS> {
        Self::from_data_path(resolve_data_root(path)?)
    }

    /// Indexes an explicit data directory with English physical paths, without installation-layout detection.
    ///
    /// Fails on traversal or archive-opening errors. Archives override loose
    /// files. Lexically later source paths win collisions within each category.
    pub fn from_data_path<P: AsRef<Path> + std::fmt::Debug>(path: P) -> Result<VFS> {
        Self::index(path.as_ref(), &STEAM, Language::En, Mounts::Physical)
    }

    /// Resolves an installation or data root and indexes every installed language of `layout`.
    ///
    /// Localized sources resolve at language-neutral paths, such as
    /// `ff7/data/lang/kernel/kernel2.bin`, to the variant of `preferred`.
    /// Selects the first installed language when `preferred` is not installed.
    /// Fails when no language is installed.
    pub fn localized<P: AsRef<Path>>(path: P, layout: &Layout, preferred: Language) -> Result<VFS> {
        let mut vfs = Self::index(
            &resolve_data_root(path)?,
            layout,
            preferred,
            Mounts::Neutral,
        )?;
        if !vfs.installed.contains(&vfs.language) {
            let Some(first) = vfs.installed.first().cloned() else {
                bail!("the game data holds no complete language");
            };
            warn!(
                "language {:?} is not installed, selecting {first:?}",
                vfs.language
            );
            vfs.language = first;
        }
        Ok(vfs)
    }

    /// Returns a view of the same sources that resolves `language`, or `None` when it is not installed.
    ///
    /// The view does not scan the data root again.
    pub fn with_language(&self, language: &Language) -> Option<VFS> {
        self.installed.contains(language).then(|| VFS {
            index: Arc::clone(&self.index),
            language: *language,
            installed: self.installed.clone(),
        })
    }

    /// Scans `root` and mounts its sources as `mounts` selects.
    fn index(root: &Path, layout: &Layout, language: Language, mounts: Mounts) -> Result<VFS> {
        info!("Loading FF7 file system from {:?}", root);
        let mut files = HashMap::<VFSPath, VFSFile>::with_capacity(34000);
        let mut localized = ByLanguage::<HashMap<VFSPath, VFSFile>>::default();
        // Archives with the languages of their localized source; neutral archives have none.
        let mut archives = Vec::<(LGP, Vec<Language>)>::with_capacity(80);
        // Marks the variants that contain at least one scanned file.
        let mut found: Vec<ByLanguage<bool>> = layout
            .sources
            .iter()
            .map(|_| ByLanguage::default())
            .collect();
        let metadata = fs::metadata(root)
            .with_context(|| format!("failed to inspect VFS root {}", root.display()))?;
        ensure!(
            metadata.is_dir(),
            "VFS root is not a directory: {}",
            root.display()
        );

        for entry in WalkDir::new(root).sort_by_file_name() {
            let entry =
                entry.with_context(|| format!("failed to traverse VFS root {}", root.display()))?;
            let file_path = entry.into_path();

            let metadata = fs::metadata(&file_path)
                .with_context(|| format!("failed to inspect VFS source {}", file_path.display()))?;
            if !metadata.is_file() {
                continue;
            }

            let file_name = match file_path.file_name().and_then(OsStr::to_str) {
                Some(p) => p,
                _ => continue,
            }
            .to_lowercase();

            let relative_path = file_path
                .strip_prefix(root)
                .ok()
                .and_then(Path::parent)
                .and_then(Path::to_str)
                .unwrap_or("")
                .replace('\\', "/")
                .split('/')
                .filter(|s| !s.is_empty())
                .collect::<Vec<&str>>()
                .join("/")
                .to_lowercase();
            let relative_file = match relative_path.is_empty() {
                true => file_name.clone(),
                false => format!("{relative_path}/{file_name}"),
            };

            if layout.ignored.contains(&relative_file.as_str()) {
                continue;
            }

            let ext = file_path
                .extension()
                .and_then(OsStr::to_str)
                .unwrap_or("")
                .to_lowercase();

            let variants = layout.variants(&relative_file);
            for variant in &variants {
                if let Some(marker) = found.get_mut(variant.source) {
                    *marker.get_mut(&variant.language) = true;
                }
            }
            // Resolves the variants to their languages and neutral virtual directory,
            // or skips a file whose physical path collides with the selected variant.
            let target = match (&mounts, variants.first()) {
                (_, None) => None,
                (Mounts::Neutral, Some(first)) => {
                    let Some(source) = layout.sources.get(first.source) else {
                        continue;
                    };
                    let directory = match first.member.rsplit_once('/') {
                        Some((parent, _)) => format!("ff7/data/{}/{parent}", source.mount),
                        None => format!("ff7/data/{}", source.mount),
                    };
                    let languages = variants
                        .iter()
                        .map(|variant| variant.language)
                        .collect::<Vec<Language>>();
                    Some((languages, directory))
                }
                (Mounts::Physical, Some(first)) => {
                    let Some(source) = layout.sources.get(first.source) else {
                        continue;
                    };
                    let selected = physical_mount(source.variants.get(&language));
                    let own = physical_mount(source.variants.get(&first.language));
                    if !variants.iter().any(|variant| variant.language == language)
                        && own == selected
                    {
                        debug!("skipped over file of another language: {}", relative_file);
                        continue;
                    }
                    None
                }
            };

            match ext.as_str() {
                "lgp" => {
                    debug!("adding LGP contents to file system: {:?}", file_path);
                    let mut archive = LGP::from_path(&file_path).with_context(|| {
                        format!("failed to open VFS archive {}", file_path.display())
                    })?;
                    let (languages, root) = match target {
                        Some((languages, directory)) => (languages, directory),
                        None => (
                            Vec::new(),
                            format!("ff7/data/{}", archive_mount(&relative_path, &file_name)),
                        ),
                    };
                    archive.set_virtual_root(root);
                    archives.push((archive, languages));
                }
                _ => {
                    debug!("adding file to file system: {:?}", file_path);
                    match target {
                        Some((languages, directory)) => {
                            for language in &languages {
                                localized.get_mut(language).insert(
                                    VFSPath::from(format!("{directory}/{file_name}")),
                                    VFSFile::Direct(file_path.clone()),
                                );
                            }
                        }
                        None => {
                            files.insert(
                                VFSPath::from(format!("ff7/data/{relative_path}/{file_name}")),
                                VFSFile::Direct(file_path),
                            );
                        }
                    }
                }
            }
        }

        let mut lgps = Vec::<LGP>::with_capacity(archives.len());
        for (i, (lgp, languages)) in archives.into_iter().enumerate() {
            for file in lgp.virtual_file_list() {
                for language in &languages {
                    localized
                        .get_mut(language)
                        .insert(VFSPath::from(file.clone()), VFSFile::Catalog(i));
                }
                if languages.is_empty() {
                    files.insert(VFSPath::from(file), VFSFile::Catalog(i));
                }
            }
            lgps.push(lgp);
        }

        let installed: Vec<Language> = Language::ALL
            .into_iter()
            .filter(|language| found.iter().all(|marker| *marker.get(language)))
            .collect();

        debug!(
            "number of LGP archives: {0}, number of files {1}, installed languages {2:?}",
            lgps.len(),
            files.len(),
            installed
        );

        Ok(VFS {
            index: Arc::new(Index {
                lgps,
                files,
                localized,
            }),
            language,
            installed,
        })
    }

    /// Returns the source of `filename`, preferring the localized paths of the selected language.
    fn entry(&self, filename: &VFSPath) -> Option<&VFSFile> {
        self.index
            .localized
            .get(&self.language)
            .get(filename)
            .or_else(|| self.index.files.get(filename))
    }

    /// Reads the bytes of a virtual path supplied as a string or normalized path.
    ///
    /// Fails when the path is not indexed or its source cannot be read.
    pub fn get(&self, filename: impl Into<VFSPath>) -> Result<Vec<u8>> {
        let filename = filename.into();
        let vfsfile = self.entry(&filename).ok_or(io::Error::new(
            io::ErrorKind::NotFound,
            format!("File not found in virtual file system: {0}", filename),
        ))?;

        debug!("get file: {0}", filename);
        match vfsfile {
            VFSFile::Direct(path) => Ok(fs::read(path)?),
            VFSFile::Catalog(index) => Ok(self
                .index
                .lgps
                .get(*index)
                .ok_or(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!(
                        "LGP index {0} out of bounds while trying to get {1} ",
                        index, filename
                    ),
                ))?
                .get(filename.as_str())?),
        }
    }

    /// Reads and parses a virtual path supplied as a string or normalized path.
    pub fn get_parsed<T: Parsable>(&self, filename: impl Into<VFSPath>) -> Result<T> {
        let filename = filename.into();
        let vfsfile = self.entry(&filename).ok_or(io::Error::new(
            io::ErrorKind::NotFound,
            format!("File not found in virtual file system: {0}", filename),
        ))?;

        debug!("get parsed file: {0}", filename);
        match vfsfile {
            VFSFile::Direct(path) => {
                let file = fs::File::open(path)?;
                let mut reader = io::BufReader::new(file);
                Ok(T::from_reader(&mut reader)?)
            }
            VFSFile::Catalog(index) => {
                let lgp = self.index.lgps.get(*index).ok_or(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!(
                        "LGP index {0} out of bounds while trying to get {1} ",
                        index, filename
                    ),
                ))?;
                let mut reader = io::BufReader::new(lgp.open(filename.as_str())?);
                Ok(T::from_reader(&mut reader)?)
            }
        }
    }

    /// Borrows indexed paths in unspecified order without allocating a list.
    ///
    /// The list holds the language-neutral paths and the localized paths of the selected language.
    pub fn file_list(&self) -> impl Iterator<Item = &VFSPath> {
        self.index
            .files
            .keys()
            .chain(self.index.localized.get(&self.language).keys())
    }

    /// Returns the path of the LGP archive that holds a virtual path, or
    /// `None` for loose files and paths that are not indexed.
    pub fn archive_of(&self, filename: impl Into<VFSPath>) -> Option<&Path> {
        match self.entry(&filename.into())? {
            VFSFile::Catalog(index) => self.index.lgps.get(*index)?.source_path(),
            VFSFile::Direct(_) => None,
        }
    }

    /// Returns whether a virtual path supplied as a string or normalized path is indexed.
    pub fn file_exists(&self, filename: impl Into<VFSPath>) -> bool {
        self.entry(&filename.into()).is_some()
    }
}

/// Returns the directory below `ff7/data/` where an archive mounts at its own path.
///
/// Archives in [`MINIGAME_DIRECTORY`] mount below their file stem. Other
/// archives mount in their parent directory.
fn archive_mount(relative_path: &str, file_name: &str) -> String {
    match relative_path == MINIGAME_DIRECTORY {
        true => format!(
            "{relative_path}/{}",
            file_name.strip_suffix(".lgp").unwrap_or(file_name)
        ),
        false => relative_path.to_string(),
    }
}

/// Returns the virtual location of a layout variant at its own path.
///
/// Directory variants keep their directory. Archive variants use
/// [`archive_mount`]. Loose file variants keep their file path.
fn physical_mount(variant: &str) -> String {
    if let Some(directory) = variant.strip_suffix('/') {
        return directory.to_string();
    }
    let (parent, file_name) = variant.rsplit_once('/').unwrap_or(("", variant));
    match file_name.ends_with(".lgp") {
        true => archive_mount(parent, file_name),
        false => variant.to_string(),
    }
}
