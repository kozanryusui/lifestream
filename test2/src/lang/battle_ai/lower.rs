//! Lowers `battle_ai 1` entry bodies to bytecode.
//!
//! Expressions become stack code with the operands in source order and
//! each literal in its smallest width (`0x60` to `0x62`). Blocks use these
//! layouts, which [`super::raise`] reads back:
//!
//! | Source | Layout |
//! | --- | --- |
//! | `if C { then }` | `C, 0x70 → E, then, E:` |
//! | `if C { then } else { otherwise }` | `C, 0x70 → L, then, 0x72 → E, L: otherwise, E:` |
//! | `while C { body }` | `T: C, 0x70 → X, body, 0x72 → T, X:` |
//! | `loop { body }` | `T: body, 0x72 → T, X:`; `break` is `0x72 → X` |
//! | `switch V { ... }` | `V`, the statements before the first case, then per case: a jump into the body that skips the test (not for the first case), the test `N, 0x71 → next test`, the body, and `0x72 → close` unless the body ends with `fallthrough`; `default` has the skip jump and the body; `close: 0x91` |
//!
//! The closing brace of an entry is `end` (`0x73`) unless the entry ends
//! with `fallthrough`.

use super::elements;
use super::names::{Location, Names, Symbol};
use super::{
    COMMAND_ENEMY_ATTACK, COMMAND_NAMES, COMMAND_RUN_ENTRY, COMMAND_WAIT_MESSAGE, KIND_NAMES,
};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::lang::statement::{Argument, ArgumentValue, Statement};
use crate::memory::{SavedNames, SavedSymbol, SavedType};
use crate::source::Span;
use crate::structure::Node;
use crate::syntax::expr::{BinaryOp, Expr, ExprKind, UnaryOp};

use lifestream_vm_battle::instruction::{Arithmetic, Boolean, Comparison, Instruction, ValueWidth};
use std::collections::HashMap;

/// Holds the names that an entry body can use.
pub struct Scope<'a> {
    /// Memory names of the owner.
    pub names: &'a Names,
    /// Saved memory names of the catalog.
    pub catalog: &'a SavedNames,
    /// Encoded texts of the owner's text file by name, without the `0xff` terminator.
    pub texts: &'a HashMap<String, Vec<u8>>,
    /// Entry kinds of the `name[N]` entry names of the file, by name.
    pub entries: &'a HashMap<String, u32>,
}

/// Describes an operation before jump targets are known.
enum Op {
    /// An instruction without a jump target.
    Instruction(Instruction),
    /// A jump to a label.
    Jump {
        /// Jump opcode: `0x70`, `0x71`, or `0x72`.
        opcode: u8,
        /// Target label.
        label: usize,
    },
    /// The position of a label.
    Mark(usize),
}

/// Returns the bytecode of an entry body and its warnings.
///
/// Fails with all diagnostics when one of them is an error.
pub fn lower(
    nodes: &[Node<Statement>],
    scope: &Scope,
) -> Result<(Vec<u8>, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut lowering = Lowering {
        scope,
        ops: Vec::new(),
        labels: 0,
        named: HashMap::new(),
        exits: Vec::new(),
        diagnostics: Vec::new(),
    };
    collect_labels(nodes, &mut lowering);
    let falls_through = matches!(nodes.last(), Some(Node::Fallthrough(_)));
    let body = match falls_through {
        true => nodes.get(..nodes.len() - 1).unwrap_or(&[]),
        false => nodes,
    };
    lowering.block(body);
    if !falls_through {
        lowering.ops.push(Op::Instruction(Instruction::End));
    }
    if lowering
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
    {
        return Err(lowering.diagnostics);
    }
    assemble(&lowering.ops).map(|bytes| (bytes, lowering.diagnostics))
}

