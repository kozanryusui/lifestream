//! Holds the control flow of entry bodies: blocks, jumps, and labels.
//!
//! The world, battle AI, and field languages share these forms:
//!
//! | Source | Node |
//! | --- | --- |
//! | `if C { } else if C { } else { }` | [`Node::If`] |
//! | `while C { }` | [`Node::While`] |
//! | `loop { }` | [`Node::Loop`] |
//! | `switch V { case N { } default { } }` | [`Node::Switch`] |
//! | `break`, `fallthrough`, `end` or `return` | [`Node::Break`], [`Node::Fallthrough`], [`Node::End`] |
//! | `goto @L`, `goto @L unless C` | [`Node::Goto`] |
//! | `@L:` | [`Node::Label`] |
//!
//! [`parse_body`] builds the nodes from the lines of a block and leaves the
//! other statements to the language. [`print_body`] writes them back in the
//! canonical layout. Each language lowers and raises the nodes itself,
//! because the native jump layouts differ.

use crate::diagnostic::{Code, Diagnostic};
use crate::print::{noted, Writer};
use crate::source::Span;
use crate::syntax::expr::{self, Expr};
use crate::syntax::{self, Line, SyntaxFile};

/// Holds the keywords that differ between the languages.
pub struct Dialect {
    /// Keyword that ends the invocation or event: `end` in battle AI, `return` in world scripts.
    pub end: &'static str,
}

/// Describes a statement or block of an entry body.
#[derive(Debug)]
pub enum Node<S, C = Expr> {
    /// A statement of the language.
    Statement(S),
    /// A label `@name:`.
    Label {
        /// Label name without `@`.
        name: String,
        /// Byte range of the label line.
        span: Span,
    },
    /// An `if` block with an optional `else` block.
    If {
        condition: C,
        /// Statements that run when the condition is true.
        then: Vec<Node<S, C>>,
        /// Statements that run when it is false; `else if` is an `else` that holds an `if` only.
        otherwise: Option<Vec<Node<S, C>>>,
        /// Byte range of the `if` line.
        span: Span,
    },
    /// A `while` block.
    While {
        /// Condition, tested before each pass.
        condition: C,
        /// Statements of the body.
        body: Vec<Node<S, C>>,
        /// Byte range of the `while` line.
        span: Span,
    },
    /// A `loop` block.
    Loop {
        /// Statements of the body.
        body: Vec<Node<S, C>>,
        /// Byte range of the `loop` line.
        span: Span,
    },
    /// A `switch` block.
    Switch {
        /// Value that the cases compare.
        value: Expr,
        /// Statements before the first case.
        prelude: Vec<Node<S, C>>,
        /// Cases in source order.
        cases: Vec<Case<S, C>>,
        /// Statements of the `default` block.
        default: Option<Vec<Node<S, C>>>,
        /// Byte range of the `switch` line.
        span: Span,
    },
    /// `break`: leaves the innermost loop.
    Break(Span),
    /// `fallthrough`: continues with the next block without testing it.
    Fallthrough(Span),
    /// `end`: ends the invocation.
    End(Span),
    /// `goto @L` or `goto @L unless C`.
    Goto {
        /// Label name without `@`.
        label: String,
        /// Condition that skips the jump when true.
        unless: Option<C>,
        /// Byte range of the statement.
        span: Span,
    },
}

/// Describes a `case` block.
#[derive(Debug)]
pub struct Case<S, C = Expr> {
    /// Case value.
    pub value: Expr,
    /// Statements of the body.
    pub body: Vec<Node<S, C>>,
    /// Byte range of the `case` line.
    pub span: Span,
}

/// Returns the significant tokens of a line with their texts.
pub fn tokens<'a>(file: &SyntaxFile, text: &'a str, line: &Line) -> Vec<(&'a str, Span)> {
    line.tokens
        .iter()
        .filter_map(|index| file.tokens.get(*index))
        .map(|token| {
            (
                text.get(token.span.clone()).unwrap_or(""),
                token.span.clone(),
            )
        })
        .collect()
}

