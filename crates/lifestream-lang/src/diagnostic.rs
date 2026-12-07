//! Defines diagnostic records and renders them for the command line.
//!
//! Every stage reports problems as [`Diagnostic`] values with a stable
//! [`Code`] from the diagnostic contract (`doc/languages/EDITOR.md`). The
//! command line renders them in the form that the language manuals show:
//!
//! ```text
//! error[L002]: unexpected character `$`
//!   --> fields/md1stin/entities/cl.fasm:12:5
//!    |
//! 12 |     $x = 1
//!    |     ^
//! ```

use crate::source::{SourceFile, Span};

use std::fmt::Write;

/// Lists the diagnostic codes of the contract that the crate reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// `L001`: missing or unsupported header or version.
    Header,
    /// `L002`: invalid token, literal, string, escape, or block structure.
    Syntax,
    /// `L003`: missing, duplicate, or unknown argument.
    Argument,
    /// `L004`: invalid constructor or operand kind.
    Kind,
    /// `L005`: constant outside its native range.
    Range,
    /// `L006`: duplicate or unresolved name.
    Name,
    /// `L007`: invalid entry name, shared entry, or memory alias.
    EntryName,
    /// `L008`: missing or invalid entry.
    Entry,
    /// `L009`: invalid branch boundary, base, or direction.
    Branch,
    /// `L010`: branch, stream, or arena capacity exceeded.
    Capacity,
    /// `L011`: stack underflow, overflow, or class mismatch.
    Stack,
    /// `L012`: invalid memory, address, width, or lifetime.
    Memory,
    /// `L014`: marker, lookahead, or byte scan finds another byte than the source intends.
    Scan,
    /// `L017`: text token, glyph, domain, or payload error.
    Text,
    /// `L018`: text, entry, or packet length exceeded.
    Length,
    /// `L019`: known native no-op, unreachable code, broken behavior, or dangerous wait.
    Behavior,
    /// `L020`: dynamic behavior that prevents a static proof.
    Dynamic,
    /// `L021`: semantic value or option combination that the native encoding cannot represent.
    Represent,
    /// `L023`: overlapping memory declarations.
    Overlap,
}

impl Code {
    /// Returns the code as written in diagnostics, such as `L002`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Header => "L001",
            Self::Syntax => "L002",
            Self::Argument => "L003",
            Self::Kind => "L004",
            Self::Range => "L005",
            Self::Name => "L006",
            Self::EntryName => "L007",
            Self::Entry => "L008",
            Self::Branch => "L009",
            Self::Capacity => "L010",
            Self::Stack => "L011",
            Self::Memory => "L012",
            Self::Scan => "L014",
            Self::Text => "L017",
            Self::Length => "L018",
            Self::Behavior => "L019",
            Self::Dynamic => "L020",
            Self::Represent => "L021",
            Self::Overlap => "L023",
        }
    }
}

/// Selects whether a diagnostic prevents output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// Prevents output.
    Error,
    /// Marks valid source whose behavior is risky or uncertain.
    Warning,
}

/// Describes a problem at a source location.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    /// Stable diagnostic code.
    pub code: Code,
    /// Whether the diagnostic prevents output.
    pub severity: Severity,
    /// One-sentence description of the problem.
    pub message: String,
    /// Byte range that the diagnostic points at.
    pub span: Span,
}

impl Diagnostic {
    /// Creates an error.
    pub fn error(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
        }
    }

    /// Creates a warning.
    pub fn warning(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
            span,
        }
    }

    /// Returns the diagnostic rendered with its source line and a caret marker.
    pub fn render(&self, file: &SourceFile) -> String {
        let (line, column) = file.line_column(self.span.start);
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let number = line.to_string();
        let gutter = " ".repeat(number.len());
        let width = file
            .text
            .get(self.span.clone())
            .map_or(1, |text| text.lines().next().unwrap_or("").chars().count())
            .max(1);
        let mut out = String::new();
        let _ = writeln!(out, "{severity}[{}]: {}", self.code.as_str(), self.message);
        let _ = writeln!(out, "{gutter}--> {}:{line}:{column}", file.path.display());
        let _ = writeln!(out, "{gutter} |");
        let _ = writeln!(out, "{number} | {}", file.line_text(line));
        let _ = writeln!(
            out,
            "{gutter} | {}{}",
            " ".repeat(column - 1),
            "^".repeat(width)
        );
        out
    }
}
