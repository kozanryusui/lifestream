//! Builds the report of a compilation.
//!
//! `test2 compile` writes the report as Markdown for people and as TOML for
//! tools. It states the tool version, the catalog and the languages of the
//! compilation, every native file with its size, the diagnostics by code,
//! the highest use of each native capacity, the files with errors, and the
//! validation that the compilation performed.
//! A file with an error writes no native unit. Archives list the members
//! that came unchanged from the stock archive, because no source produces
//! them.
//!
//! The report covers the compilation only. Rebuilds against the stock data
//! (`test2 rebuild`) and verification in the game are separate steps; the
//! report lists them as not performed.

use crate::diagnostic::Severity;
use crate::output::{ArchiveFile, CapacityUse, NativeFile};
use crate::project::CheckedFile;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, Item, Table};

/// Describes the result of a language in a compilation.
pub struct LanguageResult {
    /// Language name as in `--language`.
    pub language: String,
    /// Native files that the language produced.
    pub files: Vec<NativeFile>,
    /// Number of diagnostics by code and severity: `(code, error)`.
    pub diagnostics: BTreeMap<(String, bool), usize>,
    /// Source files that have an error.
    pub failed: Vec<PathBuf>,
    /// Highest use of each native capacity, by capacity name.
    pub capacities: BTreeMap<String, CapacityUse>,
}

impl LanguageResult {
    /// Returns the result of a language from its native files, capacity use, and checked source files.
    pub fn new(
        language: &str,
        files: Vec<NativeFile>,
        capacities: BTreeMap<String, CapacityUse>,
        checked: &[CheckedFile],
    ) -> Self {
        let mut diagnostics = BTreeMap::new();
        let mut failed = Vec::new();
        for file in checked {
            let mut has_error = false;
            for diagnostic in &file.diagnostics {
                let error = diagnostic.severity == Severity::Error;
                has_error |= error;
                *diagnostics
                    .entry((diagnostic.code.as_str().to_string(), error))
                    .or_insert(0) += 1;
            }
            if has_error {
                failed.push(file.source.path.clone());
            }
        }
        Self {
            language: language.to_string(),
            files,
            diagnostics,
            failed,
            capacities,
        }
    }

    /// Returns the number of errors.
    pub fn errors(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|((_, error), _)| *error)
            .map(|(_, count)| count)
            .sum()
    }
}

/// Holds the report of a compilation.
pub struct BuildReport<'a> {
    /// Catalog folder that the compilation read.
    pub catalog: &'a Path,
    /// Folder that received the native files.
    pub output: &'a Path,
    /// Results in compilation order.
    pub languages: Vec<LanguageResult>,
    /// Archives that the compilation wrote.
    pub archives: Vec<ArchiveFile>,
}

/// Lists the validation levels and whether a compilation performs them.
const VALIDATION: [(&str, bool); 4] = [
    ("syntax and semantic checks of every source file", true),
    ("native encoding of every unit without an error", true),
    ("rebuild of the stock data (`test2 rebuild`)", false),
    ("verification in the game", false),
];

