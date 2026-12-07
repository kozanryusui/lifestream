//! Holds the statements and conditions of field scripts.
//!
//! | Statement | Form |
//! | --- | --- |
//! | Command | `group.command(name=value, ...)` |
//! | Request | `request(entity.entry, priority=N)`, also `start` and `call`; `party[n].entry`; `entityN` names the entity with index `N` |
//! | Assignment | `x = v`, `x += v wrap`, `x -= v clamp`, `x *= v`, ... |
//! | Step | `x++ wrap`, `x-- clamp`, `x++ clamp_high` |
//! | Bit | `set f`, `clear f`, `set bits[3]` |
//! | `nop`, `loop @L` | Keyword statements |
//!
//! | Condition | Form |
//! | --- | --- |
//! | Comparison | `a == b`, `a != b`, `a < b`, `a > b`, `a <= b`, `a >= b`, `a & b`, `a ^ b`, `a \| b` |
//! | Bit test | `flag`, `not flag`, `bits[3]`, `not bits[3]` |
//! | Party | `party contains Aerith`, `roster contains Aerith` |
//! | Buttons | `key confirm held`, `key (confirm, cancel) pressed`, `released` |

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::expr::parse_integer;
use crate::syntax::is_identifier;
use crate::syntax::statement::{parse_words, Argument, Statement as SyntaxStatement, Value};

/// Lists the request statements: `request`, `start`, `call`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestKind {
    /// Tries once and continues.
    Request,
    /// Tries until accepted, then continues.
    Start,
    /// Tries until accepted, then waits for the entry to return.
    Call,
}

/// Lists the overflow modes of arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overflow {
    /// `wrap`: wraps around the type range; native `PLUS`, `MINUS`, `INC`, `DEC`.
    Wrap,
    /// `clamp`: stops at 255 or 0 on `u8` targets; native `PLUS!`, `MINUS!`.
    Clamp,
    /// `clamp_high`: stops at 32767 on `i16` targets and wraps below -32768.
    ClampHigh,
}

/// Lists the assignment operators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    /// `=`
    Set,
    /// `+=`
    Add,
    /// `-=`
    Subtract,
    /// `*=`
    Multiply,
    /// `/=`
    Divide,
    /// `%=`
    Modulo,
    /// `&=`
    And,
    /// `|=`
    Or,
    /// `^=`
    Xor,
}

/// Lists the assignment operators with their source text.
const ASSIGN_OPS: [(AssignOp, &str); 9] = [
    (AssignOp::Set, "="),
    (AssignOp::Add, "+="),
    (AssignOp::Subtract, "-="),
    (AssignOp::Multiply, "*="),
    (AssignOp::Divide, "/="),
    (AssignOp::Modulo, "%="),
    (AssignOp::And, "&="),
    (AssignOp::Or, "|="),
    (AssignOp::Xor, "^="),
];

/// Describes a value of an assignment or comparison: a literal or a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    /// Integer literal of the source.
    Integer(i64),
    /// A variable or constant.
    Name(String),
}

/// Describes a bit: a flag, or a bit of a variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BitRef {
    /// A flag name.
    Flag(String),
    /// Bit `bit` of the variable `name`: `name[bit]`.
    Index {
        /// Variable name.
        name: String,
        /// Bit number, 0 to 7, or a variable or constant that holds it.
        bit: Operand,
    },
}

/// Describes a field statement that is not control flow.
#[derive(Clone, Debug)]
pub enum Statement {
    /// Command call: a dotted command name with its arguments.
    Command {
        /// Dotted command name.
        name: String,
        /// Arguments in source order.
        arguments: Vec<Argument>,
        /// Byte range of the statement.
        span: Span,
    },
    /// `request`, `start`, or `call`.
    Request {
        /// Statement.
        kind: RequestKind,
        /// Entity name, or `party[n]`.
        target: String,
        /// Entry name.
        entry: String,
        /// Priority, 0 to 7.
        priority: i64,
        /// Byte range of the statement.
        span: Span,
    },
    /// `x op v [overflow]`.
    Assign {
        /// Variable.
        target: String,
        /// Operator.
        op: AssignOp,
        /// Value.
        value: Operand,
        /// Overflow mode.
        overflow: Option<Overflow>,
        /// Byte range of the statement.
        span: Span,
    },
    /// `x++ mode` or `x-- mode`.
    Step {
        /// Variable.
        target: String,
        /// Whether the step adds 1.
        increment: bool,
        /// Overflow mode.
        overflow: Overflow,
        /// Byte range of the statement.
        span: Span,
    },
    /// `set f` or `clear f`.
    Bit {
        /// Whether the bit is set.
        set: bool,
        /// The bit.
        target: BitRef,
        /// Byte range of the statement.
        span: Span,
    },
    /// `nop`: the native no-op instruction.
    Nop,
    /// `loop @L`: a backward jump that ends the turn.
    LoopTo {
        /// Label name without `@`.
        label: String,
        /// Byte range of the statement.
        span: Span,
    },
}

