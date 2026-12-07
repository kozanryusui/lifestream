//! Raises battle AI scripts to `battle_ai 1` source.
//!
//! The decompiler reads a script linearly, so instructions that no branch
//! reaches stay in the source. It runs the operand stack symbolically:
//! loads, literals, operators, and functions build expressions; stores,
//! commands, and jumps consume them. It accepts only the jump layouts that
//! the compiler writes (see [`super::lower`]); other code is an `L011` error:
//!
//! | Layout | Source |
//! | --- | --- |
//! | `C, 0x70 → E, then, E:` | `if C { then }` |
//! | `C, 0x70 → L, then, 0x72 → E, L: otherwise, E:` | `if C { then } else { otherwise }` |
//! | `T: C, 0x70 → X, body, 0x72 → T, X:` | `while C { body }` |
//! | `T: body, 0x72 → T, X:` | `loop { body }`; `0x72 → X` is `break` |
//! | Case chain ending with `0x91` | `switch` |
//!
//! Jumps that form no block become `goto` with a label `@L<offset>`.

use super::elements;
use super::names::{Location, Names, Width};
use super::{
    COMMAND_ENEMY_ATTACK, COMMAND_NAMES, COMMAND_RUN_ENTRY, COMMAND_WAIT_MESSAGE, KIND_NAMES,
};
use crate::lang::statement::{Argument, ArgumentValue, Statement};
use crate::lang::text::decode_battle;
use crate::memory::{SavedByte, SavedUses};
use crate::structure::{Case, Node};
use crate::syntax::expr::{BinaryOp, Expr, ExprKind, UnaryOp};

use anyhow::{anyhow, bail, Context, Result};
use lifestream_vm_battle::instruction::{Arithmetic, Boolean, Comparison, Instruction};
use lifestream_vm_battle::{decode_instruction, ProgramEntry};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Holds the state of an AI owner that all its scripts extend.
pub struct Owner {
    /// Built-in and generated memory names.
    pub names: Names,
    /// Declaration lines of the generated names, by name.
    pub declarations: BTreeMap<String, String>,
    /// Saved bytes that `saved.read` and `saved.write` name.
    pub saved: SavedUses,
    /// Bodies of the `text.show` texts in order of use; text `N` is `textN`.
    pub texts: Vec<String>,
}

impl Owner {
    /// Returns an owner with the built-in names only.
    pub fn new() -> Self {
        Self {
            names: Names::builtin(),
            declarations: BTreeMap::new(),
            saved: SavedUses::default(),
            texts: Vec::new(),
        }
    }

    /// Returns the name of a location and declares a generated name on first use.
    fn name(&mut self, location: &Location) -> Result<String> {
        if let Some(name) = self.names.name_of(location) {
            return Ok(name.to_string());
        }
        let (name, line) = location.generated().with_context(|| {
            format!(
                "memory at bit address {:#06x} is not byte aligned",
                location.address
            )
        })?;
        self.names.insert(&name, location.clone());
        self.declarations.insert(name.clone(), line);
        Ok(name)
    }
}

/// Describes a stack value of the symbolic run.
#[derive(Clone)]
enum Item {
    /// A value.
    Value(Value),
    /// A store destination: the target expression and whether it is a bit.
    Destination {
        /// Target as source.
        target: Expr,
        /// Status field name for a status destination without a mask.
        status: Option<String>,
        /// Whether the destination is a bit.
        bit: bool,
    },
}

/// Describes a value of the symbolic run.
#[derive(Clone)]
struct Value {
    /// Source expression.
    expr: Expr,
    /// Whether the value is an actor vector.
    vector: bool,
    /// Whether the value is a bit.
    bit: bool,
    /// Status field name for a status load without a mask (`all.field`).
    status: Option<String>,
    /// Literal value, for literals.
    literal: Option<u32>,
}

impl Value {
    /// Returns a scalar value without other properties.
    fn scalar(expr: Expr) -> Self {
        Self {
            expr,
            vector: false,
            bit: false,
            status: None,
            literal: None,
        }
    }
}