/// Gives each source label of the nodes an id, and reports duplicates.
fn collect_labels(nodes: &[Node<Statement>], lowering: &mut Lowering) {
    for node in nodes {
        match node {
            Node::Label { name, span } => {
                if lowering.named.contains_key(name) {
                    lowering.diagnostics.push(Diagnostic::error(
                        Code::Name,
                        span.clone(),
                        format!("label `@{name}` is defined twice"),
                    ));
                    continue;
                }
                let id = lowering.label();
                lowering.named.insert(name.clone(), id);
            }
            Node::If {
                then, otherwise, ..
            } => {
                collect_labels(then, lowering);
                if let Some(otherwise) = otherwise {
                    collect_labels(otherwise, lowering);
                }
            }
            Node::While { body, .. } | Node::Loop { body, .. } => collect_labels(body, lowering),
            Node::Switch {
                prelude,
                cases,
                default,
                ..
            } => {
                collect_labels(prelude, lowering);
                for case in cases {
                    collect_labels(&case.body, lowering);
                }
                if let Some(default) = default {
                    collect_labels(default, lowering);
                }
            }
            _ => {}
        }
    }
}

/// Returns the bytes of operations with resolved jump targets.
fn assemble(ops: &[Op]) -> Result<Vec<u8>, Vec<Diagnostic>> {
    let error = |message: String| vec![Diagnostic::error(Code::Capacity, 0..0, message)];
    // Every jump has three bytes, so the label positions follow from one pass.
    let mut positions: HashMap<usize, usize> = HashMap::new();
    let mut pc = 0;
    let mut scratch = Vec::new();
    for op in ops {
        match op {
            Op::Instruction(instruction) => {
                scratch.clear();
                instruction
                    .encode(&mut scratch)
                    .map_err(|found| error(format!("{found:#}")))?;
                pc += scratch.len();
            }
            Op::Jump { .. } => pc += 3,
            Op::Mark(label) => {
                positions.insert(*label, pc);
            }
        }
    }
    let mut bytes = Vec::with_capacity(pc);
    for op in ops {
        match op {
            Op::Instruction(instruction) => instruction
                .encode(&mut bytes)
                .map_err(|found| error(format!("{found:#}")))?,
            Op::Jump { opcode, label } => {
                let target = positions
                    .get(label)
                    .and_then(|position| u16::try_from(*position).ok())
                    .ok_or_else(|| {
                        error("a jump target is outside the 16-bit range".to_string())
                    })?;
                bytes.push(*opcode);
                bytes.extend_from_slice(&target.to_le_bytes());
            }
            Op::Mark(_) => {}
        }
    }
    Ok(bytes)
}

/// Returns the literal of a value in its smallest width, or `None` above 24 bits.
fn literal(value: u32) -> Option<Instruction> {
    let width = match value {
        0..=0xff => ValueWidth::Byte,
        0x100..=0xffff => ValueWidth::Word,
        0x1_0000..=0xff_ffff => ValueWidth::Dword,
        _ => return None,
    };
    Some(Instruction::Literal { width, value })
}

/// Lists the commands with their argument names.
pub const COMMANDS: [(&str, &[&str]); 10] = [
    ("action.queue", &["command", "attack"]),
    ("action.queue_entry", &["entry"]),
    ("text.show", &["text"]),
    ("text.wait", &[]),
    ("saved.read", &["from", "index"]),
    ("saved.write", &["to", "index"]),
    ("actors.copy", &["to", "from"]),
    ("element.response", &["actors", "elements"]),
    ("party.alias", &["group"]),
    ("debug.print", &["text", "values"]),
];

/// Holds the state of lowering an entry body.
struct Lowering<'a, 'b> {
    /// Names of the owner.
    scope: &'a Scope<'b>,
    /// Operations so far.
    ops: Vec<Op>,
    /// Number of labels given out.
    labels: usize,
    /// Label ids of the source labels.
    named: HashMap<String, usize>,
    /// Exit labels of the enclosing loops, innermost last.
    exits: Vec<usize>,
    /// Problems found.
    diagnostics: Vec<Diagnostic>,
}

