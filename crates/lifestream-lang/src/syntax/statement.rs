//! Parses statement lines into keywords and calls with argument values.
//!
//! A statement is either a bare keyword, such as `end` or `hold`, or a call
//! `group.command(name=value, ...)`. Argument values are integers
//! (decimal, `0x` hexadecimal, or negative), names, strings, tuples, and
//! calls such as `rgb8(1, 2, 3)`. The language modules add other statement
//! forms as their phases need them.

use super::{is_identifier, Line, SyntaxFile};
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

/// Describes an argument value.
#[derive(Clone, Debug)]
pub enum Value {
    /// An integer literal.
    Integer(i64),
    /// A name, possibly dotted, such as `confirm` or `gu0_model.anim_3`.
    Name(String),
    /// A string literal without its quotes, with escapes resolved.
    String(String),
    /// A decimal fraction such as `0.5`, as written.
    Decimal(String),
    /// A tuple `(a, b, ...)`.
    Tuple(Vec<Value>),
    /// A record `(name=value, ...)`.
    Record(Vec<Argument>),
    /// A call `name(arguments)` inside an argument.
    Call {
        /// Called name.
        name: String,
        /// Arguments of the call.
        arguments: Vec<Argument>,
    },
}

/// Describes a call argument.
#[derive(Clone, Debug)]
pub struct Argument {
    /// Argument name; `None` for a positional argument.
    pub name: Option<String>,
    /// Argument value.
    pub value: Value,
    /// Byte range of the argument.
    pub span: Span,
}

/// Describes a statement line.
#[derive(Debug)]
pub enum Statement {
    /// A bare keyword such as `end`.
    Keyword {
        /// The keyword.
        name: String,
        /// Byte range of the keyword.
        span: Span,
    },
    /// A call such as `wait(updates=30)`.
    Call {
        /// The dotted command name.
        name: String,
        /// Byte range of the name.
        name_span: Span,
        /// The arguments in source order.
        arguments: Vec<Argument>,
        /// Byte range of the statement.
        span: Span,
    },
}

/// Parses a statement line of `file`.
pub fn parse_statement(
    file: &SyntaxFile,
    text: &str,
    line: &Line,
) -> Result<Statement, Diagnostic> {
    let tokens: Vec<(&str, Span)> = line
        .tokens
        .iter()
        .filter_map(|index| file.tokens.get(*index))
        .map(|token| {
            (
                text.get(token.span.clone()).unwrap_or(""),
                token.span.clone(),
            )
        })
        .collect();
    parse_words(&tokens, &line.span)
}

/// Parses a statement from the tokens of its line; `span` is the line.
pub fn parse_words(tokens: &[(&str, Span)], span: &Span) -> Result<Statement, Diagnostic> {
    let mut parser = Parser {
        tokens,
        position: 0,
    };
    let (name, name_span) = parser
        .dotted_name()
        .ok_or_else(|| Diagnostic::error(Code::Syntax, span.clone(), "expected a statement"))?;
    if parser.at_end() {
        return Ok(Statement::Keyword {
            name,
            span: name_span,
        });
    }
    if parser.peek() != Some("(") {
        return Err(parser.error("expected `(` after the command name"));
    }
    let arguments = parser.arguments()?;
    if !parser.at_end() {
        return Err(parser.error("unexpected text after the call"));
    }
    Ok(Statement::Call {
        name,
        name_span,
        arguments,
        span: span.clone(),
    })
}

/// Reads values from the tokens of a line.
struct Parser<'a> {
    /// Token texts and ranges of the line.
    tokens: &'a [(&'a str, Span)],
    /// Index of the next token.
    position: usize,
}