/// Returns the source nodes of a script.
///
/// `bytes` holds the script from its entry to the start of the next script.
/// A script that ends with `end` ends at the closing brace; any other script
/// ends with `fallthrough` into the next script.
pub fn raise(bytes: &[u8], owner: &mut Owner) -> Result<Vec<Node<Statement>>> {
    let mut code = Vec::new();
    let mut pc = 0;
    while pc < bytes.len() {
        let entry = decode_instruction(bytes, pc)?;
        let next = entry.next;
        code.push((pc, entry));
        pc = next;
    }
    let closes =
        matches!(code.last(), Some((_, entry)) if matches!(entry.instruction, Instruction::End));
    let hi = match closes {
        true => code.len() - 1,
        false => code.len(),
    };
    let index_of = code
        .iter()
        .enumerate()
        .map(|(index, (pc, _))| (*pc, index))
        .chain(std::iter::once((pc, code.len())))
        .collect();
    let mut raiser = Raiser {
        code: &code,
        index_of,
        end: pc,
        owner,
        labels: BTreeSet::new(),
        targets: BTreeSet::new(),
    };
    // The first pass finds the targets of `goto`; the second places their
    // labels and adds the texts again.
    let texts = raiser.owner.texts.len();
    let mut nodes = raiser.block(0, hi, None)?;
    if !raiser.targets.is_empty() {
        raiser.labels = std::mem::take(&mut raiser.targets);
        raiser.owner.texts.truncate(texts);
        nodes = raiser.block(0, hi, None)?;
    }
    if let Some((end_pc, _)) = code.get(hi) {
        if closes && raiser.labels.contains(end_pc) {
            nodes.push(Node::Label {
                name: label_name(*end_pc),
                span: 0..0,
            });
        }
    }
    if !closes && !code.is_empty() {
        nodes.push(Node::Fallthrough(0..0));
    }
    Ok(nodes)
}

/// Returns the label name of a byte counter.
fn label_name(pc: usize) -> String {
    format!("L{pc:04x}")
}

/// Builds source nodes from the instructions of a script.
struct Raiser<'a, 'b> {
    /// Instructions with their byte counters.
    code: &'a [(usize, ProgramEntry)],
    /// Instruction index by byte counter; the end of the script maps to the instruction count.
    index_of: HashMap<usize, usize>,
    /// Byte counter after the last instruction.
    end: usize,
    /// State of the owner.
    owner: &'b mut Owner,
    /// Byte counters that get a label.
    labels: BTreeSet<usize>,
    /// Byte counters that a `goto` targets.
    targets: BTreeSet<usize>,
}

impl Raiser<'_, '_> {
    /// Returns the byte counter of an instruction index; the instruction count gives the end.
    fn pc(&self, index: usize) -> usize {
        self.code.get(index).map_or(self.end, |(pc, _)| *pc)
    }

    /// Returns the instruction at an index.
    fn instruction(&self, index: usize) -> Option<&Instruction> {
        self.code.get(index).map(|(_, entry)| &entry.instruction)
    }

    /// Returns the instruction index of a jump target, or an error for a target inside an instruction.
    fn target(&self, target: u16) -> Result<usize> {
        self.index_of
            .get(&usize::from(target))
            .copied()
            .ok_or_else(|| anyhow!("L009: jump target {target:#06x} is inside an instruction"))
    }

    /// Returns the target index of the jump at `index`, if it is an unconditional jump.
    fn jump_at(&self, index: usize) -> Option<usize> {
        match self.instruction(index) {
            Some(Instruction::Jump { target }) => self.index_of.get(&usize::from(*target)).copied(),
            _ => None,
        }
    }

    /// Builds the nodes of the instructions `lo..hi`.
    ///
    /// `exit` is the index after the innermost loop; a jump there is `break`.
    fn block(&mut self, lo: usize, hi: usize, exit: Option<usize>) -> Result<Vec<Node<Statement>>> {
        let mut nodes = Vec::new();
        let mut index = lo;
        while index < hi {
            let pc = self.pc(index);
            if self.labels.contains(&pc) {
                nodes.push(Node::Label {
                    name: label_name(pc),
                    span: 0..0,
                });
            }
            // The farthest backward jump to this instruction closes a loop.
            let back = (index..hi).rev().find(|j| self.jump_at(*j) == Some(index));
            if let Some(back) = back {
                let node = self.loop_node(index, back)?;
                nodes.push(node);
                index = back + 1;
                continue;
            }
            index = self.statement(index, hi, exit, &mut nodes)?;
        }
        Ok(nodes)
    }

