//! Parses and prints the expressions of the world and battle AI languages.
//!
//! The syntax and precedence follow `doc/languages/COMMON.md`:
//!
//! | Level | Operators | Associativity |
//! | --- | --- | --- |
//! | 1 | Call `f(a, b)`, member `a.b`, parentheses | |
//! | 2 | Unary `-`, `not`, `~` | Right |
//! | 3 | `*`, `/`, `%` | Left |
//! | 4 | `+`, `-` | Left |
//! | 5 | `<<`, `>>` | Left |
//! | 6 | `<`, `>`, `<=`, `>=` | Left |
//! | 7 | `==`, `!=` | Left |
//! | 8 | `&` | Left |
//! | 9 | `\|` | Left |
//! | 10 | `and` | Left |
//! | 11 | `or` | Left |
//!
//! The parser accepts every operator of the table; each language rejects
//! the operators it does not have. [`print()`] writes the parentheses that the
//! table needs and no others, so printing a parsed expression and parsing it
//! again gives the same tree.

use super::is_identifier;
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

/// Lists the binary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Modulo,
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `<<`
    ShiftLeft,
    /// `>>`
    ShiftRight,
    /// `<`
    Less,
    /// `>`
    Greater,
    /// `<=`
    LessOrEqual,
    /// `>=`
    GreaterOrEqual,
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `and`: logical conjunction at precedence level 10.
    And,
    /// `or`: logical disjunction at precedence level 11.
    Or,
}

/// Lists the binary operators with their source text and precedence level.
const BINARY: [(BinaryOp, &str, u8); 17] = [
    (BinaryOp::Multiply, "*", 3),
    (BinaryOp::Divide, "/", 3),
    (BinaryOp::Modulo, "%", 3),
    (BinaryOp::Add, "+", 4),
    (BinaryOp::Subtract, "-", 4),
    (BinaryOp::ShiftLeft, "<<", 5),
    (BinaryOp::ShiftRight, ">>", 5),
    (BinaryOp::Less, "<", 6),
    (BinaryOp::Greater, ">", 6),
    (BinaryOp::LessOrEqual, "<=", 6),
    (BinaryOp::GreaterOrEqual, ">=", 6),
    (BinaryOp::Equal, "==", 7),
    (BinaryOp::NotEqual, "!=", 7),
    (BinaryOp::BitAnd, "&", 8),
    (BinaryOp::BitOr, "|", 9),
    (BinaryOp::And, "and", 10),
    (BinaryOp::Or, "or", 11),
];

impl BinaryOp {
    /// Returns the source text and precedence level of the operator.
    fn info(&self) -> (&'static str, u8) {
        BINARY
            .iter()
            .find(|(op, _, _)| op == self)
            .map_or(("?", 11), |(_, text, level)| (*text, *level))
    }

    /// Returns the source text of the operator.
    pub fn text(&self) -> &'static str {
        self.info().0
    }
}

/// Lists the unary operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-`
    Negate,
    /// `not`: logical negation of the operand.
    Not,
    /// `~`
    BitNot,
}

/// Describes an expression and its source range.
#[derive(Clone, Debug)]
pub struct Expr {
    /// Form of the expression.
    pub kind: ExprKind,
    /// Byte range of the expression; `0..0` for generated expressions.
    pub span: Span,
}

/// Lists the forms of an expression.
#[derive(Clone, Debug)]
pub enum ExprKind {
    /// An integer literal, possibly negative.
    Integer(i64),
    /// `true` or `false`.
    Bool(bool),
    /// Identifier that the names of the language resolve.
    Name(String),
    /// A member `base.field`.
    Member {
        /// Expression before the dot.
        base: Box<Expr>,
        /// Name after the dot.
        field: String,
    },
    /// A function call `name(arguments)`.
    Call {
        /// Function name.
        name: String,
        /// Arguments in source order.
        arguments: Vec<Expr>,
    },
    /// A unary operation.
    Unary {
        /// Operator.
        op: UnaryOp,
        operand: Box<Expr>,
    },
    /// A binary operation.
    Binary {
        /// Operator.
        op: BinaryOp,
        /// Left operand, evaluated first.
        left: Box<Expr>,
        /// Right operand.
        right: Box<Expr>,
    },
}

