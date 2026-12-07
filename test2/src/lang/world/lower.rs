//! Lowers `world 1` entry bodies to event words.
//!
//! A statement with an expression starts with `reset` (`0x100`); a command
//! without arguments has none. Operands are pushed in source order. Blocks
//! use these layouts, which [`super::raise`] reads back; targets are
//! absolute word addresses:
//!
//! | Source | Layout |
//! | --- | --- |
//! | `if C { A }` | `reset, C, 0x201 → E, A, E:` |
//! | `if C { A } else { B }` | `reset, C, 0x201 → L, A, 0x200 → E, L: B, E:` |
//! | `while C { A }` | `T: reset, C, 0x201 → X, A, 0x200 → T, X:` |
//! | `loop { A }` | `T: A, 0x200 → T, X:`; `break` is `0x200 → X` |
//! | `goto @L`, `goto @L unless C` | `0x200 → L`, `reset, C, 0x201 → L` |
//! | `return`, closing brace | `0x203` |
//!
//! `model.advance(frames=N)` is `countdown` and `countdown.run`;
//! `model.position(mesh=..., local=...)` is `model.mesh` and `model.local`.

use super::names::{
    command_by_name, model_number, ArgumentKind, Names, Reference, Symbol, LITERAL,
};
use crate::diagnostic::{Code, Diagnostic};
use crate::lang::statement::{Argument, ArgumentValue, RequestTarget, Statement};
use crate::memory::SavedNames;
use crate::source::Span;
use crate::structure::Node;
use crate::syntax::expr::{BinaryOp, Expr, ExprKind, UnaryOp};
use lifestream_vm_world::opcode::operator::Operator;

use std::collections::HashMap;

/// Holds the names that an entry body can use.
pub struct Scope<'a> {
    /// Names of the world program.
    pub names: &'a Names,
    /// Saved memory names of the catalog.
    pub catalog: &'a SavedNames,
    /// Message index of each text name of `world/en.fftext`.
    pub texts: &'a HashMap<String, u16>,
}

/// Describes a word before jump targets are known.
enum Op {
    /// Program word that lowering emits as is.
    Word(u16),
    /// A jump word followed by its target label.
    Jump {
        /// Jump word: `0x200` or `0x201`.
        word: u16,
        /// Target label.
        label: usize,
    },
    /// The position of a label.
    Mark(usize),
}

/// Returns the words of an entry body that starts at word address `base`.
pub fn lower(
    nodes: &[Node<Statement>],
    scope: &Scope,
    base: u16,
) -> Result<Vec<u16>, Vec<Diagnostic>> {
    let mut lowering = Lowering {
        scope,
        ops: Vec::new(),
        labels: 0,
        named: HashMap::new(),
        exits: Vec::new(),
        diagnostics: Vec::new(),
    };
    lowering.collect_labels(nodes);
    lowering.block(nodes);
    lowering.ops.push(Op::Word(0x203));
    if !lowering.diagnostics.is_empty() {
        return Err(lowering.diagnostics);
    }
    let mut positions = HashMap::new();
    let mut pc = usize::from(base);
    for op in &lowering.ops {
        match op {
            Op::Word(_) => pc += 1,
            Op::Jump { .. } => pc += 2,
            Op::Mark(label) => {
                positions.insert(*label, pc);
            }
        }
    }
    let mut words = Vec::new();
    for op in &lowering.ops {
        match op {
            Op::Word(word) => words.push(*word),
            Op::Jump { word, label } => {
                let target = positions
                    .get(label)
                    .and_then(|position| u16::try_from(*position).ok())
                    .ok_or_else(|| {
                        vec![Diagnostic::error(
                            Code::Capacity,
                            0..0,
                            "a jump target exceeds the word range",
                        )]
                    })?;
                words.push(*word);
                words.push(target);
            }
            Op::Mark(_) => {}
        }
    }
    Ok(words)
}

/// Holds the state of lowering an entry body.
struct Lowering<'a, 'b> {
    /// Names of the program.
    scope: &'a Scope<'b>,
    /// Words so far.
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

    /// Adds a word.
    fn word(&mut self, word: u16) {
        self.ops.push(Op::Word(word));
    }

    /// Adds a jump.
    fn jump(&mut self, word: u16, label: usize) {
        self.ops.push(Op::Jump { word, label });
    }