impl Parser<'_> {
    /// Returns the text of the next token.
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(|(text, _)| *text)
    }

    /// Returns the text of the token after the next one.
    fn peek_second(&self) -> Option<&str> {
        self.tokens.get(self.position + 1).map(|(text, _)| *text)
    }

    /// Returns whether all tokens are read.
    fn at_end(&self) -> bool {
        self.position >= self.tokens.len()
    }

    /// Returns the range of the next token, or the end of the line.
    fn span(&self) -> Span {
        match self.tokens.get(self.position) {
            Some((_, span)) => span.clone(),
            None => self
                .tokens
                .last()
                .map_or(0..0, |(_, span)| span.end..span.end),
        }
    }

    /// Returns an `L002` diagnostic at the next token.
    fn error(&self, message: &str) -> Diagnostic {
        Diagnostic::error(Code::Syntax, self.span(), message)
    }

    /// Reads the expected token or reports it missing.
    fn expect(&mut self, text: &str) -> Result<(), Diagnostic> {
        match self.peek() {
            Some(found) if found == text => {
                self.position += 1;
                Ok(())
            }
            _ => Err(self.error(&format!("expected `{text}`"))),
        }
    }

    /// Reads a dotted name such as `dialog.show`.
    fn dotted_name(&mut self) -> Option<(String, Span)> {
        let start = self.span().start;
        let mut name = String::new();
        loop {
            let (text, span) = self.tokens.get(self.position)?;
            if !is_identifier(text) {
                return None;
            }
            name.push_str(text);
            self.position += 1;
            let end = span.end;
            if self.peek() == Some(".") && self.peek_second().is_some_and(is_identifier) {
                name.push('.');
                self.position += 1;
            } else {
                return Some((name, start..end));
            }
        }
    }

    /// Reads a parenthesized argument list.
    fn arguments(&mut self) -> Result<Vec<Argument>, Diagnostic> {
        self.expect("(")?;
        let mut arguments = Vec::new();
        if self.peek() == Some(")") {
            self.position += 1;
            return Ok(arguments);
        }
        loop {
            let start = self.span().start;
            let name = match (self.peek(), self.peek_second()) {
                (Some(name), Some("=")) if is_identifier(name) => {
                    let name = name.to_string();
                    self.position += 2;
                    Some(name)
                }
                _ => None,
            };
            let value = self.value()?;
            let end = self
                .tokens
                .get(self.position.saturating_sub(1))
                .map_or(start, |(_, span)| span.end);
            arguments.push(Argument {
                name,
                value,
                span: start..end,
            });
            match self.peek() {
                Some(",") => self.position += 1,
                Some(")") => {
                    self.position += 1;
                    return Ok(arguments);
                }
                _ => return Err(self.error("expected `,` or `)`")),
            }
        }
    }

    /// Reads an argument value.
    fn value(&mut self) -> Result<Value, Diagnostic> {
        match self.peek() {
            Some("-") => {
                self.position += 1;
                match self.value()? {
                    Value::Integer(value) => Ok(Value::Integer(-value)),
                    _ => Err(self.error("expected a number after `-`")),
                }
            }
            Some("(") => {
                // A record starts with `name=`.
                if self.tokens.get(self.position + 2).map(|(text, _)| *text) == Some("=")
                    && self.peek_second().is_some_and(is_identifier)
                {
                    return Ok(Value::Record(self.arguments()?));
                }
                self.position += 1;
                let mut items = Vec::new();
                if self.peek() == Some(")") {
                    self.position += 1;
                    return Ok(Value::Tuple(items));
                }
                loop {
                    items.push(self.value()?);
                    match self.peek() {
                        Some(",") => self.position += 1,
                        Some(")") => {
                            self.position += 1;
                            return Ok(Value::Tuple(items));
                        }
                        _ => return Err(self.error("expected `,` or `)`")),
                    }
                }
            }
            Some(text) if text.starts_with('"') => {
                let value = unquote(text);
                self.position += 1;
                Ok(Value::String(value))
            }
            Some(text) if text.starts_with(|c: char| c.is_ascii_digit()) => {
                let text = text.to_string();
                // A decimal is a number, `.`, and a number without spaces.
                if let (Some("."), Some((fraction, fraction_span)), Some((_, span))) = (
                    self.peek_second(),
                    self.tokens.get(self.position + 2),
                    self.tokens.get(self.position),
                ) {
                    let dot_end = self
                        .tokens
                        .get(self.position + 1)
                        .map_or(0, |(_, dot)| dot.end);
                    if fraction.chars().all(|c| c.is_ascii_digit())
                        && dot_end == fraction_span.start
                        && span.end + 1 == dot_end
                    {
                        let decimal = format!("{text}.{fraction}");
                        self.position += 3;
                        return Ok(Value::Decimal(decimal));
                    }
                }
                let value = parse_integer(&text).ok_or_else(|| self.error("invalid number"))?;
                self.position += 1;
                Ok(Value::Integer(value))
            }
            Some(text) if is_identifier(text) => {
                let (mut name, _) = self
                    .dotted_name()
                    .ok_or_else(|| self.error("expected a name"))?;
                // An index such as `party[1]`, optionally followed by members.
                if self.peek() == Some("[") {
                    self.position += 1;
                    let index = self
                        .peek()
                        .and_then(parse_integer)
                        .ok_or_else(|| self.error("expected an index"))?;
                    self.position += 1;
                    self.expect("]")?;
                    name = format!("{name}[{index}]");
                    while self.peek() == Some(".") && self.peek_second().is_some_and(is_identifier)
                    {
                        self.position += 1;
                        let (member, _) = self
                            .dotted_name()
                            .ok_or_else(|| self.error("expected a name"))?;
                        name = format!("{name}.{member}");
                    }
                }
                if self.peek() == Some("(") {
                    let arguments = self.arguments()?;
                    return Ok(Value::Call { name, arguments });
                }
                Ok(Value::Name(name))
            }
            _ => Err(self.error("expected a value")),
        }
    }
}

/// Returns the value of a decimal or `0x` hexadecimal integer.
fn parse_integer(text: &str) -> Option<i64> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

/// Returns a string literal without quotes, with `\"` and `\\` resolved.
pub(crate) fn unquote(text: &str) -> String {
    let inner = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            other => out.push(other),
        }
    }
    out
}