    /// Builds a `while` or `loop` whose body starts at `start` and whose backward jump is at `back`.
    fn loop_node(&mut self, start: usize, back: usize) -> Result<Node<Statement>> {
        let exit = back + 1;
        if let Ok((condition, at)) = self.expression(start, back) {
            if let Some(Instruction::JumpZero { target }) = self.instruction(at) {
                if self.target(*target)? == exit {
                    let body = self.block(at + 1, back, Some(exit))?;
                    return Ok(Node::While {
                        condition: condition.expr,
                        body,
                        span: 0..0,
                    });
                }
            }
        }
        let body = self.block(start, back, Some(exit))?;
        Ok(Node::Loop { body, span: 0..0 })
    }

    /// Runs the instructions from `start` that only build values; returns the stack and the index of the next instruction.
    fn values(&mut self, start: usize, hi: usize) -> Result<(Vec<Item>, usize)> {
        self.values_with_first(start, hi)
            .map(|(stack, at, _)| (stack, at))
    }

    /// Runs the instructions from `start` that only build values.
    ///
    /// Returns the stack, the index of the next instruction, and the index
    /// after the last instruction that left exactly one value on the stack.
    fn values_with_first(
        &mut self,
        start: usize,
        hi: usize,
    ) -> Result<(Vec<Item>, usize, Option<usize>)> {
        let mut stack: Vec<Item> = Vec::new();
        let mut first_end = None;
        let mut index = start;
        while index < hi {
            if index > start && self.labels.contains(&self.pc(index)) {
                bail!(
                    "L009: a label at {:#06x} is inside an expression",
                    self.pc(index)
                );
            }
            let Some(instruction) = self.instruction(index) else {
                break;
            };
            match instruction {
                Instruction::Load { width, address } => {
                    let location = Location {
                        width: Width::from_value_width(width),
                        address: *address,
                    };
                    let name = self.owner.name(&location)?;
                    let bit = location.width == Width::Bit;
                    let value = match location.is_status() {
                        true => Value {
                            expr: member(Expr::new(ExprKind::Name("all".to_string())), &name),
                            vector: true,
                            bit,
                            status: Some(name),
                            literal: None,
                        },
                        false => Value {
                            bit,
                            ..Value::scalar(Expr::new(ExprKind::Name(name)))
                        },
                    };
                    stack.push(Item::Value(value));
                }
                Instruction::Immediate { width, value } => {
                    let width = Width::from_code(*width).with_context(|| {
                        format!("L012: destination width {width} at {:#06x}", self.pc(index))
                    })?;
                    let location = Location {
                        width,
                        address: *value,
                    };
                    let name = self.owner.name(&location)?;
                    let bit = location.width == Width::Bit;
                    let item = match location.is_status() {
                        true => Item::Destination {
                            target: member(Expr::new(ExprKind::Name("all".to_string())), &name),
                            status: Some(name),
                            bit,
                        },
                        false => Item::Destination {
                            target: Expr::new(ExprKind::Name(name)),
                            status: None,
                            bit,
                        },
                    };
                    stack.push(item);
                }
                Instruction::Literal { value, .. } => {
                    stack.push(Item::Value(Value {
                        literal: Some(*value),
                        ..Value::scalar(Expr::new(ExprKind::Integer(i64::from(*value))))
                    }));
                }
                Instruction::RandomWord => {
                    stack.push(Item::Value(Value::scalar(call("random", Vec::new()))))
                }
                Instruction::Arithmetic { operation } => {
                    let op = match operation {
                        Arithmetic::Add => BinaryOp::Add,
                        Arithmetic::Subtract => BinaryOp::Subtract,
                        Arithmetic::Multiply => BinaryOp::Multiply,
                        Arithmetic::Divide => BinaryOp::Divide,
                        Arithmetic::Modulo => BinaryOp::Modulo,
                        Arithmetic::BitAnd => BinaryOp::BitAnd,
                        Arithmetic::BitOr => BinaryOp::BitOr,
                    };
                    let (left, right) = self.pop_two(&mut stack, index)?;
                    let vector = left.vector || right.vector;
                    stack.push(Item::Value(Value {
                        vector,
                        ..Value::scalar(binary(op, left.expr, right.expr))
                    }));
                }
                Instruction::Compare { operation } => {
                    let op = match operation {
                        Comparison::Equal => BinaryOp::Equal,
                        Comparison::NotEqual => BinaryOp::NotEqual,
                        Comparison::GreaterOrEqual => BinaryOp::GreaterOrEqual,
                        Comparison::LessOrEqual => BinaryOp::LessOrEqual,
                        Comparison::Greater => BinaryOp::Greater,
                        Comparison::Less => BinaryOp::Less,
                    };
                    let (left, right) = self.pop_two(&mut stack, index)?;
                    // A literal 0 or 1 compared with a bit is `false` or `true`.
                    let bit = left.bit || right.bit;
                    let left_expr = boolean_literal(&left, bit);
                    let right_expr = boolean_literal(&right, bit);
                    stack.push(Item::Value(Value::scalar(binary(
                        op, left_expr, right_expr,
                    ))));
                }
                Instruction::Boolean { operation } => {
                    let value = match operation {
                        Boolean::Not => {
                            let operand = self.pop_value(&mut stack, index)?;
                            Expr::new(ExprKind::Unary {
                                op: UnaryOp::Not,
                                operand: Box::new(operand.expr),
                            })
                        }
                        Boolean::And | Boolean::Or => {
                            let op = match operation {
                                Boolean::And => BinaryOp::And,
                                _ => BinaryOp::Or,
                            };
                            let (left, right) = self.pop_two(&mut stack, index)?;
                            binary(op, left.expr, right.expr)
                        }
                    };
                    stack.push(Item::Value(Value {
                        bit: true,
                        ..Value::scalar(value)
                    }));
                }
                Instruction::BitNot => {
                    let operand = self.pop_value(&mut stack, index)?;
                    stack.push(Item::Value(Value {
                        vector: operand.vector,
                        ..Value::scalar(Expr::new(ExprKind::Unary {
                            op: UnaryOp::BitNot,
                            operand: Box::new(operand.expr),
                        }))
                    }));
                }
                Instruction::NarrowMask => {
                    let top = stack.pop();
                    let below = stack.pop();
                    let item = match (below, top) {
                        (
                            Some(Item::Destination {
                                target, status: None, ..
                            }),
                            Some(Item::Destination {
                                status: Some(field),
                                bit,
                                ..
                            }),
                        ) => Item::Destination {
                            target: member(target, &field),
                            status: None,
                            bit,
                        },
                        (
                            Some(Item::Value(mask)),
                            Some(Item::Value(Value {
                                status: Some(field),
                                bit,
                                ..
                            })),
                        ) => Item::Value(Value {
                            vector: true,
                            bit,
                            ..Value::scalar(member(mask.expr, &field))
                        }),
                        _ => bail!(
                            "L011: opcode 0x80 at {:#06x} narrows something other than a status field",
                            self.pc(index)
                        ),
                    };
                    stack.push(item);
                }
                Instruction::RandomMaskBit
                | Instruction::CountMaskOrFirst
                | Instruction::MaximumActors
                | Instruction::MinimumActors
                | Instruction::AttackMpCost
                | Instruction::ActorIndexMask => {
                    let operand = self.pop_value(&mut stack, index)?;
                    let name = match instruction {
                        Instruction::RandomMaskBit => "pick_one",
                        Instruction::CountMaskOrFirst if operand.vector => "first",
                        Instruction::CountMaskOrFirst => "count",
                        Instruction::MaximumActors => "highest",
                        Instruction::MinimumActors => "lowest",
                        Instruction::AttackMpCost => "mp_cost",
                        _ => "actor",
                    };
                    stack.push(Item::Value(Value::scalar(call(name, vec![operand.expr]))));
                }
                _ => return Ok((stack, index, first_end)),
            }
            index += 1;
            if stack.len() == 1 {
                first_end = Some(index);
            }
        }
        Ok((stack, index, first_end))
    }

