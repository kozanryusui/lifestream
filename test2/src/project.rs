//! Finds the files of a catalog folder and checks them.
//!
//! A catalog folder holds script files, text files, definitions, and
//! configuration files of all owners. [`check`] walks the folder, selects
//! the parser from the file extension, and collects the diagnostics of each
//! file:
//!
//! | Extension | Content | Parser |
//! | --- | --- | --- |
//! | `.fasm`, `.wmasm`, `.aiasm`, `.basm`, `.casm`, `.tasm`, `.def` | Scripts and definitions | [`crate::syntax::parse`] |
//! | `.fftext` | Text | [`crate::syntax::text::parse`] |
//! | `.toml` | Configuration | `toml_edit` |
//!
//! [`format()`] walks the folder the same way and rewrites script and text
//! files in the layout of [`crate::format`].

use crate::diagnostic::{Code, Diagnostic};
use crate::format;
use crate::source::SourceFile;
use crate::syntax;

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Lists the extensions of script and definitions files.
pub(crate) const SCRIPT_EXTENSIONS: [&str; 7] =
    ["fasm", "wmasm", "aiasm", "basm", "casm", "tasm", "def"];

/// Holds a checked file and its diagnostics.
pub struct CheckedFile {
    /// The file and its contents.
    pub source: SourceFile,
    /// Diagnostics of the file in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Counts the files that [`check`] read, by kind.
#[derive(Default)]
pub struct CheckSummary {
    /// Script and definitions files.
    pub scripts: usize,
    /// Text files.
    pub texts: usize,
    /// Configuration files.
    pub configurations: usize,
}

/// Checks every file of a catalog folder and returns the files that have diagnostics.
pub fn check(root: &Path) -> Result<(Vec<CheckedFile>, CheckSummary)> {
    let mut paths = Vec::new();
    collect(root, &mut paths)?;
    paths.sort();
    let mut summary = CheckSummary::default();
    let mut files = Vec::new();
    for path in paths {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("");
        let diagnostics = match extension {
            "fftext" => {
                summary.texts += 1;
                syntax::text::parse(&read(&path)?).1
            }
            "toml" => {
                summary.configurations += 1;
                check_toml(&read(&path)?)
            }
            extension if SCRIPT_EXTENSIONS.contains(&extension) => {
                summary.scripts += 1;
                syntax::parse(&read(&path)?).1
            }
            _ => continue,
        };
        if !diagnostics.is_empty() {
            let text = read(&path)?;
            files.push(CheckedFile {
                source: SourceFile::new(path, text),
                diagnostics,
            });
        }
    }
    Ok((files, summary))
}

/// Formats the script and text files of a catalog folder.
///
/// Returns the files whose layout differs, and the files that do not parse
/// with their diagnostics. With `write`, rewrites the files that differ;
/// otherwise it only reports them.
pub fn format(root: &Path, write: bool) -> Result<(Vec<PathBuf>, Vec<CheckedFile>)> {
    let mut paths = Vec::new();
    collect(root, &mut paths)?;
    paths.sort();
    let mut changed = Vec::new();
    let mut failed = Vec::new();
    for path in paths {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("");
        let text = match extension {
            "fftext" => read(&path)?,
            extension if SCRIPT_EXTENSIONS.contains(&extension) => read(&path)?,
            _ => continue,
        };
        let formatted = match extension {
            "fftext" => format::text(&text),
            _ => match format::script(&text) {
                Ok(formatted) => formatted,
                Err(diagnostics) => {
                    failed.push(CheckedFile {
                        source: SourceFile::new(path, text),
                        diagnostics,
                    });
                    continue;
                }
            },
        };
        if formatted != text {
            if write {
                fs::write(&path, &formatted)
                    .with_context(|| format!("writing {}", path.display()))?;
            }
            changed.push(path);
        }
    }
    Ok((changed, failed))
}

/// Returns the contents of a file.
pub(crate) fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// Adds the files below `folder` to `paths`, recursively.
pub(crate) fn collect(folder: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, paths)?;
        } else {
            paths.push(path);
        }
    }
    Ok(())
}

/// Returns the diagnostic of a configuration file that is not valid TOML.
fn check_toml(text: &str) -> Vec<Diagnostic> {
    match text.parse::<toml_edit::DocumentMut>() {
        Ok(_) => Vec::new(),
        Err(error) => {
            let span = error.span().unwrap_or(0..0);
            vec![Diagnostic::error(
                Code::Syntax,
                span,
                error.message().to_string(),
            )]
        }
    }
}
