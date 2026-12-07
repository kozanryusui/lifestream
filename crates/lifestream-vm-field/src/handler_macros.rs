//! Declarative macros used by field opcode dispatchers.
//!
//! Keeping these macros inside `lifestream-vm-field` preserves the original token spans of
//! handler bodies. That improves diagnostics while keeping grouped handler
//! declarations and generated dispatch wiring.

/// Generates grouped opcode handler methods inside a
/// [`crate::current_context::CurrentContext`] impl.
///
/// The leading identifier binds the shared handler receiver once for the whole
/// grouped invocation. Operand names and plain operand types are declared once
/// next to the opcode variant, and the generated handler methods receive those
/// operands as borrowed values. Handler bodies can then use
/// [`crate::current_context::CurrentContext`] accessor methods for all shared
/// execution state.
///
/// ```text
/// handlers!(
///     self;
///     Ret {} {
///         self.end_script();
///     },
///     Req { entity: u8, priority_fn: PriorityFunction } {
///         let target_entity = self.to_entity_index(usize::from(*entity));
///         let _ = self.try_start_remote_request(
///             target_entity,
///             priority_fn.priority(),
///             priority_fn.function(),
///         );
///     },
/// );
/// ```
macro_rules! handlers {
    (
        $self:ident;
        $(
            $(#[$attr:meta])*
            $variant:ident { $($field:ident : $ty:ty),* $(,)? } $body:block
        ),* $(,)?
    ) => {
        #[allow(non_snake_case, unused_variables)]
        impl<'vm, 'step> $crate::current_context::CurrentContext<'vm, 'step> {
            $(
                $(#[$attr])*
                pub(crate) fn $variant(&mut $self $(, $field: &$ty )* ) $body
            )*
        }
    };
}

/// Logs the current dispatch state together with a warning message.
///
/// Supported forms:
///
/// ```text
/// warn_state!(self, "message")
/// warn_state!(self, "message {}", value)
/// warn_state!(self, "message"; value, other_value)
/// ```
macro_rules! warn_state {
    ($self:ident, $message:literal ; $first:expr $(, $rest:expr)* $(,)?) => {{
        log::warn!(
            "Field VM dispatch state: field={}, entity_idx={}, executing_pc={:?}, opcode={:?}",
            $self.field_name(),
            $self.entity_idx().as_usize(),
            $self.executing_pc(),
            $self.opcode(),
        );
        log::warn!(
            concat!(
                "field={} ",
                $message,
                ": ",
                stringify!($first),
                "={:?}"
                $(, ", ", stringify!($rest), "={:?}")*
            ),
            $self.field_name(),
            $first
            $(, $rest)*
        );
    }};
    ($self:ident, $message:literal $(, $arg:expr)* $(,)?) => {{
        log::warn!(
            "Field VM dispatch state: field={}, entity_idx={}, executing_pc={:?}, opcode={:?}",
            $self.field_name(),
            $self.entity_idx().as_usize(),
            $self.executing_pc(),
            $self.opcode(),
        );
        log::warn!(
            concat!("field={} ", $message),
            $self.field_name()
            $(, $arg)*
        );
    }};
}

pub(crate) use handlers;
pub(crate) use warn_state;
