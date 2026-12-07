//! Raises world event blocks to `world 1` source.
//!
//! The decompiler reads a block linearly and runs the expression stack
//! symbolically. A `reset` (`0x100`) clears the stack; assignments,
//! commands, requests, and conditional jumps consume values and become
//! lines. Values that no instruction reads before a `reset`, a jump, or
//! `return` become a `# unused values:` comment; the compiler leaves them out. Two command pairs merge into one statement:
//!
//! | Pair | Statement |
//! | --- | --- |
//! | `countdown(frames=N)`, `countdown.run()` | `model.advance(frames=N)` |
//! | `model.mesh(x=A, z=B)`, `model.local(x=C, z=D)` | `model.position(mesh=(A, B), local=(C, D))` |
//!
//! Lines then nest into blocks with the layouts of [`super::lower`]; other
//! jumps become `goto` with a label `@L<word>`.

use super::names::{
    command_by_word, event_name, model_name, ArgumentKind, Command, LITERAL, SYSTEM_VALUES,
};
use crate::lang::statement::{Argument, ArgumentValue, RequestTarget, Statement};
use crate::memory::{SavedByte, SavedUses};
use crate::structure::Node;
use crate::syntax::expr::{self, BinaryOp, Expr, ExprKind, UnaryOp};

use lifestream_vm_world::opcode::operator::Operator;

use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Holds the state of a world program that all its blocks extend.
#[derive(Default)]
pub struct Owner {
    /// Declaration lines of the generated `temp` names, by name.
    pub declarations: BTreeMap<String, String>,
    /// Saved memory that the program uses.
    pub saved: SavedUses,
}

/// Describes a line before nesting.
enum Line {
    /// Statement line, including comments.
    Statement(Statement),
    /// A conditional jump to `target` when the condition is 0.
    Branch {
        condition: Expr,
        /// Word address of the target.
        target: u16,
    },
    /// An unconditional jump to a word address.
    Jump(u16),
    /// `return`, raised from the end word `0x203`.
    Return,
}

/// Holds a line and the word address of its first instruction.
struct Placed {
    /// Word address of the first instruction; `None` for comments, which no jump can target.
    pc: Option<u16>,
    /// Line content.
    line: Line,
}

/// Describes a stack value of the symbolic run.
#[derive(Clone)]
struct Value {
    /// Source expression.
    expr: Expr,
    /// Literal value of a literal push.
    literal: Option<u16>,
    /// Whether the value is a flag reference.
    flag: bool,
}

/// Returns the source nodes of a block whose words start at word address `start`.
///
/// The block must end with `return`; that `return` is the closing brace.
pub fn raise(words: &[u16], start: u16, owner: &mut Owner) -> Result<Vec<Node<Statement>>> {
    let mut lines = lines(words, start, owner)?;
    merge_pairs(&mut lines);
    let Some(Placed {
        line: Line::Return, ..
    }) = lines.last()
    else {
        bail!("the block at word {start:#06x} does not end with `return`");
    };
    let end = start as usize + words.len();
    let hi = lines.len() - 1;
    let mut index_of: HashMap<u16, usize> = HashMap::new();
    for (index, placed) in lines.iter().enumerate() {
        if let Some(pc) = placed.pc {
            index_of.entry(pc).or_insert(index);
        }
    }
    let mut builder = Builder {
        lines: &lines,
        index_of,
        end,
        labels: BTreeSet::new(),
        targets: BTreeSet::new(),
    };
    let mut nodes = builder.block(0, hi, None)?;
    if !builder.targets.is_empty() {
        builder.labels = std::mem::take(&mut builder.targets);
        nodes = builder.block(0, hi, None)?;
    }
    if let Some(Placed { pc: Some(pc), .. }) = lines.last() {
        if builder.labels.contains(pc) {
            nodes.push(Node::Label {
                name: label_name(*pc),
                span: 0..0,
            });
        }
    }
    Ok(nodes)
}

/// Returns the label name of a word address.
fn label_name(pc: u16) -> String {
    format!("L{pc:04x}")
}

