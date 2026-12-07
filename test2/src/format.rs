//! Formats script and text files in the canonical layout.
//!
//! The layout follows `doc/languages/EDITOR.md` (recovery and formatting):
//!
//! - Each line of a block body is indented by four spaces per block level.
//! - Labels start at column zero.
//! - A statement that continues on further lines indents them one level more.
//! - Comment lines take the indentation of the code around them.
//! - Trailing spaces are removed; several blank lines become one; the file
//!   ends with one newline.
//!
//! Formatting keeps the tokens of each line and their order, so it changes
//! no behavior. Text files keep their bodies; only line ends become `\n`.
//! The formatter does not reorder named arguments and does not break long
//! lines.

use crate::diagnostic::Diagnostic;
use crate::syntax::{self, Node};

use std::iter;

/// Lists the role of a source line in the layout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The first line of a statement, declaration, or block head, at a block level.
    Start(usize),
    /// A continuation line of a statement at a block level.
    Continue(usize),
    /// A label line.
    Label,
    /// The closing brace of a block at a level.
    Close(usize),
}

/// Records the role of a line unless an earlier node set it.
fn set(roles: &mut [Option<Role>], line: usize, role: Role) {
    if let Some(slot) = roles.get_mut(line) {
        if slot.is_none() {
            *slot = Some(role);
        }
    }
}

/// Records the roles of the lines of a node list at block level `level`.
fn mark(
    nodes: &[Node],
    level: usize,
    line_of: &dyn Fn(usize) -> usize,
    roles: &mut [Option<Role>],
) {
    for node in nodes {
        match node {
            Node::Declaration(line) | Node::Statement(line) => {
                let first = line_of(line.span.start);
                let last = line_of(line.span.end.saturating_sub(1).max(line.span.start));
                set(roles, first, Role::Start(level));
                for continued in first + 1..=last {
                    set(roles, continued, Role::Continue(level));
                }
            }
            Node::Label(line) => set(roles, line_of(line.span.start), Role::Label),
            Node::Block { head, body, close } => {
                let first = line_of(head.span.start);
                let last = line_of(head.span.end.saturating_sub(1).max(head.span.start));
                set(roles, first, Role::Start(level));
                for continued in first + 1..=last {
                    set(roles, continued, Role::Continue(level));
                }
                mark(body, level + 1, line_of, roles);
                if let Some(close) = close {
                    set(roles, line_of(close.start), Role::Close(level));
                }
            }
        }
    }
}

/// Returns a script or definitions file in the canonical layout.
///
/// Fails with the syntax diagnostics when the file does not parse.
pub fn script(text: &str) -> Result<String, Vec<Diagnostic>> {
    let text = text.replace("\r\n", "\n");
    let (file, diagnostics) = syntax::parse(&text);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let starts: Vec<usize> = iter::once(0)
        .chain(text.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let line_of = |offset: usize| match starts.binary_search(&offset) {
        Ok(line) => line,
        Err(next) => next.saturating_sub(1),
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let mut roles = vec![None; lines.len()];
    if let Some(header) = &file.header {
        if let Some(slot) = roles.get_mut(line_of(header.span.start)) {
            *slot = Some(Role::Start(0));
        }
    }
    mark(&file.nodes, 0, &line_of, &mut roles);
    let mut out = String::new();
    let mut blank = false;
    // Comment lines take the level of the code before them.
    let mut level = 0;
    for (line, role) in lines.iter().zip(&roles) {
        let content = line.trim();
        if content.is_empty() {
            blank = !out.is_empty();
            continue;
        }
        let indent = match role {
            Some(Role::Start(depth)) => {
                level = *depth;
                *depth
            }
            Some(Role::Continue(depth)) => depth + 1,
            Some(Role::Label) => 0,
            Some(Role::Close(depth)) => {
                level = *depth;
                *depth
            }
            None => level,
        };
        if let Some(Role::Start(depth)) = role {
            // The lines after a block head belong to its body.
            if content.ends_with('{') {
                level = depth + 1;
            }
        }
        if blank {
            out.push('\n');
            blank = false;
        }
        out.push_str(&" ".repeat(indent * 4));
        out.push_str(content);
        out.push('\n');
    }
    Ok(out)
}

/// Returns a text file with `\n` line ends and one newline at the end.
pub fn text(text: &str) -> String {
    let mut out = text.replace("\r\n", "\n");
    while out.ends_with("\n\n") {
        out.pop();
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}