/// Builds the nodes of a block body.
///
/// `statement` parses the lines that are not control flow. Problems go to
/// `diagnostics`; a line with an error is left out.
pub fn parse_body<S, C>(
    file: &SyntaxFile,
    text: &str,
    dialect: &Dialect,
    nodes: &[syntax::Node],
    statement: &mut impl FnMut(&[(&str, Span)], &Span) -> Result<S, Diagnostic>,
    condition: &impl Fn(&[(&str, Span)], usize) -> Result<C, Diagnostic>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Node<S, C>> {
    let mut body = Vec::new();
    let mut position = 0;
    while let Some(node) = nodes.get(position) {
        position += 1;
        match node {
            syntax::Node::Label(line) => {
                let words = tokens(file, text, line);
                let name = words.get(1).map_or("", |(word, _)| *word);
                body.push(Node::Label {
                    name: name.to_string(),
                    span: line.span.clone(),
                });
            }
            syntax::Node::Declaration(line) => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                line.span.clone(),
                "declarations belong in the `definitions` file",
            )),
            syntax::Node::Statement(line) => {
                let words = tokens(file, text, line);
                match keyword(dialect, &words, &line.span, statement, condition) {
                    Ok(node) => body.push(node),
                    Err(diagnostic) => diagnostics.push(diagnostic),
                }
            }
            syntax::Node::Block {
                head, body: inner, ..
            } => {
                let words = tokens(file, text, head);
                let head_words: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
                // The words between the keyword and `{`.
                let slice = words.get(1..words.len().saturating_sub(1)).unwrap_or(&[]);
                match head_words.first().copied() {
                    Some("if") => {
                        let test = match condition(slice, head.span.end) {
                            Ok(test) => test,
                            Err(diagnostic) => {
                                diagnostics.push(diagnostic);
                                continue;
                            }
                        };
                        let then = parse_body(
                            file,
                            text,
                            dialect,
                            inner,
                            statement,
                            condition,
                            diagnostics,
                        );
                        let otherwise = else_chain(
                            file,
                            text,
                            dialect,
                            nodes,
                            &mut position,
                            statement,
                            condition,
                            diagnostics,
                        );
                        body.push(Node::If {
                            condition: test,
                            then,
                            otherwise,
                            span: head.span.clone(),
                        });
                    }
                    Some("while") => match condition(slice, head.span.end) {
                        Ok(test) => {
                            let inner = parse_body(
                                file,
                                text,
                                dialect,
                                inner,
                                statement,
                                condition,
                                diagnostics,
                            );
                            body.push(Node::While {
                                condition: test,
                                body: inner,
                                span: head.span.clone(),
                            });
                        }
                        Err(diagnostic) => diagnostics.push(diagnostic),
                    },
                    Some("loop") if head_words.len() == 2 => {
                        let inner = parse_body(
                            file,
                            text,
                            dialect,
                            inner,
                            statement,
                            condition,
                            diagnostics,
                        );
                        body.push(Node::Loop {
                            body: inner,
                            span: head.span.clone(),
                        });
                    }
                    Some("switch") => match expr::parse(slice, head.span.end) {
                        Ok(value) => {
                            let node = switch(
                                file,
                                text,
                                dialect,
                                value,
                                inner,
                                head,
                                statement,
                                condition,
                                diagnostics,
                            );
                            body.push(node);
                        }
                        Err(diagnostic) => diagnostics.push(diagnostic),
                    },
                    Some("else") => diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        head.span.clone(),
                        "`else` must follow an `if` block",
                    )),
                    Some("case") | Some("default") => diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        head.span.clone(),
                        "`case` and `default` blocks belong in a `switch` block",
                    )),
                    _ => diagnostics.push(Diagnostic::error(
                        Code::Syntax,
                        head.span.clone(),
                        "expected `if`, `while`, `loop`, or `switch` before `{`",
                    )),
                }
            }
        }
    }
    body
}

