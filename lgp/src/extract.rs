//! Extracts every member of an LGP archive into a new folder.
//!
//! The folder takes the archive's file name without its extension and goes
//! into the current directory. A member path with folders becomes a file in
//! subfolders, so `create` rebuilds an archive with the same member paths
//! and contents from the folder.

use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::LGP;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Options of the LGP extraction.
#[derive(Args)]
pub struct Options {
    /// LGP archive to extract.
    path: PathBuf,
}

/// Writes every archive member into a folder named after the archive.
///
/// Fails when the folder exists, so an extraction never mixes with other files.
pub fn run(options: Options) -> Result<()> {
    let lgp = LGP::from_path(&options.path)?;
    let folder = Path::new(
        options
            .path
            .file_stem()
            .with_context(|| format!("{} has no file name", options.path.display()))?,
    );
    fs::create_dir(folder).with_context(|| format!("cannot create folder {}", folder.display()))?;
    let mut count = 0;
    for member in lgp.file_list() {
        // Member paths come from the archive, so each path must stay inside the folder.
        if member
            .split('/')
            .any(|segment| segment == "." || segment == "..")
        {
            bail!("member path {member:?} leaves the output folder");
        }
        let target = folder.join(member);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create folder {}", parent.display()))?;
        }
        fs::write(&target, lgp.get(member)?)
            .with_context(|| format!("cannot write {}", target.display()))?;
        count += 1;
    }
    println!("extracted {count} members into {}", folder.display());
    Ok(())
}
