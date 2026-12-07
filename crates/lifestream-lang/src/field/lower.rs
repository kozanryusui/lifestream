//! Lowers the entries of field entities to code and slot tables.
//!
//! Each statement is one instruction. Blocks use these layouts, which
//! [`super::raise`] reads back:
//!
//! | Source | Layout |
//! | --- | --- |
//! | `if C { A }` | `IF C → E, A, E:` |
//! | `if C { A } else { B }` | `IF C → L, A, JMPF → E, L: B, E:` |
//! | `while C { A }` | `T: IF C → X, A, JMPB → T, X:` |
//! | `loop { A }` | `T: A, JMPB → T, X:`; `break` is `JMPF → X` |
//! | `goto @L`, `goto @L unless C`, `loop @L` | `JMPF → L`, `IF C → L`, `JMPB → L` |
//! | Closing brace of an entry | `RET` if execution can reach it |
//!
//! The entries of an entity follow [`super::layout::layout`]. Every jump uses
//! its short form unless its distance needs the long form. Stock code also
//! uses the long form for shorter distances in some places; the build report
//! lists those fields as a layout normalization.

use super::convert::{self, LowerNames};
use super::layout::{self, Block, Placed, SlotZero};
use super::opcodes::{self, Instruction};
use super::raise::falls;
use super::statement::{Condition, Statement};
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::structure::Node;

use std::collections::{BTreeSet, HashMap};

/// Describes an operation before jump targets are known.
#[derive(Clone, Debug)]
pub enum Op {
    /// An instruction without a jump.
    Instruction(Instruction),
    /// A jump to a label.
    Jump {
        /// Short form with a jump field of 1 byte.
        short: Instruction,
        /// Long form with a jump field of 2 bytes, if the instruction has one.
        long: Option<Instruction>,
        /// Target label.
        label: usize,
        /// Whether the jump goes backward.
        backward: bool,
        /// Byte range of the source line.
        span: Span,
    },
    /// The position of a label.
    Mark(usize),
}

impl Op {
    /// Returns the byte length of the operation in a form.
    pub(crate) fn length(&self, long: bool) -> usize {
        match self {
            Self::Instruction(instruction) => encoded_length(instruction),
            Self::Mark(_) => 0,
            Self::Jump {
                short, long: wide, ..
            } => match (long, wide) {
                (true, Some(wide)) => encoded_length(wide),
                _ => encoded_length(short),
            },
        }
    }
}

/// Returns the encoded length of an instruction.
fn encoded_length(instruction: &Instruction) -> usize {
    let mut bytes = Vec::new();
    match opcodes::encode(instruction, &mut bytes) {
        Ok(()) => bytes.len(),
        Err(_) => 0,
    }
}

/// Returns a `RET` instruction.
fn ret() -> Instruction {
    Instruction {
        opcode: 0x00,
        sub: None,
        mnemonic: "RET",
        values: Vec::new(),
        payload: Vec::new(),
        length: 1,
    }
}

/// Holds the state of lowering the entries of an entity file.
pub struct Lowering<'a, 'b> {
    names: &'a LowerNames<'b>,
    /// Number of labels given out.
    labels: usize,
    /// Label ids of the source labels of the entity file.
    named: HashMap<String, usize>,
    /// Exit labels of the enclosing loops, innermost last.
    exits: Vec<usize>,
    /// Problems found.
    pub diagnostics: Vec<Diagnostic>,
}

impl<'a, 'b> Lowering<'a, 'b> {
    /// Returns a lowering for an entity file that defines the labels `labels`.
    pub fn new(names: &'a LowerNames<'b>, labels: &[String]) -> Self {
        let mut lowering = Self {
            names,
            labels: 0,
            named: HashMap::new(),
            exits: Vec::new(),
            diagnostics: Vec::new(),
        };
        for label in labels {
            lowering.labels += 1;
            lowering.named.insert(label.clone(), lowering.labels);
        }
        lowering
    }

    /// Returns a new label id.
    fn label(&mut self) -> usize {
        self.labels += 1;
        self.labels
    }

    /// Returns the operations of an entry body; the closing `return` is added when execution can reach it.
    pub fn entry(&mut self, body: &[Node<Statement, Condition>]) -> Vec<Op> {
        let mut ops = Vec::new();
        let (nodes, falls_through) = match body.split_last() {
            Some((Node::Fallthrough(_), rest)) => (rest, true),
            _ => (body, false),
        };
        self.block(nodes, &mut ops);
        if !falls_through && falls(nodes) {
            ops.push(Op::Instruction(ret()));
        }
        ops
    }

