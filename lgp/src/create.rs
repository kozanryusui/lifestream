//! Creates an LGP archive from the files of a folder.
//!
//! Each file becomes a member. Its path relative to the folder, with `/`
//! between folder names, is the member path, so a folder from `extract`
//! gives an archive with the same member paths and contents. The archive
//! stores member paths in lowercase. Member order and table layout follow the
//! canonical layout of [`LGP::write`], so the bytes can differ from the
//! extracted archive.

use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::LGP;
use log::error;
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
};

/// Options of the LGP creation.
#[derive(Args)]
pub struct Options {
    /// LGP archive to write; an existing file is replaced.
    archive: PathBuf,
    /// Folder whose files become the archive members.
    folder: PathBuf,
}

/// Collects the files below the folder and writes them as an archive.
pub fn run(options: Options) -> Result<()> {
    let mut members = Vec::new();
    let mut pending = vec![(options.folder.clone(), String::new())];
    while let Some((folder, prefix)) = pending.pop() {
        let entries =
            fs::read_dir(&folder).with_context(|| format!("cannot read {}", folder.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("cannot read {}", folder.display()))?;
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                bail!("{} has a name that is not UTF-8", path.display());
            };
            let member = format!("{prefix}{name}");
            let file_type = entry
                .file_type()
                .with_context(|| format!("cannot read {}", path.display()))?;
            if file_type.is_dir() {
                pending.push((path, format!("{member}/")));
            } else if file_type.is_file() {
                members.push((member, path));
            } else {
                bail!("{} is not a file or folder", path.display());
            }
        }
    }
    if members.is_empty() {
        bail!("{} holds no files", options.folder.display());
    }
    // Sorted paths make the output independent of the directory listing order.
    members.sort();

    let mut lgp = LGP::new();
    for (member, path) in &members {
        let data = fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        lgp.insert(member, data)
            .with_context(|| format!("cannot add {}", path.display()))?;
    }

    // The archive goes to a temporary file first, so a failed write keeps an existing archive.
    let mut temporary = OsString::from(options.archive.as_os_str());
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let written = File::create(&temporary)
        .with_context(|| format!("cannot create {}", temporary.display()))
        .and_then(|file| {
            let mut writer = BufWriter::new(file);
            lgp.write(&mut writer)?;
            writer.flush().context("cannot flush the archive")
        });
    if let Err(error) = written {
        if let Err(remove_error) = fs::remove_file(&temporary) {
            error!("cannot remove {}: {remove_error}", temporary.display());
        }
        return Err(error.context(format!("cannot write {}", options.archive.display())));
    }
    fs::rename(&temporary, &options.archive)
        .with_context(|| format!("cannot replace {}", options.archive.display()))?;
    println!(
        "created {} with {} members",
        options.archive.display(),
        members.len()
    );
    Ok(())
}
