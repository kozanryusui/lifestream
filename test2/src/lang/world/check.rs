//! Checks the turn rules of world event bodies (`L019`).
//!
//! Two rules of `doc/languages/WORLD.md` (frames and turns, executing and
//! selected entity) need a walk over the control flow of a body:
//!
//! - A `loop` or `while` must yield on every path through its body; a
//!   backward jump does not end the turn. A loop that can run without a
//!   yield is an error.
//! - A wait on a message or on a requested event rewinds the code of the
//!   selected entity. A warning marks such a wait where a model other than the
//!   executing model can be selected.
//!
//! The walks follow `if`, `switch`, `loop`, and `while` blocks. A path that
//! leaves through `break`, `end`, or `goto` counts as leaving the loop; the
//! checks do not follow `goto` targets.

use super::super::statement::{ArgumentValue, Statement};
use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::structure::Node;
use crate::syntax::expr::ExprKind;

/// Lists the commands that can end the turn.
const WAITING: [&str; 6] = [
    "model.advance",
    "countdown.run",
    "message.choice_wait",
    "message.wait",
    "message.close",
    "request.wait",
];

/// Lists the waits that rewind the code of the selected entity.
const SELECTED_WAITS: [&str; 4] = [
    "message.choice_wait",
    "message.wait",
    "message.close",
    "request.wait",
];

/// Returns whether a statement can end the turn.
fn yields(statement: &Statement) -> bool {
    match statement {
        Statement::Request { .. } => true,
        Statement::Command { name, .. } => WAITING.contains(&name.as_str()),
        _ => false,
    }
}

/// Returns whether every path through `nodes` yields or leaves the block.
fn always_yields(nodes: &[Node<Statement>]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Statement(statement) => yields(statement),
        Node::If {
            then,
            otherwise: Some(otherwise),
            ..
        } => always_yields(then) && always_yields(otherwise),
        Node::Loop { body, .. } => always_yields(body),
        Node::Switch {
            prelude,
            cases,
            default: Some(default),
            ..
        } => {
            always_yields(prelude)
                || (cases.iter().all(|case| always_yields(&case.body)) && always_yields(default))
        }
        Node::Switch { prelude, .. } => always_yields(prelude),
        Node::Break(_) | Node::End(_) | Node::Goto { .. } => true,
        _ => false,
    })
}

/// Reports each loop of `nodes` that can run a pass without a yield.
pub fn loops(nodes: &[Node<Statement>], diagnostics: &mut Vec<Diagnostic>) {
    for node in nodes {
        match node {
            Node::Loop { body, span } | Node::While { body, span, .. } => {
                if !always_yields(body) {
                    diagnostics.push(Diagnostic::error(
                        Code::Behavior,
                        span.clone(),
                        "this loop can run a pass without a command that waits or requests; it hangs the game",
                    ));
                }
                loops(body, diagnostics);
            }
            Node::If {
                then, otherwise, ..
            } => {
                loops(then, diagnostics);
                if let Some(otherwise) = otherwise {
                    loops(otherwise, diagnostics);
                }
            }
            Node::Switch {
                prelude,
                cases,
                default,
                ..
            } => {
                loops(prelude, diagnostics);
                for case in cases {
                    loops(&case.body, diagnostics);
                }
                if let Some(default) = default {
                    loops(default, diagnostics);
                }
            }
            _ => {}
        }
    }
}

/// Walks `nodes` and returns whether another model than the executing one can be selected at the end.
///
/// `own` is the executing model; `None` for the system context, which no
/// selection restores. `other` is the state at the start. Warnings go to
/// `diagnostics` when `report` is set.
fn selection(
    nodes: &[Node<Statement>],
    own: Option<&str>,
    mut other: bool,
    report: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    for node in nodes {
        match node {
            Node::Statement(Statement::Command {
                name,
                arguments,
                span,
            }) => {
                if name == "model.select" || name == "model.spawn" {
                    let target = arguments.iter().find(|argument| argument.name == "model");
                    other = !matches!(
                        (target.map(|argument| &argument.value), own),
                        (Some(ArgumentValue::Expr(expr)), Some(own))
                            if matches!(&expr.kind, ExprKind::Name(name) if name == own)
                    );
                } else if other && report && SELECTED_WAITS.contains(&name.as_str()) {
                    diagnostics.push(selected_warning(span));
                }
            }
            Node::If {
                then, otherwise, ..
            } => {
                let after_then = selection(then, own, other, report, diagnostics);
                let after_else = match otherwise {
                    Some(otherwise) => selection(otherwise, own, other, report, diagnostics),
                    None => other,
                };
                other = after_then || after_else;
            }
            Node::Loop { body, .. } | Node::While { body, .. } => {
                // A later pass starts with the state at the end of the earlier one.
                let after = selection(body, own, other, false, &mut Vec::new());
                other = selection(body, own, other || after, report, diagnostics) || other;
            }
            Node::Switch {
                prelude,
                cases,
                default,
                ..
            } => {
                let start = selection(prelude, own, other, report, diagnostics);
                let mut end = start;
                for case in cases {
                    end |= selection(&case.body, own, start, report, diagnostics);
                }
                if let Some(default) = default {
                    end |= selection(default, own, start, report, diagnostics);
                }
                other = end;
            }
            _ => {}
        }
    }
    other
}

/// Returns the warning of a wait while another model can be selected.
fn selected_warning(span: &Span) -> Diagnostic {
    Diagnostic::warning(
        Code::Behavior,
        span.clone(),
        "this wait rewinds the selected model, and another model than the executing one can be selected here; select the executing model first",
    )
}

/// Reports the waits of a body that can run while another model is selected.
///
/// `own` is the model that runs the event, or `None` for the system context.
pub fn selected_waits(
    nodes: &[Node<Statement>],
    own: Option<&str>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    selection(nodes, own, false, true, diagnostics);
}
