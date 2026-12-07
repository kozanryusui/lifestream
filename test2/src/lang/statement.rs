//! Holds the statements of battle AI and world scripts that are not control flow.
//!
//! | Statement | Form | Languages |
//! | --- | --- | --- |
//! | Assignment | `target = value`; the target is a name or `mask.field` | Both |
//! | Command | `group.command(name=value, ...)` | Both |
//! | Request | `request target.event` | World |
//! | Keyword | `nop` | World |
//! | Comment | `# ...`, a note of the decompiler | Both |
//!
//! Command arguments are expressions, strings, or tuples. Each language
//! checks the statements and arguments it allows.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::expr::{self, Expr};
use crate::syntax::is_identifier;

use std::fmt::Write;

/// Describes a statement that is not control flow.
#[derive(Clone, Debug)]
pub enum Statement {
    /// `target = value`.
    Assign {
        /// Stored memory: a name, `mask.field`, or `all.field`.
        target: Expr,
        /// Stored value.
        value: Expr,
    },
    /// A command call.
    Command {
        /// Dotted command name.
        name: String,
        /// Arguments in source order.
        arguments: Vec<Argument>,
        /// Byte range of the statement.
        span: Span,
    },
    /// `request target.event`.
    Request {
        /// Target: a name, or an expression written in parentheses.
        target: RequestTarget,
        /// Event name.
        event: String,
        /// Byte range of the statement.
        span: Span,
    },
    /// A keyword statement without arguments, such as `nop`.
    Keyword {
        /// The keyword.
        name: String,
        /// Byte range of the statement.
        span: Span,
    },
    /// A comment line that the decompiler writes; the compiler never sees it.
    Comment(String),
}

/// Describes the target of a request.
#[derive(Clone, Debug)]
pub enum RequestTarget {
    /// A name, such as `highwind` or `selected`.
    Name(String),
    /// An expression, written in parentheses.
    Expr(Expr),
}

/// Describes a named command argument.
#[derive(Clone, Debug)]
pub struct Argument {
    /// Argument name.
    pub name: String,
    /// Argument value.
    pub value: ArgumentValue,
    /// Byte range of the argument.
    pub span: Span,
}

/// Lists the forms of an argument value.
#[derive(Clone, Debug)]
pub enum ArgumentValue {
    /// An expression.
    Expr(Expr),
    /// A tuple of at least two expressions.
    Tuple(Vec<Expr>),
    /// A string as native bytes: characters 0x20 to 0x7E, other bytes as `\u{..}`.
    String(Vec<u8>),
}

/// Returns the source text of a statement.
pub fn print(statement: &Statement) -> String {
    match statement {
        Statement::Assign { target, value, .. } => {
            format!("{} = {}", expr::print(target), expr::print(value))
        }
        Statement::Command {
            name, arguments, ..
        } => {
            let arguments: Vec<String> = arguments
                .iter()
                .map(|argument| {
                    let value = match &argument.value {
                        ArgumentValue::Expr(value) => expr::print(value),
                        ArgumentValue::Tuple(values) => {
                            let values: Vec<String> = values.iter().map(expr::print).collect();
                            format!("({})", values.join(", "))
                        }
                        ArgumentValue::String(bytes) => quote(bytes),
                    };
                    format!("{}={value}", argument.name)
                })
                .collect();
            format!("{name}({})", arguments.join(", "))
        }
        Statement::Request { target, event, .. } => match target {
            RequestTarget::Name(name) => format!("request {name}.{event}"),
            RequestTarget::Expr(value) => format!("request ({}).{event}", expr::print(value)),
        },
        Statement::Keyword { name, .. } => name.clone(),
        Statement::Comment(text) => format!("# {text}"),
    }
}

/// Returns a quoted string for native bytes.
///
/// Characters 0x20 to 0x7E stay characters, `"` and `\` get a backslash,
/// and other bytes are `\u{..}` with the byte value.
fn quote(bytes: &[u8]) -> String {
    let mut out = String::from("\"");
    for byte in bytes {
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7E => out.push(char::from(*byte)),
            other => {
                let _ = write!(out, "\\u{{{other:x}}}");
            }
        }
    }
    out.push('"');
    out
}

/// Returns the native bytes of a string token, or `None` for an invalid escape or character.
///
/// `\u{..}` must give a value from 0 to 255; other characters must be ASCII.
fn unquote(text: &str) -> Option<Vec<u8>> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = Vec::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                '"' => out.push(b'"'),
                '\\' => out.push(b'\\'),
                'u' => {
                    if chars.next()? != '{' {
                        return None;
                    }
                    let digits: String = chars.by_ref().take_while(|c| *c != '}').collect();
                    out.push(u8::from_str_radix(&digits, 16).ok()?);
                }
                _ => return None,
            },
            c if c.is_ascii() => out.push(c as u8),
            _ => return None,
        }
    }
    Some(out)
}