/// Lists the comparison operators of conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareOp {
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `>`
    Greater,
    /// `<`
    Less,
    /// `>=`
    GreaterOrEqual,
    /// `<=`
    LessOrEqual,
    /// `&`
    And,
    /// `^`
    Xor,
    /// `|`
    Or,
}

/// Lists the comparison operators with their source text, in native order 0 to 8.
pub const COMPARE_OPS: [(CompareOp, &str); 9] = [
    (CompareOp::Equal, "=="),
    (CompareOp::NotEqual, "!="),
    (CompareOp::Greater, ">"),
    (CompareOp::Less, "<"),
    (CompareOp::GreaterOrEqual, ">="),
    (CompareOp::LessOrEqual, "<="),
    (CompareOp::And, "&"),
    (CompareOp::Xor, "^"),
    (CompareOp::Or, "|"),
];

/// Lists the button test modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyMode {
    /// `held`: the button is down in this frame; native `IFKEY`.
    Held,
    /// `pressed`: the button went down in this frame; native `IFKEYON`.
    Pressed,
    /// `released`: the button went up in this frame; native `IFKEYOFF`.
    Released,
}

/// Describes a field condition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Condition {
    /// A comparison.
    Compare {
        /// Left operand.
        left: Operand,
        /// Operator.
        op: CompareOp,
        /// Right operand.
        right: Operand,
    },
    /// A bit test.
    Bit {
        /// Whether the test is true when the bit is clear.
        negated: bool,
        /// The bit.
        target: BitRef,
    },
    /// `party contains NAME`.
    Party(String),
    /// `roster contains NAME`.
    Roster(String),
    /// A button test.
    Key {
        /// Button names.
        buttons: Vec<String>,
        /// Test mode.
        mode: KeyMode,
    },
}

/// Returns the source text of an operand.
fn operand_text(operand: &Operand) -> String {
    match operand {
        Operand::Integer(value) => value.to_string(),
        Operand::Name(name) => name.clone(),
    }
}

/// Returns the source text of a bit.
fn bit_text(target: &BitRef) -> String {
    match target {
        BitRef::Flag(name) => name.clone(),
        BitRef::Index { name, bit } => format!("{name}[{}]", operand_text(bit)),
    }
}

/// Returns the source text of an overflow mode.
fn overflow_text(overflow: &Overflow) -> &'static str {
    match overflow {
        Overflow::Wrap => "wrap",
        Overflow::Clamp => "clamp",
        Overflow::ClampHigh => "clamp_high",
    }
}

/// Returns the source text of an argument value.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Integer(number) => number.to_string(),
        Value::Decimal(text) => text.clone(),
        Value::Name(name) => name.clone(),
        Value::String(text) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        Value::Tuple(items) => {
            let items: Vec<String> = items.iter().map(value_text).collect();
            format!("({})", items.join(", "))
        }
        Value::Record(fields) => format!("({})", arguments_text(fields)),
        Value::Call { name, arguments } => format!("{name}({})", arguments_text(arguments)),
    }
}