impl Lowering<'_, '_> {
    /// Returns a new label id.
    fn label(&mut self) -> usize {
        self.labels += 1;
        self.labels
    }

    /// Adds an instruction.
    fn emit(&mut self, instruction: Instruction) {
        self.ops.push(Op::Instruction(instruction));
    }

    /// Adds a jump.
    fn jump(&mut self, opcode: u8, label: usize) {
        self.ops.push(Op::Jump { opcode, label });
    }

    /// Adds an error.
    fn error(&mut self, code: Code, span: &Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(code, span.clone(), message));
    }

    /// Adds a warning.
    fn warning(&mut self, code: Code, span: &Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::warning(code, span.clone(), message));
    }

    /// Returns the value of a literal or a constant name.
    fn constant(&self, expr: &Expr) -> Option<i64> {
        match &expr.kind {
            ExprKind::Integer(number) => Some(*number),
            ExprKind::Name(name) => match self.scope.names.resolve(name) {
                Some(Symbol::Constant(value)) => Some(*value),
                _ => None,
            },
            _ => None,
        }
    }

    /// Lowers the nodes of a block.
    fn block(&mut self, nodes: &[Node<Statement>]) {
        for node in nodes {
            self.node(node);
        }
    }

    /// Lowers a node.
    fn node(&mut self, node: &Node<Statement>) {
        match node {
            Node::Statement(statement) => self.statement(statement),
            Node::Label { name, .. } => {
                if let Some(id) = self.named.get(name).copied() {
                    self.ops.push(Op::Mark(id));
                }
            }
            Node::If {
                condition,
                then,
                otherwise,
                ..
            } => {
                self.value(condition);
                let skip = self.label();
                self.jump(0x70, skip);
                self.block(then);
                match otherwise {
                    Some(otherwise) => {
                        let end = self.label();
                        self.jump(0x72, end);
                        self.ops.push(Op::Mark(skip));
                        self.block(otherwise);
                        self.ops.push(Op::Mark(end));
                    }
                    None => self.ops.push(Op::Mark(skip)),
                }
            }
            Node::While {
                condition, body, ..
            } => {
                let top = self.label();
                let exit = self.label();
                self.ops.push(Op::Mark(top));
                self.value(condition);
                self.jump(0x70, exit);
                self.exits.push(exit);
                self.block(body);
                self.exits.pop();
                self.jump(0x72, top);
                self.ops.push(Op::Mark(exit));
            }
            Node::Loop { body, .. } => {
                let top = self.label();
                let exit = self.label();
                self.ops.push(Op::Mark(top));
                self.exits.push(exit);
                self.block(body);
                self.exits.pop();
                self.jump(0x72, top);
                self.ops.push(Op::Mark(exit));
            }
            Node::Switch {
                value,
                prelude,
                cases,
                default,
                span,
            } => {
                self.value(value);
                self.block(prelude);
                let close = self.label();
                let tests: Vec<usize> = cases.iter().map(|_| self.label()).collect();
                let default_body = self.label();
                for (position, case) in cases.iter().enumerate() {
                    let body = self.label();
                    if position > 0 {
                        self.jump(0x72, body);
                    }
                    if let Some(test) = tests.get(position) {
                        self.ops.push(Op::Mark(*test));
                    }
                    match &case.value.kind {
                        ExprKind::Integer(number) => {
                            match u32::try_from(*number).ok().and_then(literal) {
                                Some(instruction) => self.emit(instruction),
                                None => self.error(
                                    Code::Range,
                                    &case.value.span,
                                    "a case value is 0 to 16777215",
                                ),
                            }
                        }
                        _ => self.error(Code::Kind, &case.value.span, "a case value is an integer"),
                    }
                    let next = match (tests.get(position + 1), default) {
                        (Some(test), _) => *test,
                        (None, Some(_)) => default_body,
                        (None, None) => close,
                    };
                    self.jump(0x71, next);
                    self.ops.push(Op::Mark(body));
                    self.case_body(&case.body, close);
                }
                if let Some(default) = default {
                    self.jump(0x72, default_body);
                    self.ops.push(Op::Mark(default_body));
                    self.case_body(default, close);
                }
                if cases.is_empty() {
                    self.error(Code::Syntax, span, "a `switch` needs at least one `case`");
                }
                self.ops.push(Op::Mark(close));
                self.emit(Instruction::Discard);
            }
            Node::Break(span) => match self.exits.last().copied() {
                Some(exit) => self.jump(0x72, exit),
                None => self.error(Code::Branch, span, "`break` outside a loop"),
            },
            Node::Fallthrough(span) => self.error(
                Code::Branch,
                span,
                "`fallthrough` ends a `case` or `default` body or an entry",
            ),
            Node::End(_) => self.emit(Instruction::End),
            Node::Goto {
                label,
                unless,
                span,
            } => {
                let Some(id) = self.named.get(label).copied() else {
                    self.error(
                        Code::Name,
                        span,
                        format!("label `@{label}` is not defined in this entry"),
                    );
                    return;
                };
                match unless {
                    Some(condition) => {
                        self.value(condition);
                        self.jump(0x70, id);
                    }
                    None => self.jump(0x72, id),
                }
            }
        }
    }

    /// Lowers a case body: a final `fallthrough` leaves out the jump to `close`.
    fn case_body(&mut self, body: &[Node<Statement>], close: usize) {
        match body.split_last() {
            Some((Node::Fallthrough(_), rest)) => self.block(rest),
            _ => {
                self.block(body);
                self.jump(0x72, close);
            }
        }
    }

    /// Lowers an assignment or a command.
    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign { target, value, .. } => {
                self.destination(target);
                self.value(value);
                self.emit(Instruction::Store);
            }
            Statement::Command {
                name,
                arguments,
                span,
            } => self.command(name, arguments, span),
            Statement::Request { span, .. } | Statement::Keyword { span, .. } => {
                self.error(Code::Syntax, span, "battle AI has no such statement")
            }
            Statement::Comment(_) => {}
        }
    }

    /// Lowers a store destination: a name, `mask.field`, or `all.field`.
    fn destination(&mut self, target: &Expr) {
        match &target.kind {
            ExprKind::Name(name) => match self.memory(name, &target.span) {
                Some(location) if !location.is_status() => self.immediate(&location),
                Some(_) => self.error(
                    Code::Kind,
                    &target.span,
                    format!("`{name}` is a status field; store it through a mask: `self.{name}`"),
                ),
                None => {}
            },
            ExprKind::Member { base, field } => {
                let Some(field_location) = self.status_field(field, &target.span) else {
                    return;
                };
                match &base.kind {
                    ExprKind::Name(mask) if mask == "all" => self.immediate(&field_location),
                    ExprKind::Name(mask) => {
                        let Some(mask_location) = self.memory(mask, &base.span) else {
                            return;
                        };
                        if mask_location.is_status() {
                            self.error(
                                Code::Kind,
                                &base.span,
                                format!("`{mask}` is a status field, not a mask"),
                            );
                            return;
                        }
                        self.immediate(&mask_location);
                        self.immediate(&field_location);
                        self.emit(Instruction::NarrowMask);
                    }
                    _ => self.error(
                        Code::Kind,
                        &base.span,
                        "the game reads the store mask from memory; assign it to a variable first",
                    ),
                }
            }
            _ => self.error(
                Code::Kind,
                &target.span,
                "expected a memory name or `mask.field`",
            ),
        }
    }

    /// Adds the destination operand of a location.
    fn immediate(&mut self, location: &Location) {
        self.emit(Instruction::Immediate {
            width: location.width.code(),
            value: location.address,
        });
    }

    /// Returns the location of a memory name, or reports it.
    fn memory(&mut self, name: &str, span: &Span) -> Option<Location> {
        match self.scope.names.resolve(name) {
            Some(Symbol::Memory(location)) => Some(location.clone()),
            Some(Symbol::Constant(_)) => {
                self.error(
                    Code::Kind,
                    span,
                    format!("`{name}` is a constant, not memory"),
                );
                None
            }
            None => {
                self.error(Code::Name, span, format!("unknown name `{name}`"));
                None
            }
        }
    }

    /// Returns the location of a status field name, or reports it.
    fn status_field(&mut self, name: &str, span: &Span) -> Option<Location> {
        let location = self.memory(name, span)?;
        if !location.is_status() {
            self.error(Code::Kind, span, format!("`{name}` is not a status field"));
            return None;
        }
        Some(location)
    }

    /// Lowers an expression that leaves a value on the stack.
    fn value(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Integer(number) => match u32::try_from(*number).ok().and_then(literal) {
                Some(instruction) => self.emit(instruction),
                None => self.error(Code::Range, &expr.span, format!("{number} is outside 0 to 16777215")),
            },
            ExprKind::Bool(value) => self.emit(Instruction::Literal {
                width: ValueWidth::Byte,
                value: u32::from(*value),
            }),
            ExprKind::Name(name) => match self.scope.names.resolve(name) {
                Some(Symbol::Constant(value)) => match u32::try_from(*value).ok().and_then(literal) {
                    Some(instruction) => self.emit(instruction),
                    None => self.error(Code::Range, &expr.span, format!("`{name}` is outside 0 to 16777215")),
                },
                Some(Symbol::Memory(location)) if location.is_status() => self.error(
                    Code::Kind,
                    &expr.span,
                    format!("read the status field `{name}` through a mask: `self.{name}` or `all.{name}`"),
                ),
                Some(Symbol::Memory(location)) => self.emit(Instruction::Load {
                    width: location.width.value_width(),
                    address: location.address,
                }),
                None => self.error(Code::Name, &expr.span, format!("unknown name `{name}`")),
            },
            ExprKind::Member { base, field } => {
                let Some(location) = self.status_field(field, &expr.span) else {
                    return;
                };
                let all = matches!(&base.kind, ExprKind::Name(name) if name == "all");
                if !all {
                    self.value(base);
                }
                self.emit(Instruction::Load {
                    width: location.width.value_width(),
                    address: location.address,
                });
                if !all {
                    self.emit(Instruction::NarrowMask);
                }
            }
            ExprKind::Call { name, arguments } => {
                let (count, instruction) = match name.as_str() {
                    "random" => (0, Instruction::RandomWord),
                    "pick_one" => (1, Instruction::RandomMaskBit),
                    "count" | "first" => (1, Instruction::CountMaskOrFirst),
                    "highest" => (1, Instruction::MaximumActors),
                    "lowest" => (1, Instruction::MinimumActors),
                    "mp_cost" => (1, Instruction::AttackMpCost),
                    "actor" => (1, Instruction::ActorIndexMask),
                    _ => {
                        self.error(Code::Name, &expr.span, format!("unknown function `{name}`"));
                        return;
                    }
                };
                if arguments.len() != count {
                    self.error(
                        Code::Argument,
                        &expr.span,
                        format!("`{name}` takes {count} argument{}", if count == 1 { "" } else { "s" }),
                    );
                    return;
                }
                for argument in arguments {
                    self.value(argument);
                }
                self.emit(instruction);
            }
            ExprKind::Unary { op, operand } => {
                self.value(operand);
                match op {
                    UnaryOp::Not => self.emit(Instruction::Boolean {
                        operation: Boolean::Not,
                    }),
                    UnaryOp::BitNot => self.emit(Instruction::BitNot),
                    UnaryOp::Negate => self.error(Code::Kind, &expr.span, "battle AI has no negation"),
                }
            }
            ExprKind::Binary { op, left, right } => {
                if matches!(op, BinaryOp::Divide | BinaryOp::Modulo) {
                    match self.constant(right) {
                        Some(0) => self.error(
                            Code::Dynamic,
                            &right.span,
                            "the divisor is 0; a division by zero has no defined result",
                        ),
                        Some(_) => {}
                        None => self.warning(
                            Code::Dynamic,
                            &right.span,
                            "divisor can be zero; a division by zero has no defined result",
                        ),
                    }
                }
                // Arithmetic on two constants wraps to the larger literal width.
                if let (Some(a), Some(b)) = (self.constant(left), self.constant(right)) {
                    let exact = match op {
                        BinaryOp::Add => Some(a + b),
                        BinaryOp::Subtract => Some(a - b),
                        BinaryOp::Multiply => a.checked_mul(b),
                        _ => None,
                    };
                    let mask = match a.max(b) {
                        0..=0xff => 0xff,
                        0x100..=0xffff => 0xffff,
                        _ => 0xff_ffff,
                    };
                    match exact {
                        Some(exact) if (0..=mask).contains(&exact) => {}
                        Some(exact) => self.warning(
                            Code::Represent,
                            &expr.span,
                            format!("the result {exact} wraps to {}", exact & mask),
                        ),
                        None if matches!(op, BinaryOp::Multiply) => {
                            self.warning(Code::Represent, &expr.span, "the product wraps")
                        }
                        None => {}
                    }
                }
                self.value(left);
                self.value(right);
                let instruction = match op {
                    BinaryOp::Add => arithmetic(Arithmetic::Add),
                    BinaryOp::Subtract => arithmetic(Arithmetic::Subtract),
                    BinaryOp::Multiply => arithmetic(Arithmetic::Multiply),
                    BinaryOp::Divide => arithmetic(Arithmetic::Divide),
                    BinaryOp::Modulo => arithmetic(Arithmetic::Modulo),
                    BinaryOp::BitAnd => arithmetic(Arithmetic::BitAnd),
                    BinaryOp::BitOr => arithmetic(Arithmetic::BitOr),
                    BinaryOp::Equal => compare(Comparison::Equal),
                    BinaryOp::NotEqual => compare(Comparison::NotEqual),
                    BinaryOp::GreaterOrEqual => compare(Comparison::GreaterOrEqual),
                    BinaryOp::LessOrEqual => compare(Comparison::LessOrEqual),
                    BinaryOp::Greater => compare(Comparison::Greater),
                    BinaryOp::Less => compare(Comparison::Less),
                    BinaryOp::And => Instruction::Boolean {
                        operation: Boolean::And,
                    },
                    BinaryOp::Or => Instruction::Boolean {
                        operation: Boolean::Or,
                    },
                    BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                        self.error(Code::Kind, &expr.span, "battle AI has no `<<` and `>>`");
                        return;
                    }
                };
                self.emit(instruction);
            }
        }
    }

    /// Lowers a command.
    fn command(&mut self, name: &str, arguments: &[Argument], span: &Span) {
        let Some((_, allowed)) = COMMANDS.iter().find(|(command, _)| *command == name) else {
            self.error(Code::Name, span, format!("unknown command `{name}`"));
            return;
        };
        let mut given: HashMap<&str, &ArgumentValue> = HashMap::new();
        for argument in arguments {
            if !allowed.contains(&argument.name.as_str()) {
                self.error(
                    Code::Argument,
                    &argument.span,
                    format!("`{name}` has no argument `{}`", argument.name),
                );
            } else if given
                .insert(argument.name.as_str(), &argument.value)
                .is_some()
            {
                self.error(
                    Code::Argument,
                    &argument.span,
                    format!("argument `{}` is given twice", argument.name),
                );
            }
        }
        // Returns the expression of an argument, or reports it missing.
        let expr = |lowering: &mut Self, argument: &str| -> Option<Expr> {
            match given.get(argument) {
                Some(ArgumentValue::Expr(value)) => Some(value.clone()),
                Some(_) => {
                    lowering.error(
                        Code::Kind,
                        span,
                        format!("argument `{argument}` is an expression"),
                    );
                    None
                }
                None => {
                    lowering.error(
                        Code::Argument,
                        span,
                        format!("`{name}` needs the argument `{argument}`"),
                    );
                    None
                }
            }
        };
        match name {
            "action.queue" => {
                match given.get("command") {
                    None => self.emit(Instruction::Literal {
                        width: ValueWidth::Byte,
                        value: COMMAND_ENEMY_ATTACK,
                    }),
                    Some(ArgumentValue::Expr(value)) => {
                        let id = match &value.kind {
                            ExprKind::Name(command) => COMMAND_NAMES
                                .iter()
                                .position(|known| !known.is_empty() && known == command),
                            _ => None,
                        };
                        match id.and_then(|id| literal(id as u32)) {
                            Some(instruction) => self.emit(instruction),
                            None => self.value(value),
                        }
                    }
                    Some(_) => self.error(Code::Kind, span, "argument `command` is an expression"),
                }
                if let Some(attack) = expr(self, "attack") {
                    self.value(&attack);
                }
                self.emit(Instruction::QueueAction);
            }
            "action.queue_entry" => {
                let Some(entry) = expr(self, "entry") else {
                    return;
                };
                let kind = match &entry.kind {
                    ExprKind::Name(name) => self
                        .scope
                        .entries
                        .get(name)
                        .copied()
                        .or_else(|| entry_kind(name)),
                    _ => None,
                };
                match kind {
                    Some(kind) => {
                        self.emit(Instruction::Literal {
                            width: ValueWidth::Byte,
                            value: COMMAND_RUN_ENTRY,
                        });
                        self.emit(Instruction::Literal {
                            width: ValueWidth::Byte,
                            value: kind,
                        });
                        self.emit(Instruction::QueueAction);
                    }
                    None => self.error(
                        Code::Entry,
                        &entry.span,
                        "`entry` is an entry name such as `kind15`",
                    ),
                }
            }
            "text.wait" => {
                self.emit(Instruction::Literal {
                    width: ValueWidth::Byte,
                    value: COMMAND_WAIT_MESSAGE,
                });
                self.emit(Instruction::Literal {
                    width: ValueWidth::Byte,
                    value: 0,
                });
                self.emit(Instruction::QueueAction);
            }
            "text.show" => {
                let Some(text) = expr(self, "text") else {
                    return;
                };
                let ExprKind::Name(text_name) = &text.kind else {
                    self.error(Code::Kind, &text.span, "`text` is the name of a text block");
                    return;
                };
                match self.scope.texts.get(text_name) {
                    Some(bytes) => {
                        let mut bytes = bytes.clone();
                        bytes.push(0xff);
                        self.emit(Instruction::Text { bytes });
                    }
                    None => self.error(
                        Code::Name,
                        &text.span,
                        format!("the owner's text file has no text `{text_name}`"),
                    ),
                }
            }
            "saved.read" | "saved.write" => {
                let (direction, named) = match name {
                    "saved.read" => (0, "from"),
                    _ => (1, "to"),
                };
                self.emit(Instruction::Literal {
                    width: ValueWidth::Byte,
                    value: direction,
                });
                match (given.get(named), given.get("index")) {
                    (Some(ArgumentValue::Expr(value)), None) => self.saved_byte(value),
                    (None, Some(ArgumentValue::Expr(value))) => {
                        match value.kind {
                            ExprKind::Integer(_) => self.error(
                                Code::Memory,
                                &value.span,
                                format!("name the saved byte with `{named}` instead of a constant `index`"),
                            ),
                            _ => self.warning(
                                Code::Dynamic,
                                &value.span,
                                "a computed index above 1279 reaches memory outside the saved banks",
                            ),
                        }
                        self.value(value);
                    }
                    _ => self.error(
                        Code::Argument,
                        span,
                        format!("`{name}` needs either `{named}` or `index`"),
                    ),
                }
                self.emit(Instruction::TransferByte);
            }
            "actors.copy" | "element.response" | "party.alias" => {
                let (names, instruction): (&[&str], Instruction) = match name {
                    "actors.copy" => (&["to", "from"], Instruction::CopyActorState),
                    "element.response" => (&["actors", "elements"], Instruction::ElementResponse),
                    _ => (&["group"], Instruction::PartyAlias),
                };
                for argument in names {
                    if let Some(value) = expr(self, argument) {
                        let value = match *argument {
                            "elements" => elements::resolve(&value),
                            _ => value,
                        };
                        self.value(&value);
                    }
                }
                self.emit(instruction);
            }
            _ => {
                let text = match given.get("text") {
                    Some(ArgumentValue::String(bytes)) if !bytes.contains(&0) => bytes.clone(),
                    Some(_) => {
                        self.error(Code::Kind, span, "`text` is a string without `\\u{0}`");
                        return;
                    }
                    None => {
                        self.error(
                            Code::Argument,
                            span,
                            "`debug.print` needs the argument `text`",
                        );
                        return;
                    }
                };
                let values: Vec<Expr> = match given.get("values") {
                    None => Vec::new(),
                    Some(ArgumentValue::Expr(value)) => vec![value.clone()],
                    Some(ArgumentValue::Tuple(values)) => values.clone(),
                    Some(ArgumentValue::String(_)) => {
                        self.error(Code::Kind, span, "`values` is a tuple or an expression");
                        return;
                    }
                };
                let Ok(count) = u8::try_from(values.len())
                    .map_err(|_| ())
                    .and_then(|count| match count <= 17 {
                        true => Ok(count),
                        false => Err(()),
                    })
                else {
                    self.error(Code::Range, span, "`debug.print` takes at most 17 values");
                    return;
                };
                for value in &values {
                    self.value(value);
                }
                self.emit(Instruction::DiscardArguments {
                    count,
                    text: Some(text),
                });
            }
        }
    }

    /// Lowers the saved byte index of a saved `u8` name.
    fn saved_byte(&mut self, value: &Expr) {
        let ExprKind::Name(name) = &value.kind else {
            self.error(
                Code::Kind,
                &value.span,
                "expected the name of a saved `u8` variable",
            );
            return;
        };
        let declaration = self
            .scope
            .names
            .saved
            .declarations
            .get(name)
            .or_else(|| self.scope.catalog.declarations.get(name));
        match declaration.map(|declaration| &declaration.symbol) {
            Some(SavedSymbol::Variable {
                at,
                kind: SavedType::U8,
            }) => {
                let index = at.index();
                match literal(index) {
                    Some(instruction) => self.emit(instruction),
                    None => self.error(Code::Range, &value.span, "saved byte index out of range"),
                }
            }
            Some(_) => self.error(
                Code::Kind,
                &value.span,
                format!("`{name}` is not a saved `u8` variable"),
            ),
            None => self.error(
                Code::Name,
                &value.span,
                format!("unknown saved variable `{name}`"),
            ),
        }
    }
}

/// Returns the kind of an entry name: `setup` to `before_action` for kinds 0 to 7, `kind8` to `kind15` for the others.
pub fn entry_kind(name: &str) -> Option<u32> {
    if let Some(position) = KIND_NAMES.iter().position(|kind| *kind == name) {
        return Some(position as u32);
    }
    name.strip_prefix("kind")
        .filter(|number| !number.starts_with('0'))
        .and_then(|number| number.parse::<u32>().ok())
        .filter(|kind| (8..16).contains(kind))
}

/// Returns an arithmetic instruction.
fn arithmetic(operation: Arithmetic) -> Instruction {
    Instruction::Arithmetic { operation }
}

/// Returns a comparison instruction.
fn compare(operation: Comparison) -> Instruction {
    Instruction::Compare { operation }
}