/// Returns the lines of a block.
fn lines(words: &[u16], start: u16, owner: &mut Owner) -> Result<Vec<Placed>> {
    let mut out: Vec<Placed> = Vec::new();
    let mut stack: Vec<Value> = Vec::new();
    // Word address of the first instruction since the previous line.
    let mut first: Option<u16> = None;
    // An assignment leaves a value on the stack until the next `reset`.
    let mut assigned = false;
    let mut position = 0;
    while let Some(&word) = words.get(position) {
        let pc = start
            .checked_add(position as u16)
            .context("word address overflow")?;
        let operand = words.get(position + 1).copied();
        position += match word {
            0x101..=0x201 => 2,
            _ => 1,
        };
        let line_pc = *first.get_or_insert(pc);
        let line = match word {
            0x100 => {
                if !stack.is_empty() && !assigned {
                    let values: Vec<String> =
                        stack.iter().map(|value| expr::print(&value.expr)).collect();
                    out.push(Placed {
                        pc: None,
                        line: Line::Statement(Statement::Comment(format!(
                            "unused values: {}",
                            values.join(", ")
                        ))),
                    });
                }
                stack.clear();
                assigned = false;
                continue;
            }
            0x101..=0x1ff => {
                let payload = operand.context("push without payload")?;
                stack.push(push(word, payload, owner).with_context(|| format!("word {pc:#06x}"))?);
                continue;
            }
            word if word == Operator::Assign.word() => {
                let value = pop(&mut stack, pc)?;
                let target = pop(&mut stack, pc)?;
                if target.literal.is_some() {
                    bail!("L011: the assignment at word {pc:#06x} has a literal target");
                }
                assigned = true;
                Line::Statement(Statement::Assign {
                    value: switch_literal(&value, target.flag),
                    target: target.expr,
                })
            }
            0x000..=0x0ff => {
                operator(word, &mut stack, pc)?;
                continue;
            }
            0x200 | 0x203 if !stack.is_empty() && !assigned => {
                // Values that no instruction reads before a jump or `return`.
                let values: Vec<String> =
                    stack.iter().map(|value| expr::print(&value.expr)).collect();
                out.push(Placed {
                    pc: None,
                    line: Line::Statement(Statement::Comment(format!(
                        "unused values: {}",
                        values.join(", ")
                    ))),
                });
                stack.clear();
                match word {
                    0x200 => Line::Jump(operand.context("jump without target")?),
                    _ => Line::Return,
                }
            }
            0x200 => Line::Jump(operand.context("jump without target")?),
            0x201 => Line::Branch {
                condition: pop(&mut stack, pc)?.expr,
                target: operand.context("jump without target")?,
            },
            0x203 => Line::Return,
            0x202 | 0x204..=0x2ff => {
                let event = word.wrapping_sub(0x204) as u8;
                let target = pop(&mut stack, pc)?;
                let target = match target.literal {
                    Some(0xffff) => RequestTarget::Name("selected".to_string()),
                    Some(number) if number < 64 => match model_name(number) {
                        Some(name) => RequestTarget::Name(name),
                        None => RequestTarget::Expr(target.expr),
                    },
                    _ => RequestTarget::Expr(target.expr),
                };
                Line::Statement(Statement::Request {
                    target,
                    event: event_name(event),
                    span: 0..0,
                })
            }
            _ => {
                let command = command_by_word(word).ok_or_else(|| {
                    anyhow!("L016: command word {word:#05x} at {pc:#06x} has no source form")
                })?;
                let count = command.arguments.len();
                if stack.len() < count {
                    bail!("L011: stack underflow at word {pc:#06x}");
                }
                let arguments = stack.split_off(stack.len() - count);
                Line::Statement(statement(command, &arguments))
            }
        };
        out.push(Placed {
            pc: Some(line_pc),
            line,
        });
        first = None;
    }
    Ok(out)
}

/// Pops a value.
fn pop(stack: &mut Vec<Value>, pc: u16) -> Result<Value> {
    stack
        .pop()
        .ok_or_else(|| anyhow!("L011: stack underflow at word {pc:#06x}"))
}