impl BuildReport<'_> {
    /// Returns the report as Markdown.
    pub fn markdown(&self) -> String {
        let mut out = String::from("# Build report\n\n");
        let _ = writeln!(out, "| Item | Value |\n| --- | --- |");
        let _ = writeln!(out, "| Tool | test2 {} |", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(out, "| Catalog | `{}` |", self.catalog.display());
        let _ = writeln!(out, "| Output | `{}` |", self.output.display());
        let languages: Vec<&str> = self
            .languages
            .iter()
            .map(|result| result.language.as_str())
            .collect();
        let _ = writeln!(out, "| Languages | {} |", languages.join(", "));
        for result in &self.languages {
            let _ = writeln!(out, "\n## {}\n", result.language);
            let size: usize = result.files.iter().map(|file| file.size).sum();
            let _ = writeln!(
                out,
                "{} native files, {size} bytes, {} errors.\n",
                result.files.len(),
                result.errors()
            );
            if !result.files.is_empty() {
                let _ = writeln!(out, "| Native file | Bytes |\n| --- | --- |");
                for file in &result.files {
                    let _ = writeln!(out, "| `{}` | {} |", file.path.display(), file.size);
                }
            }
            if !result.capacities.is_empty() {
                let _ = writeln!(
                    out,
                    "\n| Capacity | Highest use | Limit | Where |\n| --- | --- | --- | --- |"
                );
                for (name, capacity) in &result.capacities {
                    let _ = writeln!(
                        out,
                        "| {name} | {} | {} | {} |",
                        capacity.used, capacity.limit, capacity.owner
                    );
                }
            }
            if !result.diagnostics.is_empty() {
                let _ = writeln!(out, "\n| Code | Severity | Count |\n| --- | --- | --- |");
                for ((code, error), count) in &result.diagnostics {
                    let severity = if *error { "error" } else { "warning" };
                    let _ = writeln!(out, "| `{code}` | {severity} | {count} |");
                }
            }
            if !result.failed.is_empty() {
                let _ = writeln!(out, "\nFiles with errors, without native output:\n");
                for path in &result.failed {
                    let _ = writeln!(out, "- `{}`", path.display());
                }
            }
        }
        if !self.archives.is_empty() {
            let _ = writeln!(
                out,
                "\n## Archives\n\n| Archive | Bytes | Compiled members | Stock members |\n| --- | --- | --- | --- |"
            );
            for archive in &self.archives {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} |",
                    archive.path.display(),
                    archive.size,
                    archive.compiled,
                    archive.stock.len()
                );
            }
            for archive in self
                .archives
                .iter()
                .filter(|archive| !archive.stock.is_empty())
            {
                let _ = writeln!(
                    out,
                    "\nStock members of `{}`: {}",
                    archive.path.display(),
                    archive.stock.join(", ")
                );
            }
        }
        let _ = writeln!(
            out,
            "\n## Validation\n\n| Level | Performed |\n| --- | --- |"
        );
        for (level, performed) in VALIDATION {
            let _ = writeln!(
                out,
                "| {level} | {} |",
                if performed { "yes" } else { "no" }
            );
        }
        out
    }

    /// Returns the report as TOML.
    pub fn toml(&self) -> String {
        let mut document = DocumentMut::new();
        document.insert(
            "tool",
            value(format!("test2 {}", env!("CARGO_PKG_VERSION"))),
        );
        document.insert("catalog", value(self.catalog.display().to_string()));
        document.insert("output", value(self.output.display().to_string()));
        let mut languages = ArrayOfTables::new();
        for result in &self.languages {
            let mut table = Table::new();
            table.insert("name", value(result.language.as_str()));
            table.insert("errors", value(result.errors() as i64));
            let mut files = ArrayOfTables::new();
            for file in &result.files {
                let mut entry = Table::new();
                entry.insert("path", value(file.path.display().to_string()));
                entry.insert("bytes", value(file.size as i64));
                files.push(entry);
            }
            table.insert("native", Item::ArrayOfTables(files));
            let mut diagnostics = ArrayOfTables::new();
            for ((code, error), count) in &result.diagnostics {
                let mut entry = Table::new();
                entry.insert("code", value(code.as_str()));
                entry.insert("severity", value(if *error { "error" } else { "warning" }));
                entry.insert("count", value(*count as i64));
                diagnostics.push(entry);
            }
            table.insert("diagnostics", Item::ArrayOfTables(diagnostics));
            let mut capacities = ArrayOfTables::new();
            for (name, capacity) in &result.capacities {
                let mut entry = Table::new();
                entry.insert("name", value(name.as_str()));
                entry.insert("used", value(capacity.used as i64));
                entry.insert("limit", value(capacity.limit as i64));
                entry.insert("owner", value(capacity.owner.as_str()));
                capacities.push(entry);
            }
            table.insert("capacity", Item::ArrayOfTables(capacities));
            let mut failed = Array::new();
            for path in &result.failed {
                failed.push(path.display().to_string());
            }
            table.insert("failed", value(failed));
            languages.push(table);
        }
        document.insert("language", Item::ArrayOfTables(languages));
        let mut archives = ArrayOfTables::new();
        for archive in &self.archives {
            let mut table = Table::new();
            table.insert("path", value(archive.path.display().to_string()));
            table.insert("bytes", value(archive.size as i64));
            table.insert("compiled", value(archive.compiled as i64));
            let mut stock = Array::new();
            for name in &archive.stock {
                stock.push(name.as_str());
            }
            table.insert("stock", value(stock));
            archives.push(table);
        }
        document.insert("archive", Item::ArrayOfTables(archives));
        let mut validation = Table::new();
        for (level, performed) in VALIDATION {
            validation.insert(level, value(performed));
        }
        document.insert("validation", Item::Table(validation));
        document.to_string()
    }
}