    /// Returns the expression at `start` and the index of the instruction that consumes it.
    fn expression(&mut self, start: usize, hi: usize) -> Result<(Value, usize)> {
        let (mut stack, at) = self.values(start, hi)?;
        match (stack.pop(), stack.is_empty()) {
            (Some(Item::Value(value)), true) => Ok((value, at)),
            _ => bail!("L011: expected one value at {:#06x}", self.pc(start)),
        }
    }

    /// Pops a value.
    fn pop_value(&self, stack: &mut Vec<Item>, index: usize) -> Result<Value> {
        match stack.pop() {
            Some(Item::Value(value)) => Ok(value),
            Some(Item::Destination { .. }) => bail!(
                "L011: a store destination is used as a value at {:#06x}",
                self.pc(index)
            ),
            None => bail!("L011: stack underflow at {:#06x}", self.pc(index)),
        }
    }

    /// Pops a right and then a left value; returns them as (left, right).
    fn pop_two(&self, stack: &mut Vec<Item>, index: usize) -> Result<(Value, Value)> {
        let right = self.pop_value(stack, index)?;
        let left = self.pop_value(stack, index)?;
        Ok((left, right))
    }

    /// Builds the statement that starts at `start`, adds it to `nodes`, and returns the index after it.
    fn statement(
        &mut self,
        start: usize,
        hi: usize,
        exit: Option<usize>,
        nodes: &mut Vec<Node<Statement>>,
    ) -> Result<usize> {
        let (mut stack, at, first_end) = self.values_with_first(start, hi)?;
        let pc = self.pc(at);
        // The code outlives `self`, so the instruction does not borrow it.
        let code = self.code;
        let Some(instruction) = code.get(at).map(|(_, entry)| &entry.instruction) else {
            bail!("L011: the values at {:#06x} are not used", self.pc(start));
        };
        if at >= hi {
            bail!(
                "L011: the values at {:#06x} are not used in their block",
                self.pc(start)
            );
        }
        // A value that stays below the operands of a statement is the value
        // of a `switch` with statements before its first case.
        if let (Some(value_end), Some(Item::Value(_)), Some(count)) =
            (first_end, stack.first(), consumed(instruction))
        {
            if stack.len() == count + 1 && value_end < at {
                return self.prelude_switch(start, value_end, hi, exit, nodes);
            }
        }
        let mut take = |count: usize| -> Result<Vec<Item>> {
            if stack.len() != count {
                bail!(
                    "L011: the instruction at {pc:#06x} uses {count} values, but {} are on the stack",
                    stack.len()
                );
            }
            Ok(std::mem::take(&mut stack))
        };
        let statement = match instruction {
            Instruction::Store => {
                let items = take(2)?;
                let (Some(Item::Destination { target, bit, .. }), Some(Item::Value(value))) =
                    (items.first(), items.get(1))
                else {
                    bail!("L011: the store at {pc:#06x} has no destination");
                };
                Statement::Assign {
                    target: target.clone(),
                    value: boolean_literal(value, *bit),
                }
            }
            Instruction::QueueAction => {
                let items = take(2)?;
                let (Some(Item::Value(command)), Some(Item::Value(attack))) =
                    (items.first(), items.get(1))
                else {
                    bail!("L011: the queued action at {pc:#06x} has a destination operand");
                };
                queue(command, attack)
            }
            Instruction::Text { bytes } => {
                take(0)?;
                let body = bytes
                    .split_last()
                    .and_then(|(_, text)| decode_battle(text))
                    .with_context(|| {
                        format!("L017: the text at {pc:#06x} has bytes without a source form")
                    })?;
                let name = format!("text{}", self.owner.texts.len());
                self.owner.texts.push(body);
                command("text.show", vec![("text", name_expr(&name))])
            }
            Instruction::CopyActorState | Instruction::ElementResponse => {
                let items = take(2)?;
                let (Some(Item::Value(first)), Some(Item::Value(second))) =
                    (items.first(), items.get(1))
                else {
                    bail!("L011: the command at {pc:#06x} has a destination operand");
                };
                match instruction {
                    Instruction::CopyActorState => command(
                        "actors.copy",
                        vec![("to", first.expr.clone()), ("from", second.expr.clone())],
                    ),
                    _ => command(
                        "element.response",
                        vec![
                            ("actors", first.expr.clone()),
                            (
                                "elements",
                                match second.expr.kind {
                                    ExprKind::Integer(mask) => elements::mask_expr(mask),
                                    _ => second.expr.clone(),
                                },
                            ),
                        ],
                    ),
                }
            }
            Instruction::TransferByte => {
                let items = take(2)?;
                let (Some(Item::Value(mode)), Some(Item::Value(index))) =
                    (items.first(), items.get(1))
                else {
                    bail!("L011: the saved byte transfer at {pc:#06x} has a destination operand");
                };
                let (name, argument) = match mode.literal {
                    Some(0) => ("saved.read", "from"),
                    Some(1) => ("saved.write", "to"),
                    _ => {
                        bail!("L011: the saved byte transfer at {pc:#06x} has no literal direction")
                    }
                };
                match index.literal.and_then(SavedByte::from_index) {
                    Some(byte) => {
                        let saved = self.owner.saved.variable(byte, false, false);
                        command(name, vec![(argument, name_expr(&saved))])
                    }
                    None => command(name, vec![("index", index.expr.clone())]),
                }
            }
            Instruction::PartyAlias => {
                let items = take(1)?;
                let Some(Item::Value(group)) = items.first() else {
                    bail!("L011: the party alias at {pc:#06x} has a destination operand");
                };
                command("party.alias", vec![("group", group.expr.clone())])
            }
            Instruction::DiscardArguments { count, text } => {
                let Some(text) = text else {
                    bail!("L011: opcode 0xa1 at {pc:#06x} has no source form");
                };
                let items = take(usize::from(*count))?;
                let mut values = Vec::new();
                for item in items {
                    match item {
                        Item::Value(value) => values.push(value.expr),
                        Item::Destination { .. } => {
                            bail!("L011: the debug output at {pc:#06x} has a destination operand")
                        }
                    }
                }
                let values = match values.len() {
                    1 => values.into_iter().map(ArgumentValue::Expr).next(),
                    _ => Some(ArgumentValue::Tuple(values)),
                };
                let mut arguments = vec![Argument {
                    name: "text".to_string(),
                    value: ArgumentValue::String(text.clone()),
                    span: 0..0,
                }];
                if let Some(values) = values {
                    arguments.push(Argument {
                        name: "values".to_string(),
                        value: values,
                        span: 0..0,
                    });
                }
                Statement::Command {
                    name: "debug.print".to_string(),
                    arguments,
                    span: 0..0,
                }
            }
            Instruction::End => {
                take(0)?;
                nodes.push(Node::End(0..0));
                return Ok(at + 1);
            }
            Instruction::Jump { target } => {
                take(0)?;
                let target_index = self.target(*target)?;
                match Some(target_index) == exit {
                    true => nodes.push(Node::Break(0..0)),
                    false => {
                        self.targets.insert(usize::from(*target));
                        nodes.push(Node::Goto {
                            label: label_name(usize::from(*target)),
                            unless: None,
                            span: 0..0,
                        });
                    }
                }
                return Ok(at + 1);
            }
            Instruction::JumpZero { target } => {
                let items = take(1)?;
                let Some(Item::Value(condition)) = items.into_iter().next() else {
                    bail!("L011: the condition at {pc:#06x} is a destination");
                };
                let target_index = self.target(*target)?;
                if target_index > at && target_index <= hi {
                    let otherwise_end = match target_index >= at + 2 {
                        true => self
                            .jump_at(target_index - 1)
                            .filter(|end| *end > target_index && *end <= hi),
                        false => None,
                    };
                    let (then, otherwise, next) = match otherwise_end {
                        Some(end) => (
                            self.block(at + 1, target_index - 1, exit)?,
                            Some(self.block(target_index, end, exit)?),
                            end,
                        ),
                        None => (self.block(at + 1, target_index, exit)?, None, target_index),
                    };
                    nodes.push(Node::If {
                        condition: condition.expr,
                        then,
                        otherwise,
                        span: 0..0,
                    });
                    return Ok(next);
                }
                self.targets.insert(usize::from(*target));
                nodes.push(Node::Goto {
                    label: label_name(usize::from(*target)),
                    unless: Some(condition.expr),
                    span: 0..0,
                });
                return Ok(at + 1);
            }
            Instruction::JumpNotEqual { .. } => {
                let items = take(2)?;
                let (Some(Item::Value(value)), Some(Item::Value(literal))) =
                    (items.first(), items.get(1))
                else {
                    bail!("L011: the switch at {pc:#06x} has a destination operand");
                };
                let (node, next) = self.switch(value.expr.clone(), literal, at, hi, exit)?;
                nodes.push(node);
                return Ok(next);
            }
            Instruction::Discard => bail!("L011: opcode 0x91 at {pc:#06x} closes no switch"),
            _ => bail!("L011: unexpected instruction at {pc:#06x}"),
        };
        nodes.push(Node::Statement(statement));
        Ok(at + 1)
    }