/// Returns the value of a push.
fn push(tag: u16, payload: u16, owner: &mut Owner) -> Result<Value> {
    if tag & 3 == 3 {
        let index = usize::from(payload);
        return match SYSTEM_VALUES.get(index) {
            Some((name, canonical)) if *canonical == tag => Ok(Value {
                expr: Expr::new(ExprKind::Name(name.to_string())),
                literal: None,
                flag: false,
            }),
            Some(_) => {
                bail!("L011: system value {index} with tag {tag:#05x} is not in the compiler form")
            }
            None => bail!("L016: system value {index} has no source form"),
        };
    }
    let saved_byte = |index: u32| {
        SavedByte::from_index(index)
            .ok_or_else(|| anyhow!("L012: saved byte {index:#x} is outside the five banks"))
    };
    let temp = |offset: u32| -> Result<u32> {
        match offset < 64 {
            true => Ok(offset),
            false => bail!("L012: temporary byte {offset} is outside `temp`"),
        }
    };
    let (name, flag) = match tag {
        LITERAL => {
            return Ok(Value {
                expr: Expr::new(ExprKind::Integer(i64::from(payload))),
                literal: Some(payload),
                flag: false,
            })
        }
        0x114 => {
            let byte = saved_byte(u32::from(payload >> 3))?;
            (owner.saved.flag(byte, (payload & 7) as u8), true)
        }
        0x118 => (
            owner
                .saved
                .variable(saved_byte(u32::from(payload))?, false, true),
            false,
        ),
        0x11c => (
            owner
                .saved
                .variable(saved_byte(u32::from(payload))?, true, true),
            false,
        ),
        0x115 => {
            let byte = temp(u32::from(payload >> 3))?;
            let bit = payload & 7;
            let name = format!("temp_{byte}_bit{bit}");
            owner.declarations.insert(
                name.clone(),
                format!(".flag {name} at temp[{byte}] bit {bit}"),
            );
            (name, true)
        }
        0x119 => {
            let byte = temp(u32::from(payload))?;
            let name = format!("temp_{byte}");
            owner
                .declarations
                .insert(name.clone(), format!(".var {name}: u8 at temp[{byte}]"));
            (name, false)
        }
        0x11d => {
            let byte = temp(u32::from(payload))?;
            let name = format!("temp_{byte}w");
            owner
                .declarations
                .insert(name.clone(), format!(".var {name}: i16 at temp[{byte}]"));
            (name, false)
        }
        _ => bail!("L011: push tag {tag:#05x} is not in the compiler form"),
    };
    Ok(Value {
        expr: Expr::new(ExprKind::Name(name)),
        literal: None,
        flag,
    })
}

