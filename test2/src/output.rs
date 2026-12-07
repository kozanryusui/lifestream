//! Collects the native files that a compilation produces.
//!
//! The compilers hand each native file to an [`Output`]. With a folder, the
//! output writes the file there, laid out like the game data; without one,
//! as in `test2 check`, it only records the file. The record of every file
//! feeds the build report.
//!
//! A path below a folder that ends in `.lgp`, such as `field/flevel.lgp/md1stin`
//! or `battle/magic.lgp/magic/fire.p`, names an archive member. The output keeps members in memory; [`pack`]
//! writes each archive after all languages have run. Members that no
//! compiler produced come from the stock archive and are listed in the
//! report. The compilers also record the highest use of each native
//! capacity for the report.

use anyhow::{Context, Result};
use lifestream_formats::LGP;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Describes a native file of a compilation.
#[derive(Clone, Debug)]
pub struct NativeFile {
    /// Path relative to the output folder, as in the game data.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: usize,
}

/// Members of the archives of a compilation: archive path to member name to bytes.
pub type Archives = BTreeMap<PathBuf, BTreeMap<String, Vec<u8>>>;

/// Receives the native files of a compilation.
pub struct Output {
    /// Folder that receives the files; `None` records them only.
    root: Option<PathBuf>,
    /// Files in the order the compilers produced them.
    pub files: Vec<NativeFile>,
    /// Archive members that wait for [`pack`].
    pub archives: Archives,
    /// Highest use of each native capacity, by capacity name.
    pub capacities: BTreeMap<String, CapacityUse>,
}

/// Records the highest use of a native capacity in a compilation.
#[derive(Clone, Debug)]
pub struct CapacityUse {
    /// Units in use.
    pub used: u64,
    /// Units that the game supports.
    pub limit: u64,
    /// Unit, such as a field name, with the highest share of its limit.
    pub owner: String,
}

/// Describes an archive that [`pack`] wrote.
pub struct ArchiveFile {
    /// Path relative to the output folder, as in the game data.
    pub path: PathBuf,
    /// Size in bytes.
    pub size: usize,
    /// Number of members that the compilers produced.
    pub compiled: usize,
    /// Members copied from the stock archive, because no compiler produced them.
    pub stock: Vec<String>,
}

impl Output {
    /// Returns an output that writes to `root`, or only records the files without a folder.
    pub fn new(root: Option<&Path>) -> Self {
        Self {
            root: root.map(Path::to_path_buf),
            files: Vec::new(),
            archives: Archives::new(),
            capacities: BTreeMap::new(),
        }
    }

    /// Records the use of capacity `name` by `owner`, keeping the use with the highest share of its limit.
    pub fn capacity(&mut self, name: &str, used: u64, limit: u64, owner: &str) {
        let share = |used: u64, limit: u64| used as f64 / limit.max(1) as f64;
        let replace = self
            .capacities
            .get(name)
            .is_none_or(|current| share(used, limit) > share(current.used, current.limit));
        if replace {
            self.capacities.insert(
                name.to_string(),
                CapacityUse {
                    used,
                    limit,
                    owner: owner.to_string(),
                },
            );
        }
    }

    /// Records a native file at `path`, relative to the output folder, and writes it when the output has a folder.
    pub fn write(&mut self, path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> Result<()> {
        let path = path.as_ref();
        let bytes = bytes.as_ref();
        // The member name is the path below the `.lgp` folder, with `/` between folders.
        let archive = path.ancestors().skip(1).find(|ancestor| {
            ancestor
                .extension()
                .is_some_and(|extension| extension == "lgp")
        });
        let member = archive.and_then(|archive| path.strip_prefix(archive).ok());
        if let (Some(archive), Some(member)) = (archive, member) {
            let name: Vec<String> = member
                .components()
                .map(|component| component.as_os_str().to_string_lossy().to_string())
                .collect();
            self.archives
                .entry(archive.to_path_buf())
                .or_default()
                .insert(name.join("/"), bytes.to_vec());
        } else if let Some(root) = &self.root {
            let target = root.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("creating {}", parent.display()))?;
            }
            fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
        }
        self.files.push(NativeFile {
            path: path.to_path_buf(),
            size: bytes.len(),
        });
        Ok(())
    }
}

/// Writes the archives into `root` and returns their descriptions.
///
/// `data` is the game data folder; members of its archive that no compiler
/// produced are copied unchanged.
pub fn pack(root: &Path, archives: &Archives, data: &Path) -> Result<Vec<ArchiveFile>> {
    let data = lifestream_vfs::resolve_data_root(data)?;
    let mut written = Vec::new();
    for (path, members) in archives {
        let mut archive = LGP::new();
        for (name, bytes) in members {
            archive.insert(name, bytes.clone())?;
        }
        let mut stock = Vec::new();
        let stock_path = data.join(path);
        if stock_path.is_file() {
            let original = LGP::from_path(&stock_path)
                .with_context(|| format!("reading {}", stock_path.display()))?;
            let names: Vec<String> = original.file_list().map(str::to_string).collect();
            for name in names {
                if !members.contains_key(&name) {
                    archive.insert(&name, original.get(&name)?)?;
                    stock.push(name);
                }
            }
        }
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
        }
        let mut file =
            File::create(&target).with_context(|| format!("writing {}", target.display()))?;
        archive.write(&mut file)?;
        written.push(ArchiveFile {
            path: path.clone(),
            size: fs::metadata(&target)?.len() as usize,
            compiled: members.len(),
            stock,
        });
    }
    Ok(written)
}