/// Parses a statement line that is not control flow.
pub fn parse(words: &[(&str, Span)], span: &Span) -> Result<Statement, Diagnostic> {
    let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    if let [word] = texts.as_slice() {
        if is_identifier(word) {
            return Ok(Statement::Keyword {
                name: word.to_string(),
                span: span.clone(),
            });
        }
    }
    // `request target.event`; `request.wait()` is a command.
    if texts.first() == Some(&"request") && texts.get(1) != Some(&".") {
        let (Some(event), Some(&".")) = (texts.last(), texts.get(texts.len().saturating_sub(2)))
        else {
            return Err(Diagnostic::error(
                Code::Syntax,
                span.clone(),
                "expected `request target.event`",
            ));
        };
        let target_words = words.get(1..words.len().saturating_sub(2)).unwrap_or(&[]);
        let target = match target_words {
            [(name, _)] if is_identifier(name) => RequestTarget::Name(name.to_string()),
            [(open, _), .., (close, _)] if *open == "(" && *close == ")" => {
                let end = target_words.last().map_or(span.end, |(_, span)| span.end);
                RequestTarget::Expr(expr::parse(target_words, end)?)
            }
            _ => {
                return Err(Diagnostic::error(
                    Code::Syntax,
                    span.clone(),
                    "a request target is a name, `selected`, or an expression in parentheses",
                ))
            }
        };
        return Ok(Statement::Request {
            target,
            event: event.to_string(),
            span: span.clone(),
        });
    }
    // An assignment has `=` outside brackets.
    let mut depth = 0usize;
    let assign = words.iter().position(|(word, _)| {
        match *word {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && *word == "="
    });
    if let Some(position) = assign {
        let left = words.get(..position).unwrap_or(&[]);
        let right = words.get(position + 1..).unwrap_or(&[]);
        let at = words.get(position).map_or(span.end, |(_, span)| span.start);
        return Ok(Statement::Assign {
            target: expr::parse(left, at)?,
            value: expr::parse(right, span.end)?,
        });
    }
    // A command is a dotted name, `(`, the arguments, and `)`.
    let mut position = 0;
    let mut name = String::new();
    while let Some((word, _)) = words.get(position) {
        if !is_identifier(word) {
            break;
        }
        name.push_str(word);
        position += 1;
        if words.get(position).map(|(word, _)| *word) == Some(".") {
            name.push('.');
            position += 1;
        } else {
            break;
        }
    }
    let error = |message: &str| Diagnostic::error(Code::Syntax, span.clone(), message);
    if name.is_empty()
        || words.get(position).map(|(word, _)| *word) != Some("(")
        || words.last().map(|(word, _)| *word) != Some(")")
    {
        return Err(error(
            "expected an assignment `x = value` or a command `group.command(...)`",
        ));
    }
    let inner = words
        .get(position + 1..words.len().saturating_sub(1))
        .unwrap_or(&[]);
    let mut arguments = Vec::new();
    for part in split_commas(inner) {
        let (Some((argument, start)), Some(("=", _))) = (part.first(), part.get(1)) else {
            let at = part.first().map_or(span.clone(), |(_, span)| span.clone());
            return Err(Diagnostic::error(
                Code::Argument,
                at,
                format!("arguments of `{name}` must be named: `name=value`"),
            ));
        };
        let value_words = part.get(2..).unwrap_or(&[]);
        let end = part.last().map_or(span.end, |(_, span)| span.end);
        let value = argument_value(value_words, end)?;
        arguments.push(Argument {
            name: argument.to_string(),
            value,
            span: start.start..end,
        });
    }
    Ok(Statement::Command {
        name,
        arguments,
        span: span.clone(),
    })
}

/// Parses an argument value: a string, a tuple, or an expression.
fn argument_value(words: &[(&str, Span)], end: usize) -> Result<ArgumentValue, Diagnostic> {
    if let [(text, span)] = words {
        if text.starts_with('"') {
            return unquote(text).map(ArgumentValue::String).ok_or_else(|| {
                Diagnostic::error(
                    Code::Syntax,
                    span.clone(),
                    "invalid string; use ASCII characters, `\\\"`, `\\\\`, and `\\u{..}` up to `\\u{ff}`",
                )
            });
        }
    }
    // A tuple is `(` ... `)` with a comma at its top level.
    if words.first().map(|(word, _)| *word) == Some("(")
        && words.last().map(|(word, _)| *word) == Some(")")
    {
        let inner = words.get(1..words.len() - 1).unwrap_or(&[]);
        let parts = split_commas(inner);
        let closes_at_end = {
            let mut depth = 0usize;
            words.iter().enumerate().all(|(index, (word, _))| {
                match *word {
                    "(" => depth += 1,
                    ")" => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth > 0 || index + 1 == words.len()
            })
        };
        if closes_at_end && (parts.len() > 1 || inner.is_empty()) {
            let mut values = Vec::new();
            for part in parts {
                let part_end = part.last().map_or(end, |(_, span)| span.end);
                values.push(expr::parse(part, part_end)?);
            }
            return Ok(ArgumentValue::Tuple(values));
        }
    }
    Ok(ArgumentValue::Expr(expr::parse(words, end)?))
}

/// Splits tokens at the commas outside brackets; no tokens give no parts.
fn split_commas<'a, 'b>(words: &'b [(&'a str, Span)]) -> Vec<&'b [(&'a str, Span)]> {
    let mut parts = Vec::new();
    if words.is_empty() {
        return parts;
    }
    let mut depth = 0usize;
    let mut start = 0;
    for (index, (word, _)) in words.iter().enumerate() {
        match *word {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            "," if depth == 0 => {
                parts.push(words.get(start..index).unwrap_or(&[]));
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(words.get(start..).unwrap_or(&[]));
    parts
}