/// Applies an expression operator other than the assignment.
fn operator(word: u16, stack: &mut Vec<Value>, pc: u16) -> Result<()> {
    let no_source = || anyhow!("L016: operator {word:#05x} at word {pc:#06x} has no source form");
    let operator = Operator::decode(word).map_err(|_| no_source())?;
    let function = match operator {
        Operator::ZoneDistance => Some("zone_distance"),
        Operator::ModelDistance => Some("model_distance"),
        Operator::PointDistance => Some("point_distance"),
        Operator::ZoneHeading => Some("zone_heading"),
        _ => None,
    };
    if let Some(name) = function {
        let argument = pop(stack, pc)?;
        let argument = match (name, argument.literal) {
            ("model_distance", Some(number)) => model_name(number)
                .map_or(argument.expr.clone(), |model| {
                    Expr::new(ExprKind::Name(model))
                }),
            _ => argument.expr,
        };
        stack.push(scalar(Expr::new(ExprKind::Call {
            name: name.to_string(),
            arguments: vec![argument],
        })));
        return Ok(());
    }
    if matches!(operator, Operator::Negate | Operator::Not) {
        let operand = pop(stack, pc)?;
        let expr = match (&operator, operand.literal) {
            // A negated literal above 0 is a negative literal.
            (Operator::Negate, Some(value)) if value > 0 => {
                Expr::new(ExprKind::Integer(-i64::from(value)))
            }
            _ => Expr::new(ExprKind::Unary {
                op: match operator {
                    Operator::Negate => UnaryOp::Negate,
                    _ => UnaryOp::Not,
                },
                operand: Box::new(operand.expr),
            }),
        };
        stack.push(scalar(expr));
        return Ok(());
    }
    let op = match operator {
        Operator::Multiply => BinaryOp::Multiply,
        Operator::Add => BinaryOp::Add,
        Operator::Subtract => BinaryOp::Subtract,
        Operator::ShiftLeft => BinaryOp::ShiftLeft,
        Operator::ShiftRight => BinaryOp::ShiftRight,
        Operator::Less => BinaryOp::Less,
        Operator::Greater => BinaryOp::Greater,
        Operator::LessEqual => BinaryOp::LessOrEqual,
        Operator::GreaterEqual => BinaryOp::GreaterOrEqual,
        Operator::Equal => BinaryOp::Equal,
        Operator::NotEqual => BinaryOp::NotEqual,
        Operator::BitAnd => BinaryOp::BitAnd,
        Operator::BitOr => BinaryOp::BitOr,
        Operator::And => BinaryOp::And,
        Operator::Or => BinaryOp::Or,
        _ => return Err(no_source()),
    };
    let right = pop(stack, pc)?;
    let left = pop(stack, pc)?;
    // A literal 0 or 1 compared with a flag is `false` or `true`.
    let flag = left.flag || right.flag;
    let (left, right) = match op {
        BinaryOp::Equal | BinaryOp::NotEqual => {
            (switch_literal(&left, flag), switch_literal(&right, flag))
        }
        _ => (left.expr, right.expr),
    };
    stack.push(scalar(Expr::new(ExprKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })));
    Ok(())
}

/// Returns a value without literal or flag properties.
fn scalar(expr: Expr) -> Value {
    Value {
        expr,
        literal: None,
        flag: false,
    }
}

/// Returns `true` or `false` for a literal 1 or 0 next to a flag, otherwise the value's expression.
fn switch_literal(value: &Value, flag: bool) -> Expr {
    match (flag, value.literal) {
        (true, Some(0)) => Expr::new(ExprKind::Bool(false)),
        (true, Some(1)) => Expr::new(ExprKind::Bool(true)),
        _ => value.expr.clone(),
    }
}

/// Returns the statement of a command with its arguments in push order.
fn statement(command: &Command, arguments: &[Value]) -> Statement {
    if command.name == "nop" {
        return Statement::Keyword {
            name: "nop".to_string(),
            span: 0..0,
        };
    }
    // `camera.mode` packs the view in bits 0 and 1 and the minimap in bits 2 and 3.
    if command.name == "camera.mode" {
        if let Some(value) = arguments.first() {
            let named = match value.literal {
                Some(packed) if packed < 16 => vec![
                    expr_argument("view", Expr::new(ExprKind::Integer(i64::from(packed & 3)))),
                    expr_argument(
                        "minimap",
                        Expr::new(ExprKind::Integer(i64::from(packed >> 2))),
                    ),
                ],
                _ => vec![expr_argument("value", value.expr.clone())],
            };
            return Statement::Command {
                name: command.name.to_string(),
                arguments: named,
                span: 0..0,
            };
        }
    }
    let mut named = Vec::new();
    for ((name, kind), value) in command.arguments.iter().zip(arguments) {
        let literal = value.literal;
        let text = |text: &str| Expr::new(ExprKind::Name(text.to_string()));
        let expr = match (kind, literal) {
            (ArgumentKind::Unused, Some(0)) => continue,
            (ArgumentKind::Model, Some(number)) => {
                model_name(number).map_or(value.expr.clone(), |name| text(&name))
            }
            (ArgumentKind::Text, Some(number)) => text(&format!("message{number}")),
            (ArgumentKind::Effect, Some(number)) => text(&format!("effect_{number}")),
            (ArgumentKind::Switch, Some(0)) => Expr::new(ExprKind::Bool(false)),
            (ArgumentKind::Switch, Some(1)) => Expr::new(ExprKind::Bool(true)),
            (ArgumentKind::Confirm, Some(0)) => Expr::new(ExprKind::Bool(true)),
            (ArgumentKind::Confirm, Some(1)) => Expr::new(ExprKind::Bool(false)),
            (ArgumentKind::Style, Some(0)) => text("normal"),
            (ArgumentKind::Style, Some(1)) => text("borderless"),
            (ArgumentKind::Style, Some(2)) => text("transparent"),
            _ => value.expr.clone(),
        };
        named.push(expr_argument(name, expr));
    }
    Statement::Command {
        name: command.name.to_string(),
        arguments: named,
        span: 0..0,
    }
}

