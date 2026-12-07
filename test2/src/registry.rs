//! Describes command signatures and binds call arguments to them.
//!
//! Each language lists its commands as [`Signature`] values: the command
//! name and its parameters with their kinds. [`bind`] checks the arguments
//! of a call against a signature and returns the values in parameter order.
//! It reports unknown, duplicate, and missing arguments (`L003`), values of
//! the wrong kind (`L004`), and integers out of range (`L005`).

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;
use crate::syntax::statement::{Argument, Value};

/// Describes the values a parameter accepts.
pub enum Kind {
    /// An integer from `min` to `max`, both inclusive.
    Integer {
        /// Smallest value.
        min: i64,
        /// Largest value.
        max: i64,
    },
    /// One of the listed names.
    Choice(&'static [&'static str]),
    /// The name of a text of the owner's text file.
    Text,
    /// Any value; the language checks it.
    Value,
}

/// Describes a command parameter.
pub struct Parameter {
    /// Argument name.
    pub name: &'static str,
    /// Accepted values.
    pub kind: Kind,
}

/// Describes a command: its name and parameters in native order.
pub struct Signature {
    /// Dotted command name.
    pub name: &'static str,
    /// Parameters in native order.
    pub parameters: &'static [Parameter],
}

/// Describes a bound argument value.
#[derive(Debug)]
pub enum Bound {
    /// An integer in the parameter's range.
    Integer(i64),
    /// The index of a choice in the parameter's list.
    Choice(usize),
    /// A text name.
    Text(String),
    /// A value for the language to check.
    Value(Value),
}

/// Binds the arguments of a call to a signature.
///
/// Returns the values in parameter order, or every problem found. `span` is
/// the call, used for missing arguments.
pub fn bind(
    signature: &Signature,
    arguments: &[Argument],
    span: &Span,
) -> Result<Vec<Bound>, Vec<Diagnostic>> {
    let mut values: Vec<Option<Bound>> = signature.parameters.iter().map(|_| None).collect();
    // Whether each parameter has an argument, also one whose value is invalid.
    let mut given: Vec<bool> = signature.parameters.iter().map(|_| false).collect();
    let mut diagnostics = Vec::new();
    for argument in arguments {
        let Some(name) = &argument.name else {
            diagnostics.push(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("arguments of `{}` must be named", signature.name),
            ));
            continue;
        };
        let Some(index) = signature
            .parameters
            .iter()
            .position(|parameter| parameter.name == name)
        else {
            let expected: Vec<&str> = signature.parameters.iter().map(|p| p.name).collect();
            diagnostics.push(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!(
                    "`{}` has no argument `{name}`; its arguments are {}",
                    signature.name,
                    list(&expected)
                ),
            ));
            continue;
        };
        let (Some(parameter), Some(slot), Some(seen)) = (
            signature.parameters.get(index),
            values.get_mut(index),
            given.get_mut(index),
        ) else {
            continue;
        };
        if *seen {
            diagnostics.push(Diagnostic::error(
                Code::Argument,
                argument.span.clone(),
                format!("argument `{name}` is given twice"),
            ));
            continue;
        }
        *seen = true;
        match convert(&parameter.kind, &argument.value) {
            Ok(value) => *slot = Some(value),
            Err(message) => diagnostics.push(Diagnostic::error(
                match &parameter.kind {
                    Kind::Integer { .. } if matches!(argument.value, Value::Integer(_)) => {
                        Code::Range
                    }
                    _ => Code::Kind,
                },
                argument.span.clone(),
                format!("argument `{name}`: {message}"),
            )),
        }
    }
    let mut bound = Vec::new();
    for ((parameter, value), seen) in signature.parameters.iter().zip(values).zip(given) {
        match value {
            Some(value) => bound.push(value),
            None if seen => {}
            None => diagnostics.push(Diagnostic::error(
                Code::Argument,
                span.clone(),
                format!(
                    "`{}` needs the argument `{}`",
                    signature.name, parameter.name
                ),
            )),
        }
    }
    match diagnostics.is_empty() {
        true => Ok(bound),
        false => Err(diagnostics),
    }
}

/// Converts a value to the kind of a parameter, or returns why it does not fit.
fn convert(kind: &Kind, value: &Value) -> Result<Bound, String> {
    match (kind, value) {
        (Kind::Integer { min, max }, Value::Integer(number)) => {
            match (*min..=*max).contains(number) {
                true => Ok(Bound::Integer(*number)),
                false => Err(format!("{number} is outside {min} to {max}")),
            }
        }
        (Kind::Integer { min, max }, _) => Err(format!("expected a number from {min} to {max}")),
        (Kind::Choice(choices), Value::Name(name)) => {
            match choices.iter().position(|choice| choice == name) {
                Some(index) => Ok(Bound::Choice(index)),
                None => Err(format!("expected one of {}", list(choices))),
            }
        }
        (Kind::Choice(choices), _) => Err(format!("expected one of {}", list(choices))),
        (Kind::Text, Value::Name(name)) => Ok(Bound::Text(name.clone())),
        (Kind::Text, _) => Err("expected a text name".to_string()),
        (Kind::Value, value) => Ok(Bound::Value(value.clone())),
    }
}

/// Returns names as a list in backticks: `` `a`, `b`, `c` ``.
fn list(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