    /// Builds a `switch` whose value ends at `value_end` and whose statements before the first case follow it.
    ///
    /// Adds the node to `nodes` and returns the index after its `0x91`.
    fn prelude_switch(
        &mut self,
        start: usize,
        value_end: usize,
        hi: usize,
        exit: Option<usize>,
        nodes: &mut Vec<Node<Statement>>,
    ) -> Result<usize> {
        let (value, _) = self.expression(start, value_end)?;
        let mut prelude = Vec::new();
        let mut index = value_end;
        let literal = loop {
            if index >= hi {
                bail!("L011: the value at {:#06x} is not used", self.pc(start));
            }
            if let (
                Some(Instruction::Literal { value, .. }),
                Some(Instruction::JumpNotEqual { .. }),
            ) = (self.instruction(index), self.instruction(index + 1))
            {
                break Value {
                    literal: Some(*value),
                    ..Value::scalar(Expr::new(ExprKind::Integer(i64::from(*value))))
                };
            }
            index = self.statement(index, hi, exit, &mut prelude)?;
        };
        let (mut node, next) = self.switch(value.expr, &literal, index + 1, hi, exit)?;
        if let Node::Switch {
            prelude: switch_prelude,
            ..
        } = &mut node
        {
            *switch_prelude = prelude;
        }
        nodes.push(node);
        Ok(next)
    }