/// Returns a named expression argument.
fn expr_argument(name: &str, value: Expr) -> Argument {
    Argument {
        name: name.to_string(),
        value: ArgumentValue::Expr(value),
        span: 0..0,
    }
}

/// Merges adjacent command pairs into `model.advance` and `model.position`.
///
/// A pair stays split when a jump targets its second command.
fn merge_pairs(lines: &mut Vec<Placed>) {
    let targets: BTreeSet<u16> = lines
        .iter()
        .filter_map(|placed| match placed.line {
            Line::Branch { target, .. } | Line::Jump(target) => Some(target),
            _ => None,
        })
        .collect();
    let mut index = 0;
    while index + 1 < lines.len() {
        let merged = match (lines.get(index), lines.get(index + 1)) {
            (
                Some(Placed {
                    line: Line::Statement(first),
                    ..
                }),
                Some(Placed {
                    pc: Some(pc),
                    line: Line::Statement(second),
                }),
            ) if !targets.contains(pc) => pair(first, second),
            _ => None,
        };
        if let Some(statement) = merged {
            if let Some(placed) = lines.get_mut(index) {
                placed.line = Line::Statement(statement);
            }
            lines.remove(index + 1);
        }
        index += 1;
    }
}

/// Returns the merged statement of two commands, or `None` if they do not form a pair.
fn pair(first: &Statement, second: &Statement) -> Option<Statement> {
    let (
        Statement::Command {
            name: first_name,
            arguments: first_arguments,
            ..
        },
        Statement::Command {
            name: second_name,
            arguments: second_arguments,
            ..
        },
    ) = (first, second)
    else {
        return None;
    };
    let expr = |argument: &Argument| match &argument.value {
        ArgumentValue::Expr(value) => Some(value.clone()),
        _ => None,
    };
    match (first_name.as_str(), second_name.as_str()) {
        ("countdown", "countdown.run") => {
            let frames = expr(first_arguments.first()?)?;
            Some(Statement::Command {
                name: "model.advance".to_string(),
                arguments: vec![expr_argument("frames", frames)],
                span: 0..0,
            })
        }
        ("model.mesh", "model.local") => {
            let tuple = |arguments: &[Argument]| -> Option<ArgumentValue> {
                Some(ArgumentValue::Tuple(vec![
                    expr(arguments.first()?)?,
                    expr(arguments.get(1)?)?,
                ]))
            };
            Some(Statement::Command {
                name: "model.position".to_string(),
                arguments: vec![
                    Argument {
                        name: "mesh".to_string(),
                        value: tuple(first_arguments)?,
                        span: 0..0,
                    },
                    Argument {
                        name: "local".to_string(),
                        value: tuple(second_arguments)?,
                        span: 0..0,
                    },
                ],
                span: 0..0,
            })
        }
        _ => None,
    }
}

/// Nests lines into blocks.
struct Builder<'a> {
    /// Lines of the block.
    lines: &'a [Placed],
    /// Line index by word address.
    index_of: HashMap<u16, usize>,
    /// Word address after the block.
    end: usize,
    /// Word addresses that get a label.
    labels: BTreeSet<u16>,
    /// Word addresses that a `goto` targets.
    targets: BTreeSet<u16>,
}

