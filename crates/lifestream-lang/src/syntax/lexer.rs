//! Splits script source into tokens without losing any byte.
//!
//! Every byte of the input belongs to exactly one [`Token`], including
//! whitespace, comments, and line breaks, so the token list reproduces the
//! file. Characters that start no token become [`TokenKind::Unknown`] and an
//! `L002` diagnostic. A line break inside parentheses or brackets after `,`
//! or an opening bracket is [`TokenKind::Space`]: the statement continues on
//! the next line. Any other line break ends the statement.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

/// Lists the token kinds of the script languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// Spaces, tabs, and line breaks inside brackets.
    Space,
    /// A line break that ends a statement.
    Newline,
    /// `#` up to the end of the line.
    Comment,
    /// A name such as `model` or `bank1_0w`.
    Ident,
    /// A decimal or hexadecimal integer without sign.
    Number,
    /// A quoted string with `\"` and `\\` escapes.
    String,
    /// One or more punctuation characters, such as `(`, `==`, or `+=`.
    Punct,
    /// A character that starts no token.
    Unknown,
}

/// Describes a token and its byte range.
#[derive(Clone, Debug)]
pub struct Token {
    /// Token kind.
    pub kind: TokenKind,
    /// Byte range in the source.
    pub span: Span,
}

/// Lists the punctuation tokens of two or three characters, longest first.
const PUNCTUATION: [&str; 21] = [
    "<<=", ">>=", "==", "!=", "<=", ">=", "<<", ">>", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "++", "--", "->", "::", "..",
];

/// Lists the single punctuation characters.
const SINGLE: &str = "(){}[],.:;=<>+-*/%&|^~!@?";

/// Returns the tokens of `text` and the diagnostics for unknown characters and unterminated strings.
pub fn lex(text: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut diagnostics = Vec::new();
    let mut depth = 0usize;
    // Whether the last significant token allows a line break inside brackets.
    let mut continues = false;
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        let start = index;
        let kind = match byte {
            b'\n' => {
                index += 1;
                // A statement continues on the next line only inside brackets
                // and after `,` or an opening bracket, where the formatter
                // breaks long lines. Otherwise the line ends the statement,
                // so that an unclosed bracket does not swallow later lines.
                if depth > 0 && continues {
                    TokenKind::Space
                } else {
                    depth = 0;
                    TokenKind::Newline
                }
            }
            b' ' | b'\t' | b'\r' => {
                while matches!(bytes.get(index), Some(b' ' | b'\t' | b'\r')) {
                    index += 1;
                }
                TokenKind::Space
            }
            b'#' => {
                while !matches!(bytes.get(index), None | Some(b'\n')) {
                    index += 1;
                }
                TokenKind::Comment
            }
            b'"' => {
                index += 1;
                loop {
                    match bytes.get(index) {
                        Some(b'\\') => index += 2,
                        Some(b'"') => {
                            index += 1;
                            break;
                        }
                        None | Some(b'\n') => {
                            diagnostics.push(Diagnostic::error(
                                Code::Syntax,
                                start..index,
                                "unterminated string",
                            ));
                            break;
                        }
                        Some(_) => index += 1,
                    }
                }
                TokenKind::String
            }
            b'0'..=b'9' => {
                while bytes
                    .get(index)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                {
                    index += 1;
                }
                TokenKind::Number
            }
            byte if byte.is_ascii_alphabetic() || byte == b'_' => {
                while bytes
                    .get(index)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                {
                    index += 1;
                }
                TokenKind::Ident
            }
            _ => {
                let rest = text.get(index..).unwrap_or("");
                if let Some(punct) = PUNCTUATION.iter().find(|punct| rest.starts_with(**punct)) {
                    index += punct.len();
                    TokenKind::Punct
                } else if SINGLE.as_bytes().contains(&byte) {
                    match byte {
                        b'(' | b'[' => depth += 1,
                        b')' | b']' => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    index += 1;
                    TokenKind::Punct
                } else {
                    // Skip the whole character so that spans stay on character boundaries.
                    index += rest.chars().next().map_or(1, char::len_utf8);
                    diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        start..index,
                        format!(
                            "unexpected character `{}`",
                            text.get(start..index).unwrap_or("")
                        ),
                    ));
                    TokenKind::Unknown
                }
            }
        };
        if !matches!(
            kind,
            TokenKind::Space | TokenKind::Newline | TokenKind::Comment
        ) {
            continues = matches!(text.get(start..index), Some("," | "(" | "["));
        }
        tokens.push(Token {
            kind,
            span: start..index.min(bytes.len()),
        });
    }
    (tokens, diagnostics)
}