    /// Builds a `switch` whose first case jump is at `first`; returns the node and the index after its `0x91`.
    ///
    /// Each case after the first starts with a jump into its body that skips
    /// its test, so a body without a final jump to the `0x91` falls through.
    fn switch(
        &mut self,
        value: Expr,
        first_literal: &Value,
        first: usize,
        hi: usize,
        exit: Option<usize>,
    ) -> Result<(Node<Statement>, usize)> {
        let pc = self.pc(first);
        let case_value = |literal: &Value| -> Result<Expr> {
            literal
                .literal
                .map(|value| Expr::new(ExprKind::Integer(i64::from(value))))
                .with_context(|| {
                    format!("L011: a case of the switch at {pc:#06x} is not a literal")
                })
        };
        let mut ranges: Vec<(Expr, usize, usize)> = Vec::new();
        let mut literal = case_value(first_literal)?;
        let mut test = first;
        let (default_start, close) = loop {
            let Some(Instruction::JumpNotEqual { target }) = self.instruction(test) else {
                bail!("L011: broken case chain of the switch at {pc:#06x}");
            };
            let next = self.target(*target)?;
            if next <= test || next > hi {
                bail!("L011: a case of the switch at {pc:#06x} jumps outside the switch");
            }
            let skip = next.checked_sub(1).and_then(|index| self.jump_at(index));
            let next_case = matches!(self.instruction(next), Some(Instruction::Literal { .. }))
                && matches!(
                    self.instruction(next + 1),
                    Some(Instruction::JumpNotEqual { .. })
                )
                && skip == Some(next + 2)
                && next - 1 > test;
            if next_case {
                ranges.push((literal, test + 1, next - 1));
                let Some(Instruction::Literal { value, .. }) = self.instruction(next) else {
                    bail!("L011: broken case chain of the switch at {pc:#06x}");
                };
                literal = Expr::new(ExprKind::Integer(i64::from(*value)));
                test = next + 1;
                continue;
            }
            if matches!(self.instruction(next), Some(Instruction::Discard)) {
                ranges.push((literal, test + 1, next));
                break (None, next);
            }
            if skip == Some(next) && next - 1 > test {
                ranges.push((literal, test + 1, next - 1));
                let close = self.close(next, hi).with_context(|| {
                    format!("L011: the switch at {pc:#06x} has no closing 0x91")
                })?;
                break (Some(next), close);
            }
            bail!("L011: a case of the switch at {pc:#06x} is not in the compiler layout");
        };
        let mut cases = Vec::new();
        for (value, lo, end) in ranges {
            let body = self.case_body(lo, end, close, exit)?;
            cases.push(Case {
                value,
                body,
                span: 0..0,
            });
        }
        let default = match default_start {
            Some(start) => Some(self.case_body(start, close, close, exit)?),
            None => None,
        };
        Ok((
            Node::Switch {
                value,
                prelude: Vec::new(),
                cases,
                default,
                span: 0..0,
            },
            close + 1,
        ))
    }

