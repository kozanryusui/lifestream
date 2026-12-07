//! Parses interactive script commands and prints host feedback.
//!
//! Invalid commands return errors, making scripted inspection runs fail visibly.
//! Tick failures retain the host log before terminating the process.

use super::{feedback, spatial::SpatialAnswer, Session};

use anyhow::{bail, Context, Result};
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_state::WorldAccess;
use lifestream_vm_world::host::query::MeshContact;
use lifestream_vm_world::model::WorldModel;

/// Prints the supported console commands and feedback names.
const HELP: &str = "step [COUNT] | host | request MODEL EVENT
system EVENT | exit | read bit|byte|word ADDRESS | write bit|byte|word ADDRESS VALUE
feedback NAME VALUE | spatial zone-distance|model-distance|point-distance|zone-heading VALUE
rng BYTE... | mesh INDEX SPECIAL ELIGIBLE | control on|off | confirm_held on|off
Feedback names: arrival-context arrival camera rating encounter chocobo choice special leader
added-first added-second removed-first removed-second dialog chocobo-ready chocobo-actors
Numbers are decimal or 0x-prefixed hexadecimal. Close dialogs explicitly with feedback dialog 0.
host does not advance ticks. Unsupported physical work faults the session. quit exits.";

impl Session {
    /// Executes a command and returns false only for explicit process exit.
    pub(crate) fn command(&mut self, line: &str) -> Result<bool> {
        let parts: Vec<_> = line.split_whitespace().collect();
        match parts.as_slice() {
            [] => {}
            ["quit"] => return Ok(false),
            ["help"] => println!("{HELP}"),
            ["host"] => println!("tick={} {:#?}", self.tick, self.host),
            ["step"] => self.step(1)?,
            ["step", count] => self.step(u64::try_from(number(count)?)?)?,
            ["request", model, event] => {
                let model = WorldModel::try_from(u8::try_from(number(model)?)?)?;
                println!(
                    "accepted={}",
                    self.vm
                        .request_model(&model, u8::try_from(number(event)?)?)?
                );
            }
            ["system", event] => println!(
                "accepted={}",
                self.vm.request_system(u8::try_from(number(event)?)?)?
            ),
            ["exit"] => self.vm.request_exit()?,
            ["read", kind, address] => println!(
                "memory {kind} {address} = {}",
                self.memory
                    .read_world(u16::try_from(number(address)?)?, &access(kind)?)?
            ),
            ["write", kind, address, value] => self.memory.write_world(
                u16::try_from(number(address)?)?,
                &access(kind)?,
                number(value)?,
            )?,
            ["feedback", name, value] => {
                let variable = feedback::variable(name)?;
                let value = number(value)?;
                println!("feedback {variable:?} = {value}");
                self.host.set(variable, value);
            }
            ["spatial", name @ ("zone-distance" | "model-distance" | "point-distance" | "zone-heading"), value] =>
            {
                self.host
                    .spatial
                    .insert(SpatialAnswer::parse(name)?, number(value)?);
            }
            ["rng", bytes @ ..] => {
                for byte in bytes {
                    self.host.random.push_back(u8::try_from(number(byte)?)?);
                }
            }
            ["mesh", index, special, eligible] => {
                self.host.events.mesh = Some(MeshContact {
                    mesh: u16::try_from(number(index)?)?,
                    special: TriangleSpecial::try_from(u8::try_from(number(special)?)?)?,
                    eligible: enabled(eligible)?,
                })
            }
            ["control", value] => self.host.events.control_enabled = enabled(value)?,
            ["confirm_held", value] => self.host.events.confirm_held = enabled(value)?,
            _ => bail!("unknown command; enter help for usage"),
        }
        Ok(true)
    }

    /// Executes logical ticks without synthesizing host completion.
    fn step(&mut self, count: u64) -> Result<()> {
        for _ in 0..count {
            if self.tick == 0 {
                self.vm.initialize(&mut self.host)?;
            }
            let result = self.vm.tick(&mut self.memory, &mut self.host);
            for entry in self.host.log.drain(..) {
                println!("host {entry}");
            }
            result?;
            self.tick = self
                .tick
                .checked_add(1)
                .context("inspection tick counter overflow")?;
            println!(
                "tick={} exit_complete={}",
                self.tick,
                self.vm.exit_complete()
            );
        }
        Ok(())
    }
}

/// Parses a signed decimal integer or positive hexadecimal value.
fn number(text: &str) -> Result<i32> {
    Ok(if let Some(hex) = text.strip_prefix("0x") {
        i32::from_str_radix(hex, 16)?
    } else {
        text.parse()?
    })
}

/// Parses explicit boolean command input.
fn enabled(text: &str) -> Result<bool> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => bail!("expected on or off"),
    }
}

/// Selects the checked persistent-memory addressing mode.
fn access(text: &str) -> Result<WorldAccess> {
    match text {
        "bit" => Ok(WorldAccess::Bit),
        "byte" => Ok(WorldAccess::Byte),
        "word" => Ok(WorldAccess::SignedWord),
        _ => bail!("expected bit, byte, or word"),
    }
}