impl Builder<'_> {
    /// Returns the line index of a jump target.
    fn target(&self, target: u16) -> Result<usize> {
        self.index_of
            .get(&target)
            .copied()
            .ok_or_else(|| anyhow!("L009: jump target {target:#06x} is not the start of a statement in its block (block end {:#06x})", self.end))
    }

    /// Returns the target index of the jump at `index`, if it is an unconditional jump.
    fn jump_at(&self, index: usize) -> Option<usize> {
        match self.lines.get(index).map(|placed| &placed.line) {
            Some(Line::Jump(target)) => self.index_of.get(target).copied(),
            _ => None,
        }
    }

    /// Builds the nodes of the lines `lo..hi`; `exit` is the line after the innermost loop.
    fn block(&mut self, lo: usize, hi: usize, exit: Option<usize>) -> Result<Vec<Node<Statement>>> {
        let mut nodes = Vec::new();
        let mut index = lo;
        while index < hi {
            let Some(placed) = self.lines.get(index) else {
                break;
            };
            if let Some(pc) = placed.pc {
                if self.labels.contains(&pc) {
                    nodes.push(Node::Label {
                        name: label_name(pc),
                        span: 0..0,
                    });
                }
                // The farthest backward jump to this line closes a loop.
                if let Some(back) = (index..hi).rev().find(|j| self.jump_at(*j) == Some(index)) {
                    let loop_exit = back + 1;
                    let node = match &placed.line {
                        Line::Branch { condition, target }
                            if self.target(*target)? == loop_exit =>
                        {
                            let body = self.block(index + 1, back, Some(loop_exit))?;
                            Node::While {
                                condition: condition.clone(),
                                body,
                                span: 0..0,
                            }
                        }
                        _ => Node::Loop {
                            body: self.block(index, back, Some(loop_exit))?,
                            span: 0..0,
                        },
                    };
                    nodes.push(node);
                    index = loop_exit;
                    continue;
                }
            }
            index = self.line(index, hi, exit, &mut nodes)?;
        }
        Ok(nodes)
    }

    /// Builds the node of the line at `index` and returns the index after it.
    fn line(
        &mut self,
        index: usize,
        hi: usize,
        exit: Option<usize>,
        nodes: &mut Vec<Node<Statement>>,
    ) -> Result<usize> {
        let Some(placed) = self.lines.get(index) else {
            return Ok(index + 1);
        };
        match &placed.line {
            Line::Statement(statement) => nodes.push(Node::Statement(statement.clone())),
            Line::Return => nodes.push(Node::End(0..0)),
            Line::Jump(target) => {
                let target_index = self.target(*target)?;
                match Some(target_index) == exit {
                    true => nodes.push(Node::Break(0..0)),
                    false => {
                        self.targets.insert(*target);
                        nodes.push(Node::Goto {
                            label: label_name(*target),
                            unless: None,
                            span: 0..0,
                        });
                    }
                }
            }
            Line::Branch { condition, target } => {
                let target_index = self.target(*target)?;
                if target_index > index && target_index <= hi {
                    let otherwise_end = match target_index >= index + 2 {
                        true => self
                            .jump_at(target_index - 1)
                            .filter(|end| *end > target_index && *end <= hi),
                        false => None,
                    };
                    let (then, otherwise, next) = match otherwise_end {
                        Some(end) => (
                            self.block(index + 1, target_index - 1, exit)?,
                            Some(self.block(target_index, end, exit)?),
                            end,
                        ),
                        None => (
                            self.block(index + 1, target_index, exit)?,
                            None,
                            target_index,
                        ),
                    };
                    nodes.push(Node::If {
                        condition: condition.clone(),
                        then,
                        otherwise,
                        span: 0..0,
                    });
                    return Ok(next);
                }
                self.targets.insert(*target);
                nodes.push(Node::Goto {
                    label: label_name(*target),
                    unless: Some(condition.clone()),
                    span: 0..0,
                });
            }
        }
        Ok(index + 1)
    }
}