    /// Returns the operations of statements that run inside other code; no `return` is added.
    pub fn splice(&mut self, body: &[Node<Statement, Condition>]) -> Vec<Op> {
        let mut ops = Vec::new();
        self.block(body, &mut ops);
        ops
    }

    /// Lowers the nodes of a block.
    fn block(&mut self, nodes: &[Node<Statement, Condition>], ops: &mut Vec<Op>) {
        for node in nodes {
            self.node(node, ops);
        }
    }

    /// Adds a forward or backward jump.
    fn jump(&mut self, backward: bool, label: usize, span: &Span, ops: &mut Vec<Op>) {
        let (short, long) = match backward {
            true => ("JMPB", "JMPBL"),
            false => ("JMPF", "JMPFL"),
        };
        if let (Some(short), Some(long)) = (convert::jump(short), convert::jump(long)) {
            ops.push(Op::Jump {
                short,
                long: Some(long),
                label,
                backward,
                span: span.clone(),
            });
        }
    }

    /// Adds a conditional jump.
    fn branch(&mut self, condition: &Condition, label: usize, span: &Span, ops: &mut Vec<Op>) {
        let short = match convert::lower_condition(condition, self.names, span, false) {
            Ok(short) => short,
            Err(mut found) => {
                self.diagnostics.append(&mut found);
                return;
            }
        };
        let long = match condition {
            Condition::Compare { .. } | Condition::Bit { .. } => {
                convert::lower_condition(condition, self.names, span, true).ok()
            }
            _ => None,
        };
        ops.push(Op::Jump {
            short,
            long,
            label,
            backward: false,
            span: span.clone(),
        });
    }

    /// Lowers a node.
    fn node(&mut self, node: &Node<Statement, Condition>, ops: &mut Vec<Op>) {
        match node {
            Node::Statement(Statement::LoopTo { label, span }) => {
                match self.named.get(label).copied() {
                    Some(id) => self.jump(true, id, span, ops),
                    None => self.error(
                        Code::Name,
                        span,
                        format!("label `@{label}` is not defined in this file"),
                    ),
                }
            }
            Node::Statement(statement) => match convert::lower(statement, self.names) {
                Ok(instruction) if instruction.mnemonic == "PMJMP2" => {
                    if let Statement::Command { span, .. } = statement {
                        self.diagnostics.push(Diagnostic::warning(
                            Code::Behavior,
                            span.clone(),
                            "`field.preload.wait` never completes on PC; the entity stops here",
                        ));
                    }
                    ops.push(Op::Instruction(instruction));
                }
                Ok(instruction) => ops.push(Op::Instruction(instruction)),
                Err(mut found) => self.diagnostics.append(&mut found),
            },
            Node::Label { name, .. } => {
                if let Some(id) = self.named.get(name) {
                    ops.push(Op::Mark(*id));
                }
            }
            Node::If {
                condition,
                then,
                otherwise,
                span,
            } => {
                let skip = self.label();
                self.branch(condition, skip, span, ops);
                self.block(then, ops);
                match otherwise {
                    Some(otherwise) => {
                        let end = self.label();
                        self.jump(false, end, span, ops);
                        ops.push(Op::Mark(skip));
                        self.block(otherwise, ops);
                        ops.push(Op::Mark(end));
                    }
                    None => ops.push(Op::Mark(skip)),
                }
            }
            Node::While {
                condition,
                body,
                span,
            } => {
                let top = self.label();
                let exit = self.label();
                ops.push(Op::Mark(top));
                self.branch(condition, exit, span, ops);
                self.exits.push(exit);
                self.block(body, ops);
                self.exits.pop();
                self.jump(true, top, span, ops);
                ops.push(Op::Mark(exit));
            }
            Node::Loop { body, span } => {
                let top = self.label();
                let exit = self.label();
                ops.push(Op::Mark(top));
                self.exits.push(exit);
                self.block(body, ops);
                self.exits.pop();
                self.jump(true, top, span, ops);
                ops.push(Op::Mark(exit));
            }
            Node::Switch { span, .. } => {
                self.error(Code::Syntax, span, "field scripts have no `switch`")
            }
            Node::Break(span) => match self.exits.last().copied() {
                Some(exit) => self.jump(false, exit, span, ops),
                None => self.error(Code::Branch, span, "`break` outside a loop"),
            },
            Node::Fallthrough(span) => {
                self.error(Code::Branch, span, "`fallthrough` ends an entry")
            }
            Node::End(_) => ops.push(Op::Instruction(ret())),
            Node::Goto {
                label,
                unless,
                span,
            } => {
                let Some(id) = self.named.get(label).copied() else {
                    self.error(
                        Code::Name,
                        span,
                        format!("label `@{label}` is not defined in this file"),
                    );
                    return;
                };
                match unless {
                    Some(condition) => self.branch(condition, id, span, ops),
                    None => self.jump(false, id, span, ops),
                }
            }
        }
    }

