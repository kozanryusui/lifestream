//! Creates, stores and reads the access token of the stream API.
//!
//! The token keeps web pages and other local programs out: the server listens
//! on the local computer, but any page in a browser can open a WebSocket to
//! it. The file is in the preferences directory, and on Unix only its owner
//! can read it.

use lifestream_app::user_dirs;

use anyhow::{Context, Result};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

/// Name of the token file in the preferences directory.
const FILE_NAME: &str = "stream-api-token.txt";

/// Returns the path of the token file.
pub(crate) fn path() -> Result<PathBuf> {
    Ok(user_dirs::config_dir()
        .context("no user configuration directory is set")?
        .join(FILE_NAME))
}

/// Returns the stored token; creates a random one when the file is absent or empty.
pub(crate) fn load_or_create() -> Result<String> {
    let path = path()?;
    match fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => return Ok(text.trim().to_string()),
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
    }
    let token = format!("{:032x}", rand::random::<u128>());
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).with_context(|| format!("create {}", directory.display()))?;
    }
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&path)
        .and_then(|mut file| writeln!(file, "{token}"))
        .with_context(|| format!("write {}", path.display()))?;
    Ok(token)
}
