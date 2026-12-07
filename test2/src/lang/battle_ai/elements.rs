//! Writes and reads element masks as `element.<name>` expressions.
//!
//! The `elements` argument of `element.response` names its bits:
//! `element.fire | element.earth`. The decompiler writes a constant mask
//! this way; the compiler replaces each `element.<name>` with its bit and
//! folds `|` of constants back into one constant, so a stock mask compiles
//! to the same instruction. Masks with bits above 15 stay integers.

use crate::asset::named::ELEMENT_NAMES;
use crate::syntax::expr::{BinaryOp, Expr, ExprKind};

/// Name of the base of element members.
const BASE: &str = "element";

/// Returns the expression of a constant element mask: an `|` chain of `element.<name>`, or the
/// integer when the mask is 0 or has bits above 15.
pub fn mask_expr(mask: i64) -> Expr {
    let named = (1..=0xFFFF).contains(&mask);
    let mut members = (0..ELEMENT_NAMES.len())
        .filter(|bit| named && mask & (1 << bit) != 0)
        .filter_map(|bit| ELEMENT_NAMES.get(bit))
        .map(|name| {
            Expr::new(ExprKind::Member {
                base: Box::new(Expr::new(ExprKind::Name(BASE.to_string()))),
                field: name.to_string(),
            })
        });
    let Some(first) = members.next() else {
        return Expr::new(ExprKind::Integer(mask));
    };
    members.fold(first, |left, right| {
        Expr::new(ExprKind::Binary {
            op: BinaryOp::BitOr,
            left: Box::new(left),
            right: Box::new(right),
        })
    })
}

/// Returns the expression with each `element.<name>` replaced by its bit and `|` of two
/// constants folded into one constant.
pub fn resolve(expr: &Expr) -> Expr {
    let kind = match &expr.kind {
        ExprKind::Member { base, field } if matches!(&base.kind, ExprKind::Name(name) if name == BASE) => {
            match ELEMENT_NAMES.iter().position(|name| name == field) {
                Some(bit) => ExprKind::Integer(1 << bit),
                None => expr.kind.clone(),
            }
        }
        ExprKind::Binary { op, left, right } => {
            let (left, right) = (resolve(left), resolve(right));
            match (op, &left.kind, &right.kind) {
                (BinaryOp::BitOr, ExprKind::Integer(a), ExprKind::Integer(b)) => {
                    ExprKind::Integer(a | b)
                }
                _ => ExprKind::Binary {
                    op: *op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            }
        }
        other => other.clone(),
    };
    Expr {
        kind,
        span: expr.span.clone(),
    }
}
