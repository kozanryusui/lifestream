//! Dispatch handlers for the Lifestream patch opcodes.
//!
//! `SIGNAL` and `QUERY` use opcode bytes that the original game does not use.
//! Only Lifestream patches contain them: a patch reports events to the host
//! with `SIGNAL` and reads host state with `QUERY`.

use crate::handler_macros::handlers;
use crate::host::ScriptSignal;
use crate::opcode::*;
use log::error;

handlers!(
    self;
    /// SIGNAL: Reports the id to the host. The script continues at once.
    Signal { id: u16 }  {
        let signal = ScriptSignal {
            id: *id,
            field_id: self.current_field_id(),
            entity: self.entity_idx(),
            offset: self.executing_offset(),
        };
        self.host().script_signal(signal);
    },

    /// QUERY: Writes the host answer of the query id to the destination byte.
    /// A query without an answer writes 0.
    Query { bank: Bank, address: u8, query: u16 }  {
        let answer = self.script_answer(*query).unwrap_or_else(|| {
            error!(
                "field {} offset {:#06x}: QUERY {query} has no answer",
                self.field_name(),
                self.executing_offset()
            );
            0
        });
        self.write_u8(bank.id(), *address, answer);
    },
);
