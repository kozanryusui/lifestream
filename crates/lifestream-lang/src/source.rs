//! Holds source files and converts byte offsets to lines and columns.
//!
//! Spans throughout the crate are end-exclusive UTF-8 byte ranges into a
//! [`SourceFile`]. Lines and columns are 1-based and only appear when a
//! diagnostic is rendered.

use std::ops::Range;
use std::path::PathBuf;

/// Describes an end-exclusive byte range of a source file.
pub type Span = Range<usize>;

/// Holds the text of a source file and the start offset of each line.
pub struct SourceFile {
    /// Path used in diagnostics.
    pub path: PathBuf,
    /// Full file contents.
    pub text: String,
    /// Byte offset of the first character of each line.
    line_starts: Vec<usize>,
}

impl SourceFile {
    /// Creates a source file and indexes its lines.
    pub fn new(path: PathBuf, text: String) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .collect();
        Self {
            path,
            text,
            line_starts,
        }
    }

    /// Returns the 1-based line and column of a byte offset.
    ///
    /// The column counts characters, not bytes.
    pub fn line_column(&self, offset: usize) -> (usize, usize) {
        let line = self
            .line_starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1);
        let start = self.line_starts.get(line).copied().unwrap_or(0);
        let column = self
            .text
            .get(start..offset.min(self.text.len()))
            .map_or(0, |prefix| prefix.chars().count());
        (line + 1, column + 1)
    }

    /// Returns the text of the 1-based line `line` without its line break.
    pub fn line_text(&self, line: usize) -> &str {
        let Some(start) = line
            .checked_sub(1)
            .and_then(|index| self.line_starts.get(index))
        else {
            return "";
        };
        let end = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.text.len());
        self.text
            .get(*start..end)
            .unwrap_or("")
            .trim_end_matches(['\n', '\r'])
    }
}
