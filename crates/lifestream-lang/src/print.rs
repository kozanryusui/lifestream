//! Writes source text in the canonical layout of the languages.
//!
//! The decompilers build their output with [`Writer`], so that every
//! language uses the same layout: four spaces per block level, one statement
//! per line, and calls as `name(argument=value, ...)` with the arguments in
//! signature order.

use std::fmt::Write as _;

/// Builds source text line by line.
#[derive(Default)]
pub struct Writer {
    /// Text written so far.
    out: String,
    /// Current block depth.
    depth: usize,
}

impl Writer {
    /// Writes a line at the current depth.
    pub fn line(&mut self, text: &str) {
        let _ = writeln!(self.out, "{}{text}", "    ".repeat(self.depth));
    }

    /// Writes an empty line.
    pub fn blank(&mut self) {
        self.out.push('\n');
    }

    /// Writes `head {` and indents the following lines.
    pub fn open(&mut self, head: &str) {
        self.open_noted(head, "");
    }

    /// Writes `head { # note`, or `head {` for an empty note, and indents the following lines.
    pub fn open_noted(&mut self, head: &str, note: &str) {
        self.line(&noted(&format!("{head} {{"), note));
        self.depth += 1;
    }

    /// Writes a line at column zero, such as a label.
    pub fn label(&mut self, text: &str) {
        let _ = writeln!(self.out, "{text}");
    }

    /// Ends the innermost block and opens the next one on the same line: `} head {`.
    pub fn reopen(&mut self, head: &str) {
        self.reopen_noted(head, "");
    }

    /// Ends the innermost block and opens the next one with a comment: `} head { # note`.
    pub fn reopen_noted(&mut self, head: &str, note: &str) {
        self.depth = self.depth.saturating_sub(1);
        self.line(&noted(&format!("}} {head} {{"), note));
        self.depth += 1;
    }

    /// Ends the innermost block with `}`.
    pub fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        self.line("}");
    }

    /// Returns the text.
    pub fn finish(self) -> String {
        self.out
    }
}

/// Returns `text # note`, or `text` for an empty note.
pub fn noted(text: &str, note: &str) -> String {
    match note.is_empty() {
        true => text.to_string(),
        false => format!("{text} # {note}"),
    }
}

/// Returns a call `name(argument=value, ...)`.
pub fn call(name: &str, arguments: &[(&str, String)]) -> String {
    let arguments: Vec<String> = arguments
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    format!("{name}({})", arguments.join(", "))
}