    /// Adds an error.
    fn error(&mut self, code: Code, span: &Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(code, span.clone(), message));
    }
}

/// Describes the code of an entity before assembly.
pub struct EntityCode {
    /// Operations of the init code, its `return` included.
    pub init: Vec<Op>,
    /// Operations of the main code; `None` for an undefined main, which is a `return`.
    pub main: Option<Vec<Op>>,
    /// Slots other than 0 that start the main code.
    pub main_slots: Vec<usize>,
    /// Defined entries: slots and operations.
    pub entries: Vec<(Vec<usize>, Vec<Op>)>,
    /// Byte range of the entity file for diagnostics.
    pub span: Span,
}

impl EntityCode {
    /// Returns the operations of all blocks.
    fn all(&self) -> impl Iterator<Item = &Op> {
        self.init
            .iter()
            .chain(self.main.iter().flatten())
            .chain(self.entries.iter().flat_map(|(_, ops)| ops.iter()))
    }
}

/// Returns the slots that a trigger or request of the compiled operations can start, per entity.
pub fn startable(entities: &[Option<EntityCode>]) -> Vec<BTreeSet<usize>> {
    let mut slots = vec![BTreeSet::new(); entities.len()];
    let mut party = BTreeSet::new();
    let mut characters = BTreeSet::new();
    for (entity, code) in entities.iter().enumerate() {
        let Some(code) = code else {
            continue;
        };
        let mut model = false;
        let mut line = false;
        for op in code.all() {
            let Op::Instruction(instruction) = op else {
                continue;
            };
            let priority = instruction.value("priority").unwrap_or(0);
            match instruction.mnemonic {
                "REQ" | "REQSW" | "REQEW" => {
                    let target = usize::from(instruction.value("entity").unwrap_or(0));
                    if let Some(target) = slots.get_mut(target) {
                        target.insert(usize::from(priority & 0x1f));
                    }
                }
                "PREQ" | "PRQSW" | "PRQEW" => {
                    party.insert(usize::from(priority & 0x1f));
                }
                "RETTO" => {
                    if let Some(own) = slots.get_mut(entity) {
                        own.insert(usize::from(priority & 0x1f));
                    }
                }
                "CHAR" => model = true,
                "LINE" | "SLINE" => line = true,
                "PC" => {
                    characters.insert(entity);
                }
                _ => {}
            }
        }
        if let Some(own) = slots.get_mut(entity) {
            if model || line {
                own.extend([1, 2]);
            }
            if line {
                own.extend([3, 4, 5, 6]);
            }
        }
    }
    for entity in characters {
        if let Some(own) = slots.get_mut(entity) {
            own.extend(party.iter().copied());
        }
    }
    slots
}

/// Returns the operations of a layout block.
fn block_ops<'a>(code: &'a EntityCode, block: &Block) -> &'a [Op] {
    match block {
        Block::Init => &code.init,
        Block::Main => code.main.as_deref().unwrap_or(&[]),
        Block::Entry(index) => code.entries.get(*index).map_or(&[][..], |(_, ops)| ops),
        Block::Return => &[],
    }
}

/// Returns whether a layout block is a lone `return`.
fn is_return(code: &EntityCode, block: &Block) -> bool {
    matches!(block, Block::Return) || (matches!(block, Block::Main) && code.main.is_none())
}