impl Expr {
    /// Returns an expression without a source range.
    pub fn new(kind: ExprKind) -> Self {
        Self { kind, span: 0..0 }
    }

    /// Returns the precedence level of the outermost operator; 1 for atoms.
    fn level(&self) -> u8 {
        match &self.kind {
            ExprKind::Integer(value) if *value < 0 => 2,
            ExprKind::Unary { .. } => 2,
            ExprKind::Binary { op, .. } => op.info().1,
            _ => 1,
        }
    }
}

/// Returns the source text of an expression with the parentheses that precedence needs.
pub fn print(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Integer(value) => value.to_string(),
        ExprKind::Bool(value) => value.to_string(),
        ExprKind::Name(name) => name.clone(),
        ExprKind::Member { base, field } => format!("{}.{field}", wrap(base, 1)),
        ExprKind::Call { name, arguments } => {
            let arguments: Vec<String> = arguments.iter().map(print).collect();
            format!("{name}({})", arguments.join(", "))
        }
        ExprKind::Unary { op, operand } => {
            let prefix = match op {
                UnaryOp::Negate => "-",
                UnaryOp::Not => "not ",
                UnaryOp::BitNot => "~",
            };
            format!("{prefix}{}", wrap(operand, 2))
        }
        ExprKind::Binary { op, left, right } => {
            let (text, level) = op.info();
            // Left associativity: a right operand at the same level needs parentheses.
            format!(
                "{} {text} {}",
                wrap(left, level),
                wrap(right, level.saturating_sub(1))
            )
        }
    }
}

/// Returns the text of an operand, in parentheses when it binds looser than `limit`.
fn wrap(expr: &Expr, limit: u8) -> String {
    match expr.level() > limit {
        true => format!("({})", print(expr)),
        false => print(expr),
    }
}

/// Parses the tokens of `tokens` as an expression that uses all of them.
///
/// `end` is the byte offset after the last token, for diagnostics at the end.
pub fn parse(tokens: &[(&str, Span)], end: usize) -> Result<Expr, Diagnostic> {
    let mut parser = Parser {
        tokens,
        position: 0,
        end,
    };
    let expr = parser.expression(11)?;
    match parser.peek() {
        None => Ok(expr),
        Some(_) => Err(parser.error("unexpected text after the expression")),
    }
}

/// Reads an expression from a token slice.
struct Parser<'a> {
    /// Token texts and ranges.
    tokens: &'a [(&'a str, Span)],
    /// Index of the next token.
    position: usize,
    /// Byte offset after the last token.
    end: usize,
}

