//! Writes the comments that name the IDs of battle AI statements and conditions.
//!
//! | Source | Comment |
//! | --- | --- |
//! | `action.queue(attack=N)` with the default command | Attack name |
//! | `mp_cost(N)` | Attack name |
//! | `attack_id == N` | Attack name |
//! | `<mask>.enemy_id == N` | Enemy name |
//! | `command == N` | Command name |
//! | `battle_id == N` | Enemies of the formation |
//!
//! Comparisons with `!=` give the same comments as `==`.

use crate::asset::names::Names;
use crate::lang::statement::{ArgumentValue, Statement};
use crate::syntax::expr::{BinaryOp, Expr, ExprKind};

/// Returns the name of an ID that an expression compares with, or `None` without one.
fn compared_name(value: &Expr, id: i64, ids: &Names) -> Option<String> {
    let id = u16::try_from(id).ok()?;
    let name = match &value.kind {
        ExprKind::Member { field, .. } if field == "enemy_id" => ids.enemy(id),
        ExprKind::Name(name) => match name.as_str() {
            "attack_id" => ids.attack(id),
            "command" => ids.command(id),
            "battle_id" => ids.formation(id),
            _ => None,
        },
        _ => None,
    }?;
    Some(name.to_string())
}

/// Adds the names of the IDs in an expression to `out`.
fn walk(expr: &Expr, ids: &Names, out: &mut Vec<String>) {
    match &expr.kind {
        ExprKind::Binary { op, left, right } => {
            if matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) {
                let pair = match (&left.kind, &right.kind) {
                    (_, ExprKind::Integer(id)) => Some((left, *id)),
                    (ExprKind::Integer(id), _) => Some((right, *id)),
                    _ => None,
                };
                if let Some(name) = pair.and_then(|(value, id)| compared_name(value, id, ids)) {
                    out.push(name);
                }
            }
            walk(left, ids, out);
            walk(right, ids, out);
        }
        ExprKind::Call { name, arguments } => {
            if let (true, [argument]) = (name == "mp_cost", arguments.as_slice()) {
                if let ExprKind::Integer(id) = argument.kind {
                    out.extend(
                        u16::try_from(id)
                            .ok()
                            .and_then(|id| ids.attack(id))
                            .map(str::to_string),
                    );
                }
            }
            for argument in arguments {
                walk(argument, ids, out);
            }
        }
        ExprKind::Unary { operand, .. } => walk(operand, ids, out),
        ExprKind::Member { base, .. } => walk(base, ids, out),
        ExprKind::Integer(_) | ExprKind::Bool(_) | ExprKind::Name(_) => {}
    }
}

/// Returns the names joined with `, `, each once, without empty names.
fn join(names: Vec<String>) -> String {
    let mut unique: Vec<String> = Vec::new();
    for name in names {
        if !name.is_empty() && !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique.join(", ")
}

/// Returns the comment text of a condition, or an empty text.
pub fn condition_note(condition: &Expr, ids: &Names) -> String {
    let mut out = Vec::new();
    walk(condition, ids, &mut out);
    join(out)
}

/// Returns the comment text of a statement, or an empty text.
pub fn statement_note(statement: &Statement, ids: &Names) -> String {
    let mut out = Vec::new();
    match statement {
        Statement::Assign { target, value } => {
            walk(target, ids, &mut out);
            walk(value, ids, &mut out);
        }
        Statement::Command {
            name, arguments, ..
        } => {
            let default_command = arguments.iter().all(|argument| argument.name != "command");
            for argument in arguments {
                let ArgumentValue::Expr(value) = &argument.value else {
                    continue;
                };
                match (name.as_str(), argument.name.as_str(), &value.kind) {
                    ("action.queue", "attack", ExprKind::Integer(id)) if default_command => {
                        out.extend(
                            u16::try_from(*id)
                                .ok()
                                .and_then(|id| ids.attack(id))
                                .map(str::to_string),
                        );
                    }
                    _ => walk(value, ids, &mut out),
                }
            }
        }
        Statement::Request { .. } | Statement::Keyword { .. } | Statement::Comment(_) => {}
    }
    join(out)
}