    /// Builds a case body `lo..end`: a final jump to `close` ends it, otherwise it falls through.
    fn case_body(
        &mut self,
        lo: usize,
        end: usize,
        close: usize,
        exit: Option<usize>,
    ) -> Result<Vec<Node<Statement>>> {
        if end > lo && self.jump_at(end - 1) == Some(close) {
            return self.block(lo, end - 1, exit);
        }
        let mut body = self.block(lo, end, exit)?;
        body.push(Node::Fallthrough(0..0));
        Ok(body)
    }

    /// Returns the index of the `0x91` that closes a switch whose default body starts at `start`.
    ///
    /// Tracks the stack depth above the switch value; the close is the first
    /// `0x91` at depth 0. Both branches of a block leave the depth unchanged,
    /// so a linear walk stays in step with the stack.
    fn close(&self, start: usize, hi: usize) -> Option<usize> {
        let mut depth = 0i32;
        for index in start..hi {
            let instruction = self.instruction(index)?;
            if matches!(instruction, Instruction::Discard) && depth == 0 {
                return Some(index);
            }
            depth += match instruction {
                Instruction::Load { .. }
                | Instruction::Immediate { .. }
                | Instruction::Literal { .. }
                | Instruction::RandomWord => 1,
                Instruction::Arithmetic { .. }
                | Instruction::Compare { .. }
                | Instruction::NarrowMask
                | Instruction::Boolean {
                    operation: Boolean::And | Boolean::Or,
                } => -1,
                Instruction::Store
                | Instruction::QueueAction
                | Instruction::CopyActorState
                | Instruction::TransferByte
                | Instruction::ElementResponse => -2,
                Instruction::JumpZero { .. }
                | Instruction::JumpNotEqual { .. }
                | Instruction::Discard
                | Instruction::PartyAlias => -1,
                Instruction::DiscardArguments { count, .. } => -i32::from(*count),
                _ => 0,
            };
        }
        None
    }
}