impl Parser<'_> {
    /// Returns the text of the next token.
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.position).map(|(text, _)| *text)
    }

    /// Returns the range of the next token, or the end of the slice.
    fn span(&self) -> Span {
        self.tokens
            .get(self.position)
            .map_or(self.end..self.end, |(_, span)| span.clone())
    }

    /// Returns the end offset of the token before the next one.
    fn last_end(&self) -> usize {
        self.position
            .checked_sub(1)
            .and_then(|index| self.tokens.get(index))
            .map_or(self.end, |(_, span)| span.end)
    }

    /// Returns an `L002` diagnostic at the next token.
    fn error(&self, message: &str) -> Diagnostic {
        Diagnostic::error(Code::Syntax, self.span(), message)
    }

    /// Reads an expression whose operators bind at level `limit` or tighter.
    fn expression(&mut self, limit: u8) -> Result<Expr, Diagnostic> {
        if limit <= 2 {
            return self.unary();
        }
        let mut left = self.expression(limit - 1)?;
        loop {
            let Some((op, _, _)) = BINARY
                .iter()
                .find(|(_, text, level)| *level == limit && self.peek() == Some(*text))
            else {
                return Ok(left);
            };
            self.position += 1;
            let right = self.expression(limit - 1)?;
            let span = left.span.start..right.span.end;
            left = Expr {
                kind: ExprKind::Binary {
                    op: *op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
    }

    /// Reads a unary operation or a postfix expression.
    fn unary(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.span().start;
        let op = match self.peek() {
            Some("-") => UnaryOp::Negate,
            Some("not") => UnaryOp::Not,
            Some("~") => UnaryOp::BitNot,
            _ => return self.postfix(),
        };
        self.position += 1;
        let operand = self.unary()?;
        let span = start..operand.span.end;
        // A minus before a number above 0 is a negative literal; `-0` stays a negation.
        if let (UnaryOp::Negate, ExprKind::Integer(value)) = (&op, &operand.kind) {
            if *value > 0 {
                return Ok(Expr {
                    kind: ExprKind::Integer(-value),
                    span,
                });
            }
        }
        Ok(Expr {
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            span,
        })
    }

    /// Reads an atom followed by members.
    fn postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.atom()?;
        while self.peek() == Some(".") {
            self.position += 1;
            match self.peek() {
                Some(field) if is_identifier(field) => {
                    let field = field.to_string();
                    self.position += 1;
                    let span = expr.span.start..self.last_end();
                    expr = Expr {
                        kind: ExprKind::Member {
                            base: Box::new(expr),
                            field,
                        },
                        span,
                    };
                }
                _ => return Err(self.error("expected a name after `.`")),
            }
        }
        Ok(expr)
    }

    /// Reads a literal, a name, a call, or an expression in parentheses.
    fn atom(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.span();
        let Some(text) = self.peek() else {
            return Err(self.error("expected an expression"));
        };
        if text == "(" {
            self.position += 1;
            let inner = self.expression(11)?;
            if self.peek() != Some(")") {
                return Err(self.error("expected `)`"));
            }
            self.position += 1;
            return Ok(Expr {
                kind: inner.kind,
                span: span.start..self.last_end(),
            });
        }
        if text.starts_with(|c: char| c.is_ascii_digit()) {
            let value = parse_integer(text).ok_or_else(|| self.error("invalid number"))?;
            self.position += 1;
            return Ok(Expr {
                kind: ExprKind::Integer(value),
                span,
            });
        }
        if !is_identifier(text) {
            return Err(self.error("expected an expression"));
        }
        let name = text.to_string();
        self.position += 1;
        let kind = match name.as_str() {
            "true" => ExprKind::Bool(true),
            "false" => ExprKind::Bool(false),
            _ if self.peek() == Some("(") => {
                self.position += 1;
                let mut arguments = Vec::new();
                if self.peek() == Some(")") {
                    self.position += 1;
                } else {
                    loop {
                        arguments.push(self.expression(11)?);
                        match self.peek() {
                            Some(",") => self.position += 1,
                            Some(")") => {
                                self.position += 1;
                                break;
                            }
                            _ => return Err(self.error("expected `,` or `)`")),
                        }
                    }
                }
                ExprKind::Call { name, arguments }
            }
            _ => ExprKind::Name(name),
        };
        Ok(Expr {
            kind,
            span: span.start..self.last_end(),
        })
    }
}

/// Returns the value of a decimal or `0x` hexadecimal integer with optional `_` separators.
///
/// A `_` cannot start or end the digits.
pub fn parse_integer(text: &str) -> Option<i64> {
    let (digits, radix) = match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => (hex, 16),
        None => (text, 10),
    };
    if digits.starts_with('_') || digits.ends_with('_') {
        return None;
    }
    i64::from_str_radix(&digits.replace('_', ""), radix).ok()
}