/// Returns the code bytes and the slot table (offsets from the entity start) of an entity.
pub fn assemble(
    code: &EntityCode,
    startable: &BTreeSet<usize>,
) -> Result<(Vec<u8>, [usize; 32]), Vec<Diagnostic>> {
    let can_start = |slot: usize| startable.contains(&slot);
    // Jumps start short and become long until every distance fits.
    let mut long: BTreeSet<(usize, usize)> = BTreeSet::new();
    let key = |block: &Block, index: usize| -> (usize, usize) {
        let id = match block {
            Block::Init => 0,
            Block::Main => 1,
            Block::Entry(entry) => entry + 2,
            Block::Return => usize::MAX,
        };
        (id, index)
    };
    for _ in 0..64 {
        let size = |block: Block| -> usize {
            block_ops(code, &block)
                .iter()
                .enumerate()
                .map(|(index, op)| op.length(long.contains(&key(&block, index))))
                .sum()
        };
        let entries: Vec<Placed> = code
            .entries
            .iter()
            .enumerate()
            .map(|(index, (slots, _))| Placed {
                slots: slots.clone(),
                size: size(Block::Entry(index)),
            })
            .collect();
        let zero = SlotZero {
            init: size(Block::Init),
            main: Some(code.main.as_ref().map_or(1, |_| size(Block::Main))),
            main_slots: code.main_slots.clone(),
        };
        let (table, blocks, _) = layout::layout(&zero, &entries, &can_start);
        // Positions of the labels.
        let mut marks: HashMap<usize, usize> = HashMap::new();
        for (block, offset) in &blocks {
            let mut pc = *offset;
            for (index, op) in block_ops(code, block).iter().enumerate() {
                if let Op::Mark(label) = op {
                    marks.insert(*label, pc);
                }
                pc += op.length(long.contains(&key(block, index)));
            }
        }
        // Widen the jumps whose distance does not fit, or emit.
        let mut changed = false;
        let mut diagnostics = Vec::new();
        let mut bytes = Vec::new();
        for (block, offset) in &blocks {
            if bytes.len() != *offset {
                diagnostics.push(Diagnostic::error(
                    Code::Capacity,
                    code.span.clone(),
                    "the entity layout is inconsistent",
                ));
            }
            if is_return(code, block) {
                bytes.push(0x00);
                continue;
            }
            for (index, op) in block_ops(code, block).iter().enumerate() {
                let wide = long.contains(&key(block, index));
                let pc = bytes.len();
                let result = match op {
                    Op::Mark(_) => Ok(()),
                    Op::Instruction(instruction) => opcodes::encode(instruction, &mut bytes)
                        .map_err(|found| {
                            Diagnostic::error(
                                Code::Represent,
                                code.span.clone(),
                                format!("{found:#}"),
                            )
                        }),
                    Op::Jump {
                        short,
                        long: long_form,
                        label,
                        backward,
                        span,
                    } => {
                        let form = match (wide, long_form) {
                            (true, Some(long_form)) => long_form,
                            _ => short,
                        };
                        let length = encoded_length(form);
                        let field_width = if wide { 2 } else { 1 };
                        let Some(target) = marks.get(label).copied() else {
                            diagnostics.push(Diagnostic::error(
                                Code::Name,
                                span.clone(),
                                "a label of this jump is in another file or missing",
                            ));
                            continue;
                        };
                        let distance = match backward {
                            true => pc.checked_sub(target),
                            false => target.checked_sub(pc + length - field_width),
                        };
                        match distance {
                            None => Err(Diagnostic::error(Code::Branch, span.clone(), match backward {
                                true => "`loop @L` jumps backward only; use `goto` for a later label",
                                false => "`goto` jumps forward only; use `loop @L` for an earlier label",
                            })),
                            Some(distance) if distance > 255 && !wide => {
                                match long_form {
                                    Some(_) => {
                                        long.insert(key(block, index));
                                        changed = true;
                                    }
                                    None => diagnostics.push(Diagnostic::error(
                                        Code::Capacity,
                                        span.clone(),
                                        format!("the block is {distance} bytes; this condition can skip 255 bytes"),
                                    )),
                                }
                                // Keep the length right for the remaining positions of this pass.
                                opcodes::encode(form, &mut bytes).map_err(|found| Diagnostic::error(Code::Represent, span.clone(), format!("{found:#}")))
                            }
                            Some(distance) => {
                                let field = form.fields().last().map_or("jump", |(name, _)| *name);
                                let jump = convert::with_jump(form.clone(), field, distance as u16);
                                opcodes::encode(&jump, &mut bytes).map_err(|found| Diagnostic::error(Code::Represent, span.clone(), format!("{found:#}")))
                            }
                        }
                    }
                };
                if let Err(diagnostic) = result {
                    diagnostics.push(diagnostic);
                }
            }
        }
        if !diagnostics.is_empty() {
            return Err(diagnostics);
        }
        if !changed {
            return Ok((bytes, table));
        }
    }
    Err(vec![Diagnostic::error(
        Code::Capacity,
        code.span.clone(),
        "the jump widths of the entity do not settle",
    )])
}
