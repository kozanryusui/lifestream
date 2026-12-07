//! Parses the block structure of `.fftext` files.
//!
//! A text file starts with `.language text <domain> 1`. Outside blocks,
//! only comments and blank lines are allowed. `text <name> {` at column 0
//! starts a block, and a line with only `}` at column 0 ends it. Inside a
//! block every character is text; the parser checks the tokens `{...}` and
//! the escapes `\{`, `\}`, and `\\`. Which tokens a domain allows is checked
//! by the language that shows the text.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

/// Lists the text domains.
pub const DOMAINS: [&str; 5] = ["field", "world", "battle", "kernel", "tutorial"];

/// Describes a text block.
#[derive(Debug)]
pub struct TextBlock {
    /// Text name.
    pub name: String,
    /// Byte range of the name.
    pub name_span: Span,
    /// Byte range of the body, without the line breaks after `{` and before `}`.
    pub body: Span,
}

/// Holds the structure of a text file.
pub struct TextFile {
    /// Domain from the header; `None` when the header is missing or invalid.
    pub domain: Option<String>,
    /// Text blocks in file order.
    pub blocks: Vec<TextBlock>,
}

/// Parses a text file and returns its structure and diagnostics.
pub fn parse(text: &str) -> (TextFile, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let mut blocks = Vec::new();
    let mut domain = None;
    let mut header_seen = false;
    // The open block: name, name range, and the start of its body.
    let mut open: Option<(String, Span, usize)> = None;
    let mut offset = 0;
    for raw in text.split_inclusive('\n') {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\n', '\r']);
        let line_span = start..start + line.len();
        if let Some((name, name_span, body_start)) = open.take() {
            // `}` at column 0 with optional spaces and a comment ends the block.
            let rest = line.strip_prefix('}').map(|rest| rest.trim_start());
            if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('#')) {
                let body_end = start.saturating_sub(1).max(body_start);
                check_body(text, body_start..body_end, &mut diagnostics);
                blocks.push(TextBlock {
                    name,
                    name_span,
                    body: body_start..body_end,
                });
            } else {
                open = Some((name, name_span, body_start));
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !header_seen {
            header_seen = true;
            let words: Vec<&str> = trimmed.split_whitespace().collect();
            match words.as_slice() {
                [".language", "text", name, "1"] if DOMAINS.contains(name) => {
                    domain = Some(name.to_string());
                }
                _ => diagnostics.push(Diagnostic::error(
                    Code::Header,
                    line_span,
                    "the header must be `.language text <domain> 1`",
                )),
            }
            continue;
        }
        let name = line
            .strip_prefix("text ")
            .and_then(|rest| rest.trim_end().strip_suffix('{'))
            .map(str::trim);
        match name {
            Some(name) if is_name(name) => {
                let name_offset = start + line.find(name).unwrap_or(0);
                open = Some((
                    name.to_string(),
                    name_offset..name_offset + name.len(),
                    offset,
                ));
            }
            _ => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                line_span,
                "expected `text <name> {` at the start of the line",
            )),
        }
    }
    if let Some((name, name_span, _)) = open {
        diagnostics.push(Diagnostic::error(
            Code::Syntax,
            name_span,
            format!("text `{name}` is not closed; end it with `}}` at the start of a line"),
        ));
    }
    (TextFile { domain, blocks }, diagnostics)
}

/// Checks the tokens, escapes, and tabs of a block body.
fn check_body(text: &str, body: Span, diagnostics: &mut Vec<Diagnostic>) {
    let Some(content) = text.get(body.clone()) else {
        return;
    };
    let mut chars = content.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        let at = body.start + index;
        match c {
            '\\' => match chars.next() {
                Some((_, '{' | '}' | '\\')) => {}
                _ => diagnostics.push(Diagnostic::error(
                    Code::Text,
                    at..at + 1,
                    "invalid escape; use `\\{`, `\\}`, or `\\\\`",
                )),
            },
            '\t' => diagnostics.push(Diagnostic::error(
                Code::Text,
                at..at + 1,
                "literal tab in text; use `{tab}` or `{tab.wide}`",
            )),
            '}' => diagnostics.push(Diagnostic::error(
                Code::Text,
                at..at + 1,
                "unmatched `}` in text; write `\\}` for a visible brace",
            )),
            '{' => {
                let mut end = None;
                for (inner, c) in chars.by_ref() {
                    if c == '}' {
                        end = Some(inner);
                        break;
                    }
                    if c == '{' || c == '\n' {
                        break;
                    }
                }
                let token = end.and_then(|end| content.get(index + 1..end));
                let valid = token.is_some_and(|token| {
                    let name = token.split(':').next().unwrap_or("");
                    !name.is_empty() && name.split('.').all(is_name)
                });
                if !valid {
                    diagnostics.push(Diagnostic::error(
                        Code::Text,
                        at..at + 1,
                        "invalid token; write `{name}` or `{name:value}`, or `\\{` for a visible brace",
                    ));
                }
            }
            _ => {}
        }
    }
}

/// Returns whether a word is a name: letters, digits, and `_`, not starting with a digit.
fn is_name(word: &str) -> bool {
    word.chars()
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}