/// Returns the source text of arguments, named or positional.
fn arguments_text(arguments: &[Argument]) -> String {
    arguments
        .iter()
        .map(|argument| match &argument.name {
            Some(name) => format!("{name}={}", value_text(&argument.value)),
            None => value_text(&argument.value),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the source text of a statement.
pub fn print(statement: &Statement) -> String {
    match statement {
        Statement::Command {
            name, arguments, ..
        } => format!("{name}({})", arguments_text(arguments)),
        Statement::Request {
            kind,
            target,
            entry,
            priority,
            ..
        } => {
            let keyword = match kind {
                RequestKind::Request => "request",
                RequestKind::Start => "start",
                RequestKind::Call => "call",
            };
            format!("{keyword}({target}.{entry}, priority={priority})")
        }
        Statement::Assign {
            target,
            op,
            value,
            overflow,
            ..
        } => {
            let symbol = ASSIGN_OPS
                .iter()
                .find(|(known, _)| known == op)
                .map_or("=", |(_, text)| *text);
            match overflow {
                Some(overflow) => format!(
                    "{target} {symbol} {} {}",
                    operand_text(value),
                    overflow_text(overflow)
                ),
                None => format!("{target} {symbol} {}", operand_text(value)),
            }
        }
        Statement::Step {
            target,
            increment,
            overflow,
            ..
        } => format!(
            "{target}{} {}",
            if *increment { "++" } else { "--" },
            overflow_text(overflow)
        ),
        Statement::Bit { set, target, .. } => {
            format!(
                "{} {}",
                if *set { "set" } else { "clear" },
                bit_text(target)
            )
        }
        Statement::Nop => "nop".to_string(),
        Statement::LoopTo { label, .. } => format!("loop @{label}"),
    }
}

/// Returns the source text of a condition.
pub fn print_condition(condition: &Condition) -> String {
    match condition {
        Condition::Compare { left, op, right } => {
            let symbol = COMPARE_OPS
                .iter()
                .find(|(known, _)| known == op)
                .map_or("==", |(_, text)| *text);
            format!("{} {symbol} {}", operand_text(left), operand_text(right))
        }
        Condition::Bit { negated, target } => match negated {
            true => format!("not {}", bit_text(target)),
            false => bit_text(target),
        },
        Condition::Party(name) => format!("party contains {name}"),
        Condition::Roster(name) => format!("roster contains {name}"),
        Condition::Key { buttons, mode } => {
            let buttons = match buttons.as_slice() {
                [button] => button.clone(),
                _ => format!("({})", buttons.join(", ")),
            };
            let mode = match mode {
                KeyMode::Held => "held",
                KeyMode::Pressed => "pressed",
                KeyMode::Released => "released",
            };
            format!("key {buttons} {mode}")
        }
    }
}

/// Returns the operand of a token slice: an integer, possibly negative, or a name.
fn operand(words: &[(&str, Span)], span: &Span) -> Result<Operand, Diagnostic> {
    let error = || Diagnostic::error(Code::Syntax, span.clone(), "expected a number or a name");
    match words {
        [("-", _), (number, _)] => parse_integer(number)
            .map(|value| Operand::Integer(-value))
            .ok_or_else(error),
        [(word, _)] if word.starts_with(|c: char| c.is_ascii_digit()) => {
            parse_integer(word).map(Operand::Integer).ok_or_else(error)
        }
        [(word, _)] if is_identifier(word) => Ok(Operand::Name(word.to_string())),
        _ => Err(error()),
    }
}

/// Returns the bit of a token slice: `name` or `name[bit]`.
fn bit_ref(words: &[(&str, Span)], span: &Span) -> Result<BitRef, Diagnostic> {
    match words {
        [(name, _)] if is_identifier(name) => Ok(BitRef::Flag(name.to_string())),
        [(name, _), ("[", _), (bit, _), ("]", _)] if is_identifier(name) => {
            let bit = match parse_integer(bit) {
                Some(number) if (0..8).contains(&number) => Operand::Integer(number),
                Some(_) => {
                    return Err(Diagnostic::error(
                        Code::Range,
                        span.clone(),
                        "a bit is 0 to 7",
                    ));
                }
                None if is_identifier(bit) => Operand::Name(bit.to_string()),
                None => {
                    return Err(Diagnostic::error(
                        Code::Syntax,
                        span.clone(),
                        "expected a bit number or a name",
                    ));
                }
            };
            Ok(BitRef::Index {
                name: name.to_string(),
                bit,
            })
        }
        _ => Err(Diagnostic::error(
            Code::Syntax,
            span.clone(),
            "expected a flag or `name[bit]`",
        )),
    }
}

/// Parses a condition.
pub fn parse_condition(words: &[(&str, Span)], end: usize) -> Result<Condition, Diagnostic> {
    let span = match (words.first(), words.last()) {
        (Some((_, first)), Some((_, last))) => first.start..last.end,
        _ => end..end,
    };
    let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    match texts.as_slice() {
        ["party", "contains", name] => return Ok(Condition::Party(name.to_string())),
        ["roster", "contains", name] => return Ok(Condition::Roster(name.to_string())),
        ["key", .., mode] => {
            let mode = match *mode {
                "held" => KeyMode::Held,
                "pressed" => KeyMode::Pressed,
                "released" => KeyMode::Released,
                _ => {
                    return Err(Diagnostic::error(
                        Code::Syntax,
                        span,
                        "a button test ends with `held`, `pressed`, or `released`",
                    ))
                }
            };
            let inner = texts.get(1..texts.len() - 1).unwrap_or(&[]);
            let buttons: Vec<String> = match inner {
                [button] => vec![button.to_string()],
                ["(", list @ .., ")"] => list
                    .iter()
                    .filter(|word| **word != ",")
                    .map(|word| word.to_string())
                    .collect(),
                _ => {
                    return Err(Diagnostic::error(
                        Code::Syntax,
                        span,
                        "expected `key button mode` or `key (a, b) mode`",
                    ))
                }
            };
            return Ok(Condition::Key { buttons, mode });
        }
        ["not", ..] => {
            return Ok(Condition::Bit {
                negated: true,
                target: bit_ref(words.get(1..).unwrap_or(&[]), &span)?,
            })
        }
        _ => {}
    }
    if let Some(position) = texts
        .iter()
        .position(|word| COMPARE_OPS.iter().any(|(_, symbol)| symbol == word))
    {
        let op = COMPARE_OPS
            .iter()
            .find(|(_, symbol)| texts.get(position) == Some(symbol))
            .map(|(op, _)| *op)
            .unwrap_or(CompareOp::Equal);
        return Ok(Condition::Compare {
            left: operand(words.get(..position).unwrap_or(&[]), &span)?,
            op,
            right: operand(words.get(position + 1..).unwrap_or(&[]), &span)?,
        });
    }
    Ok(Condition::Bit {
        negated: false,
        target: bit_ref(words, &span)?,
    })
}

/// Parses a statement line that is not control flow.
pub fn parse(words: &[(&str, Span)], span: &Span) -> Result<Statement, Diagnostic> {
    let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    let error = |message: &str| Diagnostic::error(Code::Syntax, span.clone(), message);
    let overflow = |word: &str| match word {
        "wrap" => Some(Overflow::Wrap),
        "clamp" => Some(Overflow::Clamp),
        "clamp_high" => Some(Overflow::ClampHigh),
        _ => None,
    };
    match texts.as_slice() {
        ["nop"] => return Ok(Statement::Nop),
        ["loop", "@", label] => {
            return Ok(Statement::LoopTo {
                label: label.to_string(),
                span: span.clone(),
            })
        }
        ["set" | "clear", ..] => {
            return Ok(Statement::Bit {
                set: texts.first() == Some(&"set"),
                target: bit_ref(words.get(1..).unwrap_or(&[]), span)?,
                span: span.clone(),
            })
        }
        [target, step @ ("++" | "--"), mode] if is_identifier(target) => {
            return Ok(Statement::Step {
                target: target.to_string(),
                increment: *step == "++",
                overflow: overflow(mode)
                    .ok_or_else(|| error("expected `wrap`, `clamp`, or `clamp_high`"))?,
                span: span.clone(),
            })
        }
        [target, op, ..]
            if is_identifier(target) && ASSIGN_OPS.iter().any(|(_, symbol)| symbol == op) =>
        {
            let op = ASSIGN_OPS
                .iter()
                .find(|(_, symbol)| symbol == op)
                .map(|(op, _)| *op)
                .unwrap_or(AssignOp::Set);
            let rest = words.get(2..).unwrap_or(&[]);
            let (value_words, mode) = match rest.split_last() {
                Some(((last, _), front)) if overflow(last).is_some() => (front, overflow(last)),
                _ => (rest, None),
            };
            return Ok(Statement::Assign {
                target: target.to_string(),
                op,
                value: operand(value_words, span)?,
                overflow: mode,
                span: span.clone(),
            });
        }
        _ => {}
    }
    // Commands and requests use the call syntax.
    let call = parse_words(words, span)?;
    let SyntaxStatement::Call {
        name, arguments, ..
    } = call
    else {
        return Err(error("expected a command, request, assignment, or keyword"));
    };
    let kind = match name.as_str() {
        "request" => Some(RequestKind::Request),
        "start" => Some(RequestKind::Start),
        "call" => Some(RequestKind::Call),
        _ => None,
    };
    if let Some(kind) = kind {
        let target = match arguments.first() {
            Some(Argument {
                name: None,
                value: Value::Name(target),
                ..
            }) => target.clone(),
            _ => {
                return Err(error(
                    "a request names its target first: `call(entity.entry, priority=N)`",
                ))
            }
        };
        let Some((entity, entry)) = target.rsplit_once('.') else {
            return Err(error("a request target is `entity.entry`"));
        };
        let priority = match arguments.get(1..) {
            Some(
                [Argument {
                    name: Some(name),
                    value: Value::Integer(priority),
                    ..
                }],
            ) if name == "priority" => *priority,
            _ => return Err(error("a request needs `priority=N` after its target")),
        };
        return Ok(Statement::Request {
            kind,
            target: entity.to_string(),
            entry: entry.to_string(),
            priority,
            span: span.clone(),
        });
    }
    Ok(Statement::Command {
        name,
        arguments,
        span: span.clone(),
    })
}