    /// Adds an error.
    fn error(&mut self, code: Code, span: &Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(code, span.clone(), message));
    }

    /// Gives each source label an id and reports duplicates.
    fn collect_labels(&mut self, nodes: &[Node<Statement>]) {
        for node in nodes {
            match node {
                Node::Label { name, span } => {
                    if self.named.contains_key(name) {
                        self.error(
                            Code::Name,
                            span,
                            format!("label `@{name}` is defined twice"),
                        );
                        continue;
                    }
                    let id = self.label();
                    self.named.insert(name.clone(), id);
                }
                Node::If {
                    then, otherwise, ..
                } => {
                    self.collect_labels(then);
                    if let Some(otherwise) = otherwise {
                        self.collect_labels(otherwise);
                    }
                }
                Node::While { body, .. } | Node::Loop { body, .. } => self.collect_labels(body),
                Node::Switch { span, .. } => {
                    self.error(Code::Syntax, span, "world scripts have no `switch`")
                }
                _ => {}
            }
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
                self.word(0x100);
                self.value(condition);
                let skip = self.label();
                self.jump(0x201, skip);
                self.block(then);
                match otherwise {
                    Some(otherwise) => {
                        let end = self.label();
                        self.jump(0x200, end);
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
                self.word(0x100);
                self.value(condition);
                self.jump(0x201, exit);
                self.exits.push(exit);
                self.block(body);
                self.exits.pop();
                self.jump(0x200, top);
                self.ops.push(Op::Mark(exit));
            }
            Node::Loop { body, .. } => {
                let top = self.label();
                let exit = self.label();
                self.ops.push(Op::Mark(top));
                self.exits.push(exit);
                self.block(body);
                self.exits.pop();
                self.jump(0x200, top);
                self.ops.push(Op::Mark(exit));
            }
            Node::Switch { .. } => {}
            Node::Break(span) => match self.exits.last().copied() {
                Some(exit) => self.jump(0x200, exit),
                None => self.error(Code::Branch, span, "`break` outside a loop"),
            },
            Node::Fallthrough(span) => self.error(
                Code::Branch,
                span,
                "world entries are self-contained; code cannot continue into another entry",
            ),
            Node::End(_) => self.word(0x203),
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
                        self.word(0x100);
                        self.value(condition);
                        self.jump(0x201, id);
                    }
                    None => self.jump(0x200, id),
                }
            }
        }
    }

    /// Lowers a statement that is not control flow.
    fn statement(&mut self, statement: &Statement) {
        match statement {
            Statement::Assign { target, value } => {
                self.word(0x100);
                match &target.kind {
                    ExprKind::Name(name) => {
                        match self.scope.names.resolve(name, self.scope.catalog) {
                            Ok(Symbol::Memory(reference)) => self.push(&reference),
                            Ok(Symbol::System(_)) => self.error(
                                Code::Memory,
                                &target.span,
                                format!("system value `{name}` is read-only"),
                            ),
                            Ok(Symbol::Constant(_)) => self.error(
                                Code::Kind,
                                &target.span,
                                format!("`{name}` is a constant"),
                            ),
                            Err(message) => self.error(Code::Name, &target.span, message),
                        }
                    }
                    _ => self.error(
                        Code::Kind,
                        &target.span,
                        "the target is a variable or a flag",
                    ),
                }
                self.value(value);
                self.word(Operator::Assign.word());
            }
            Statement::Command {
                name,
                arguments,
                span,
            } => self.command(name, arguments, span),
            Statement::Request {
                target,
                event,
                span,
            } => {
                let Some(number) = self.scope.names.event(event) else {
                    self.error(Code::Name, span, format!("unknown event `{event}`"));
                    return;
                };
                if matches!(number, 252 | 253 | 255) {
                    self.error(
                        Code::Represent,
                        span,
                        "events 252, 253, and 255 cannot be requested",
                    );
                    return;
                }
                self.word(0x100);
                match target {
                    RequestTarget::Name(name) if name == "selected" => self.literal(0xffff),
                    RequestTarget::Name(name) => match model_number(name) {
                        Some(model) => self.literal(model),
                        None => {
                            self.error(Code::Name, span, format!("unknown world model `{name}`"))
                        }
                    },
                    RequestTarget::Expr(value) => self.value(value),
                }
                // The event is the request word minus 0x204, wrapped to a byte.
                self.word(0x200 | ((u16::from(number) + 4) & 0xff));
            }
            Statement::Keyword { name, span } => match name.as_str() {
                "nop" => self.word(0x31b),
                other => self.error(Code::Syntax, span, format!("unknown statement `{other}`")),
            },
            Statement::Comment(_) => {}
        }
    }

    /// Adds a push of a reference.
    fn push(&mut self, reference: &Reference) {
        self.word(reference.tag);
        self.word(reference.payload);
    }

    /// Adds a literal push.
    fn literal(&mut self, value: u16) {
        self.word(LITERAL);
        self.word(value);
    }

    /// Lowers a command.
    fn command(&mut self, name: &str, arguments: &[Argument], span: &Span) {
        let mut given: HashMap<&str, &Argument> = HashMap::new();
        for argument in arguments {
            if given.insert(argument.name.as_str(), argument).is_some() {
                self.error(
                    Code::Argument,
                    &argument.span,
                    format!("argument `{}` is given twice", argument.name),
                );
            }
        }
        match name {
            "model.advance" => {
                self.check_names(name, &given, &["frames"]);
                self.word(0x100);
                self.expr_argument(name, &given, "frames", &ArgumentKind::Value, span);
                self.word(0x305);
                self.word(0x306);
                return;
            }
            "model.position" => {
                self.check_names(name, &given, &["mesh", "local"]);
                for (argument, word) in [("mesh", 0x308), ("local", 0x309)] {
                    self.word(0x100);
                    match given.get(argument).map(|argument| &argument.value) {
                        Some(ArgumentValue::Tuple(values)) if values.len() == 2 => {
                            for value in values {
                                self.value(value);
                            }
                        }
                        _ => self.error(
                            Code::Argument,
                            span,
                            format!("`model.position` needs `{argument}=(x, z)`"),
                        ),
                    }
                    self.word(word);
                }
                return;
            }
            "camera.mode" => {
                if given.contains_key("value") {
                    self.check_names(name, &given, &["value"]);
                    self.word(0x100);
                    self.expr_argument(name, &given, "value", &ArgumentKind::Value, span);
                } else {
                    self.check_names(name, &given, &["view", "minimap"]);
                    let part = |argument: &str| match given
                        .get(argument)
                        .map(|argument| &argument.value)
                    {
                        Some(ArgumentValue::Expr(Expr {
                            kind: ExprKind::Integer(value @ 0..=3),
                            ..
                        })) => Some(*value as u16),
                        _ => None,
                    };
                    match (part("view"), part("minimap")) {
                        (Some(view), Some(minimap)) => {
                            self.word(0x100);
                            self.literal(view | minimap << 2);
                        }
                        _ => self.error(
                            Code::Argument,
                            span,
                            "`camera.mode` needs `view` and `minimap` from 0 to 3, or `value`",
                        ),
                    }
                }
                self.word(0x319);
                return;
            }
            _ => {}
        }
        let Some(command) = command_by_name(name) else {
            self.error(Code::Name, span, format!("unknown command `{name}`"));
            return;
        };
        let names: Vec<&str> = command.arguments.iter().map(|(name, _)| *name).collect();
        self.check_names(name, &given, &names);
        if !command.arguments.is_empty() {
            self.word(0x100);
        }
        for (argument, kind) in command.arguments {
            self.expr_argument(name, &given, argument, kind, span);
        }
        self.word(command.word);
    }

    /// Reports arguments that a command does not have.
    fn check_names(&mut self, command: &str, given: &HashMap<&str, &Argument>, names: &[&str]) {
        let mut unknown: Vec<(String, Span)> = given
            .iter()
            .filter(|(name, _)| !names.contains(name))
            .map(|(name, argument)| (name.to_string(), argument.span.clone()))
            .collect();
        unknown.sort_by_key(|(_, span)| span.start);
        for (name, span) in unknown {
            self.error(
                Code::Argument,
                &span,
                format!("`{command}` has no argument `{name}`"),
            );
        }
    }

    /// Lowers an argument of a kind.
    fn expr_argument(
        &mut self,
        command: &str,
        given: &HashMap<&str, &Argument>,
        name: &str,
        kind: &ArgumentKind,
        span: &Span,
    ) {
        let value = match given.get(name).map(|argument| &argument.value) {
            Some(ArgumentValue::Expr(value)) => value,
            Some(_) => {
                self.error(
                    Code::Kind,
                    span,
                    format!("argument `{name}` is an expression"),
                );
                return;
            }
            None if *kind == ArgumentKind::Unused => {
                self.literal(0);
                return;
            }
            None => {
                self.error(
                    Code::Argument,
                    span,
                    format!("`{command}` needs the argument `{name}`"),
                );
                return;
            }
        };
        let named = match &value.kind {
            ExprKind::Name(text) => Some(text.as_str()),
            _ => None,
        };
        let literal = match (kind, named, &value.kind) {
            (ArgumentKind::Model, Some(text), _) => model_number(text),
            (ArgumentKind::Text, Some(text), _) => self.scope.texts.get(text).copied(),
            (ArgumentKind::Effect, Some(text), _) => text
                .strip_prefix("effect_")
                .and_then(|number| number.parse::<u16>().ok()),
            (ArgumentKind::Style, Some(text), _) => match text {
                "normal" => Some(0),
                "borderless" => Some(1),
                "transparent" => Some(2),
                _ => None,
            },
            (ArgumentKind::Switch, _, ExprKind::Bool(value)) => Some(u16::from(*value)),
            (ArgumentKind::Confirm, _, ExprKind::Bool(value)) => Some(u16::from(!*value)),
            _ => None,
        };
        match literal {
            Some(literal) => self.literal(literal),
            None if *kind == ArgumentKind::Text && named.is_some() => self.error(
                Code::Name,
                &value.span,
                format!("`world/en.fftext` has no text `{}`", named.unwrap_or("")),
            ),
            None => self.value(value),
        }
    }

    /// Lowers an expression.
    fn value(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Integer(number) => {
                let magnitude = number.unsigned_abs();
                match u16::try_from(magnitude) {
                    Ok(magnitude) => {
                        self.literal(magnitude);
                        if *number < 0 {
                            self.word(0x15);
                        }
                    }
                    Err(_) => self.error(
                        Code::Range,
                        &expr.span,
                        format!("{number} is outside -65535 to 65535"),
                    ),
                }
            }
            ExprKind::Bool(value) => self.literal(u16::from(*value)),
            ExprKind::Name(name) => match self.scope.names.resolve(name, self.scope.catalog) {
                Ok(Symbol::Memory(reference) | Symbol::System(reference)) => self.push(&reference),
                Ok(Symbol::Constant(value)) => self.value(&Expr {
                    kind: ExprKind::Integer(value),
                    span: expr.span.clone(),
                }),
                Err(message) => match model_number(name) {
                    Some(model) => self.literal(model),
                    None => self.error(Code::Name, &expr.span, message),
                },
            },
            ExprKind::Member { .. } => {
                self.error(Code::Kind, &expr.span, "world scripts have no members")
            }
            ExprKind::Call { name, arguments } => {
                let operator = match name.as_str() {
                    "zone_distance" => Operator::ZoneDistance,
                    "model_distance" => Operator::ModelDistance,
                    "point_distance" => Operator::PointDistance,
                    "zone_heading" => Operator::ZoneHeading,
                    _ => {
                        self.error(Code::Name, &expr.span, format!("unknown function `{name}`"));
                        return;
                    }
                };
                match arguments.as_slice() {
                    [argument] => {
                        self.value(argument);
                        self.word(operator.word());
                    }
                    _ => self.error(
                        Code::Argument,
                        &expr.span,
                        format!("`{name}` takes 1 argument"),
                    ),
                }
            }
            ExprKind::Unary { op, operand } => {
                self.value(operand);
                match op {
                    UnaryOp::Negate => self.word(Operator::Negate.word()),
                    UnaryOp::Not => self.word(Operator::Not.word()),
                    UnaryOp::BitNot => {
                        self.error(Code::Kind, &expr.span, "world scripts have no `~`")
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.value(left);
                self.value(right);
                let operator = match op {
                    BinaryOp::Multiply => Operator::Multiply,
                    BinaryOp::Add => Operator::Add,
                    BinaryOp::Subtract => Operator::Subtract,
                    BinaryOp::ShiftLeft => Operator::ShiftLeft,
                    BinaryOp::ShiftRight => Operator::ShiftRight,
                    BinaryOp::Less => Operator::Less,
                    BinaryOp::Greater => Operator::Greater,
                    BinaryOp::LessOrEqual => Operator::LessEqual,
                    BinaryOp::GreaterOrEqual => Operator::GreaterEqual,
                    BinaryOp::Equal => Operator::Equal,
                    BinaryOp::NotEqual => Operator::NotEqual,
                    BinaryOp::BitAnd => Operator::BitAnd,
                    BinaryOp::BitOr => Operator::BitOr,
                    BinaryOp::And => Operator::And,
                    BinaryOp::Or => Operator::Or,
                    BinaryOp::Divide | BinaryOp::Modulo => {
                        self.error(Code::Kind, &expr.span, "world scripts have no `/` and `%`");
                        return;
                    }
                };
                self.word(operator.word());
            }
        }
    }
}