/// Returns the number of stack values that a statement instruction uses, or `None` for other instructions.
fn consumed(instruction: &Instruction) -> Option<usize> {
    match instruction {
        Instruction::Store
        | Instruction::QueueAction
        | Instruction::CopyActorState
        | Instruction::TransferByte
        | Instruction::ElementResponse => Some(2),
        Instruction::PartyAlias | Instruction::JumpZero { .. } => Some(1),
        Instruction::Text { .. } | Instruction::End | Instruction::Jump { .. } => Some(0),
        Instruction::DiscardArguments { count, .. } => Some(usize::from(*count)),
        _ => None,
    }
}

/// Returns the statement of a queued action.
fn queue(command_value: &Value, attack: &Value) -> Statement {
    match (command_value.literal, attack.literal) {
        (Some(COMMAND_RUN_ENTRY), Some(kind)) if kind < 16 => {
            let name = KIND_NAMES
                .get(kind as usize)
                .map_or_else(|| format!("kind{kind}"), |name| name.to_string());
            command("action.queue_entry", vec![("entry", name_expr(&name))])
        }
        (Some(COMMAND_WAIT_MESSAGE), Some(0)) => command("text.wait", Vec::new()),
        (Some(COMMAND_ENEMY_ATTACK), _) => {
            command("action.queue", vec![("attack", attack.expr.clone())])
        }
        (Some(id), _) => {
            let name = usize::try_from(id)
                .ok()
                .and_then(|id| COMMAND_NAMES.get(id))
                .filter(|name| !name.is_empty())
                .map_or_else(
                    || Expr::new(ExprKind::Integer(i64::from(id))),
                    |name| name_expr(name),
                );
            command(
                "action.queue",
                vec![("command", name), ("attack", attack.expr.clone())],
            )
        }
        (None, _) => command(
            "action.queue",
            vec![
                ("command", command_value.expr.clone()),
                ("attack", attack.expr.clone()),
            ],
        ),
    }
}

/// Returns a command statement with expression arguments.
fn command(name: &str, arguments: Vec<(&str, Expr)>) -> Statement {
    Statement::Command {
        name: name.to_string(),
        arguments: arguments
            .into_iter()
            .map(|(name, value)| Argument {
                name: name.to_string(),
                value: ArgumentValue::Expr(value),
                span: 0..0,
            })
            .collect(),
        span: 0..0,
    }
}

/// Returns `true` or `false` for a literal 1 or 0 next to a bit, otherwise the value's expression.
fn boolean_literal(value: &Value, bit: bool) -> Expr {
    match (bit, value.literal) {
        (true, Some(0)) => Expr::new(ExprKind::Bool(false)),
        (true, Some(1)) => Expr::new(ExprKind::Bool(true)),
        _ => value.expr.clone(),
    }
}

/// Returns a name expression.
fn name_expr(name: &str) -> Expr {
    Expr::new(ExprKind::Name(name.to_string()))
}

/// Returns `base.field`.
fn member(base: Expr, field: &str) -> Expr {
    Expr::new(ExprKind::Member {
        base: Box::new(base),
        field: field.to_string(),
    })
}

/// Returns a function call.
fn call(name: &str, arguments: Vec<Expr>) -> Expr {
    Expr::new(ExprKind::Call {
        name: name.to_string(),
        arguments,
    })
}

/// Returns a binary operation.
fn binary(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::new(ExprKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}