/// Reads the `else` blocks that follow an `if` block at `nodes[*position]`.
fn else_chain<S, C>(
    file: &SyntaxFile,
    text: &str,
    dialect: &Dialect,
    nodes: &[syntax::Node],
    position: &mut usize,
    statement: &mut impl FnMut(&[(&str, Span)], &Span) -> Result<S, Diagnostic>,
    condition: &impl Fn(&[(&str, Span)], usize) -> Result<C, Diagnostic>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Vec<Node<S, C>>> {
    let Some(syntax::Node::Block { head, body, .. }) = nodes.get(*position) else {
        return None;
    };
    let words = tokens(file, text, head);
    let head_words: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    match head_words.as_slice() {
        ["else", "{"] => {
            *position += 1;
            Some(parse_body(
                file,
                text,
                dialect,
                body,
                statement,
                condition,
                diagnostics,
            ))
        }
        ["else", "if", ..] => {
            *position += 1;
            let slice = words.get(2..words.len().saturating_sub(1)).unwrap_or(&[]);
            let test = match condition(slice, head.span.end) {
                Ok(test) => test,
                Err(diagnostic) => {
                    diagnostics.push(diagnostic);
                    return Some(Vec::new());
                }
            };
            let then = parse_body(file, text, dialect, body, statement, condition, diagnostics);
            let otherwise = else_chain(
                file,
                text,
                dialect,
                nodes,
                position,
                statement,
                condition,
                diagnostics,
            );
            Some(vec![Node::If {
                condition: test,
                then,
                otherwise,
                span: head.span.clone(),
            }])
        }
        _ => None,
    }
}

/// Builds a `switch` node from the lines of its block.
fn switch<S, C>(
    file: &SyntaxFile,
    text: &str,
    dialect: &Dialect,
    value: Expr,
    nodes: &[syntax::Node],
    head: &Line,
    statement: &mut impl FnMut(&[(&str, Span)], &Span) -> Result<S, Diagnostic>,
    condition: &impl Fn(&[(&str, Span)], usize) -> Result<C, Diagnostic>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Node<S, C> {
    let mut prelude_nodes = Vec::new();
    let mut cases = Vec::new();
    let mut default = None;
    for node in nodes {
        let syntax::Node::Block {
            head: case_head,
            body,
            ..
        } = node
        else {
            if !cases.is_empty() || default.is_some() {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    node.span(),
                    "statements of a `switch` block must come before its first `case`",
                ));
                continue;
            }
            prelude_nodes.push(node);
            continue;
        };
        let words = tokens(file, text, case_head);
        let head_words: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
        match head_words.as_slice() {
            ["default", "{"] if default.is_none() => {
                default = Some(parse_body(
                    file,
                    text,
                    dialect,
                    body,
                    statement,
                    condition,
                    diagnostics,
                ));
            }
            ["case", ..] if default.is_none() => {
                let slice = words.get(1..words.len().saturating_sub(1)).unwrap_or(&[]);
                match expr::parse(slice, case_head.span.end) {
                    Ok(value) => cases.push(Case {
                        value,
                        body: parse_body(
                            file,
                            text,
                            dialect,
                            body,
                            statement,
                            condition,
                            diagnostics,
                        ),
                        span: case_head.span.clone(),
                    }),
                    Err(diagnostic) => diagnostics.push(diagnostic),
                }
            }
            _ => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                case_head.span.clone(),
                "a `switch` block holds `case` blocks and then one `default` block",
            )),
        }
    }
    let mut prelude = Vec::new();
    for node in prelude_nodes {
        let syntax::Node::Statement(line) = node else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "only statements can come before the first `case`",
            ));
            continue;
        };
        let words = tokens(file, text, line);
        match keyword(dialect, &words, &line.span, statement, condition) {
            Ok(node) => prelude.push(node),
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    Node::Switch {
        value,
        prelude,
        cases,
        default,
        span: head.span.clone(),
    }
}

/// Returns the node of a statement line: a control keyword, or a statement of the language.
fn keyword<S, C>(
    dialect: &Dialect,
    words: &[(&str, Span)],
    span: &Span,
    statement: &mut impl FnMut(&[(&str, Span)], &Span) -> Result<S, Diagnostic>,
    condition: &impl Fn(&[(&str, Span)], usize) -> Result<C, Diagnostic>,
) -> Result<Node<S, C>, Diagnostic> {
    let texts: Vec<&str> = words.iter().map(|(word, _)| *word).collect();
    match texts.as_slice() {
        ["break"] => Ok(Node::Break(span.clone())),
        ["fallthrough"] => Ok(Node::Fallthrough(span.clone())),
        [word] if *word == dialect.end => Ok(Node::End(span.clone())),
        ["goto", "@", label] => Ok(Node::Goto {
            label: label.to_string(),
            unless: None,
            span: span.clone(),
        }),
        ["goto", "@", label, "unless", ..] => {
            let condition = condition(words.get(4..).unwrap_or(&[]), span.end)?;
            Ok(Node::Goto {
                label: label.to_string(),
                unless: Some(condition),
                span: span.clone(),
            })
        }
        ["goto", ..] => Err(Diagnostic::error(
            Code::Syntax,
            span.clone(),
            "expected `goto @label` or `goto @label unless condition`",
        )),
        _ => statement(words, span).map(Node::Statement),
    }
}

