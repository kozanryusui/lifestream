//! Parses declaration lines into their parts.
//!
//! The declaration forms of all languages share one shape:
//!
//! | Form | Example |
//! | --- | --- |
//! | Variable | `.var phase: u8 at local[8]`, `.var low: u8 at bank1[0] alias game_moment` |
//! | Wide variable | `.var reward: u32 at (temp[8], 0)` |
//! | Flag | `.flag enraged at local[9] bit 0`, `.flag lift_moving at lift_state bit 2` |
//! | Status | `.status charge: u32 at status[0x38]`, `.status grabbed: bit at status[0x34] bit 0` |
//! | Constant | `.const limit = 100` |
//!
//! [`parse`] checks the shape. Each language checks the keywords, areas,
//! and types it allows.

use super::expr::parse_integer;
use super::{is_identifier, Line, SyntaxFile};
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

/// Describes where a declaration places its memory.
#[derive(Clone, Debug)]
pub enum Place {
    /// An area and a byte index, such as `local[8]`.
    Indexed {
        /// Area name, such as `local` or `bank1`.
        area: String,
        /// Byte index in the area.
        index: i64,
    },
    /// Another declared name, for a flag of a variable.
    Name(String),
    /// The parts of a wide variable, least significant first.
    Parts(Vec<Part>),
}

/// Describes a part of a wide variable.
#[derive(Clone, Debug)]
pub enum Part {
    /// An area and a byte index, such as `temp[8]`.
    Indexed {
        /// Area name.
        area: String,
        /// Byte index in the area.
        index: i64,
    },
    /// Literal part value of a wide variable declaration.
    Constant(i64),
}

/// Describes a declaration line.
#[derive(Clone, Debug)]
pub struct Declaration {
    /// Keyword after the dot: `var`, `flag`, `status`, or `const`.
    pub keyword: String,
    /// Declared name.
    pub name: String,
    /// Type after `:`, such as `u8`; `None` when the form has no type.
    pub width: Option<String>,
    /// Location after `at`; `None` for a constant.
    pub place: Option<Place>,
    /// Bit number after `bit`.
    pub bit: Option<i64>,
    /// Name after `alias`.
    pub alias: Option<String>,
    /// Value of a constant.
    pub value: Option<i64>,
    /// Byte range of the line.
    pub span: Span,
}

/// Parses a declaration line of `file`.
pub fn parse(file: &SyntaxFile, text: &str, line: &Line) -> Result<Declaration, Diagnostic> {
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
    let mut reader = Reader {
        tokens: &tokens,
        position: 0,
        line: line.span.clone(),
    };
    reader.expect(".")?;
    let keyword = reader.identifier("a declaration keyword")?;
    let name = reader.identifier("a name")?;
    let mut declaration = Declaration {
        keyword: keyword.clone(),
        name,
        width: None,
        place: None,
        bit: None,
        alias: None,
        value: None,
        span: line.span.clone(),
    };
    if keyword == "const" || reader.peek() == Some("=") {
        if reader.peek() == Some(":") {
            reader.position += 1;
            declaration.width = Some(reader.identifier("a type")?);
        }
        reader.expect("=")?;
        declaration.value = Some(reader.integer()?);
        reader.end()?;
        return Ok(declaration);
    }
    if reader.peek() == Some(":") {
        reader.position += 1;
        declaration.width = Some(reader.identifier("a type")?);
    }
    reader.expect("at")?;
    if reader.peek() == Some("(") {
        reader.position += 1;
        let mut parts = Vec::new();
        loop {
            match reader.peek() {
                Some(word) if is_identifier(word) => {
                    let area = reader.identifier("a memory area")?;
                    reader.expect("[")?;
                    let index = reader.integer()?;
                    reader.expect("]")?;
                    parts.push(Part::Indexed { area, index });
                }
                _ => parts.push(Part::Constant(reader.integer()?)),
            }
            match reader.peek() {
                Some(",") => reader.position += 1,
                _ => break,
            }
        }
        reader.expect(")")?;
        declaration.place = Some(Place::Parts(parts));
        reader.end()?;
        return Ok(declaration);
    }
    let area = reader.identifier("a memory area or a name")?;
    declaration.place = Some(match reader.peek() {
        Some("[") => {
            reader.position += 1;
            let index = reader.integer()?;
            reader.expect("]")?;
            Place::Indexed { area, index }
        }
        _ => Place::Name(area),
    });
    if reader.peek() == Some("bit") {
        reader.position += 1;
        declaration.bit = Some(reader.integer()?);
    }
    if reader.peek() == Some("alias") {
        reader.position += 1;
        declaration.alias = Some(reader.identifier("a name")?);
    }
    reader.end()?;
    Ok(declaration)
}

/// Reads the parts of a declaration from its tokens.
struct Reader<'a> {
    /// Token texts and ranges.
    tokens: &'a [(&'a str, Span)],
    /// Index of the next token.
    position: usize,
    /// Byte range of the line.
    line: Span,
}

impl Reader<'_> {
    /// Returns the text of the next token.
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(|(text, _)| *text)
    }

    /// Returns an `L002` diagnostic at the next token.
    fn error(&self, message: &str) -> Diagnostic {
        let span = self
            .tokens
            .get(self.position)
            .map_or(self.line.end..self.line.end, |(_, span)| span.clone());
        Diagnostic::error(Code::Syntax, span, message)
    }

    /// Reads the expected token.
    fn expect(&mut self, text: &str) -> Result<(), Diagnostic> {
        match self.peek() {
            Some(found) if found == text => {
                self.position += 1;
                Ok(())
            }
            _ => Err(self.error(&format!("expected `{text}`"))),
        }
    }

    /// Reads a name.
    fn identifier(&mut self, what: &str) -> Result<String, Diagnostic> {
        match self.peek().map(str::to_string) {
            Some(word) if is_identifier(&word) => {
                self.position += 1;
                Ok(word)
            }
            _ => Err(self.error(&format!("expected {what}"))),
        }
    }

    /// Reads an integer, possibly negative.
    fn integer(&mut self) -> Result<i64, Diagnostic> {
        let negative = self.peek() == Some("-");
        if negative {
            self.position += 1;
        }
        let value = self
            .peek()
            .and_then(parse_integer)
            .ok_or_else(|| self.error("expected a number"))?;
        self.position += 1;
        Ok(if negative { -value } else { value })
    }

    /// Checks that no token is left.
    fn end(&self) -> Result<(), Diagnostic> {
        match self.peek() {
            None => Ok(()),
            Some(_) => Err(self.error("unexpected text after the declaration")),
        }
    }
}