/// Prints the statements and conditions of a language.
pub struct Printer<'a, S, C> {
    /// Returns the source line of a statement, with its comment.
    pub statement: &'a dyn Fn(&S) -> String,
    /// Returns the source text of a condition.
    pub condition: &'a dyn Fn(&C) -> String,
    /// Returns the comment text of a condition without `# `, or an empty text.
    ///
    /// The comment follows the opening brace of an `if` or `while` line.
    pub condition_note: &'a dyn Fn(&C) -> String,
}

/// Returns the comment text of a condition: none.
pub fn no_note<C>(_: &C) -> String {
    String::new()
}

/// Writes the nodes of a block body at the writer's depth.
///
/// Labels go to column zero.
pub fn print_body<S, C>(
    writer: &mut Writer,
    dialect: &Dialect,
    nodes: &[Node<S, C>],
    printer: &Printer<S, C>,
) {
    for node in nodes {
        match node {
            Node::Statement(inner) => writer.line(&(printer.statement)(inner)),
            Node::Label { name, .. } => writer.label(&format!("@{name}:")),
            Node::If {
                condition,
                then,
                otherwise,
                ..
            } => {
                writer.open_noted(
                    &format!("if {}", (printer.condition)(condition)),
                    &(printer.condition_note)(condition),
                );
                print_body(writer, dialect, then, printer);
                print_else(writer, dialect, otherwise.as_deref(), printer);
            }
            Node::While {
                condition, body, ..
            } => {
                writer.open_noted(
                    &format!("while {}", (printer.condition)(condition)),
                    &(printer.condition_note)(condition),
                );
                print_body(writer, dialect, body, printer);
                writer.close();
            }
            Node::Loop { body, .. } => {
                writer.open("loop");
                print_body(writer, dialect, body, printer);
                writer.close();
            }
            Node::Switch {
                value,
                prelude,
                cases,
                default,
                ..
            } => {
                writer.open(&format!("switch {}", expr::print(value)));
                print_body(writer, dialect, prelude, printer);
                for case in cases {
                    writer.open(&format!("case {}", expr::print(&case.value)));
                    print_body(writer, dialect, &case.body, printer);
                    writer.close();
                }
                if let Some(default) = default {
                    writer.open("default");
                    print_body(writer, dialect, default, printer);
                    writer.close();
                }
                writer.close();
            }
            Node::Break(_) => writer.line("break"),
            Node::Fallthrough(_) => writer.line("fallthrough"),
            Node::End(_) => writer.line(dialect.end),
            Node::Goto { label, unless, .. } => match unless {
                Some(condition) => writer.line(&noted(
                    &format!("goto @{label} unless {}", (printer.condition)(condition)),
                    &(printer.condition_note)(condition),
                )),
                None => writer.line(&format!("goto @{label}")),
            },
        }
    }
}

/// Writes the end of an `if` block and its `else` chain.
fn print_else<S, C>(
    writer: &mut Writer,
    dialect: &Dialect,
    otherwise: Option<&[Node<S, C>]>,
    printer: &Printer<S, C>,
) {
    match otherwise {
        None => writer.close(),
        Some(
            [Node::If {
                condition,
                then,
                otherwise,
                ..
            }],
        ) => {
            writer.reopen_noted(
                &format!("else if {}", (printer.condition)(condition)),
                &(printer.condition_note)(condition),
            );
            print_body(writer, dialect, then, printer);
            print_else(writer, dialect, otherwise.as_deref(), printer);
        }
        Some(body) => {
            writer.reopen("else");
            print_body(writer, dialect, body, printer);
            writer.close();
        }
    }
}
