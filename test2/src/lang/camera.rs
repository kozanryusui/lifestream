//! Decompiles and compiles the `camera 1` language.
//!
//! The battle camera banks `lang-en/battle/camdat0.bin` to `camdat2.bin`
//! become `battle/cameras/bank0.casm` to `bank2.casm`. Each program start of
//! a bank becomes an `eye` or `focus` block, named after its first use
//! (`eye_42_1` is the eye program of camera 42, variant 1), in byte order.
//! A program that does not end with `hold` or `restart` ends with
//! `fallthrough`. Bytes that no camera reaches are left out, so a rebuilt
//! stock bank is shorter; [`rebuild_all`] checks that every camera runs the
//! same instructions.
//!
//! The compiler writes the programs in file order with
//! [`CameraBankImage::to_bytes`], each at a multiple of four bytes. The
//! result area behind the camera tables starts at the first program that
//! `camera result` uses after the last program that an ordinary camera uses.

use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::output::Output;
use crate::print::{call, Writer};
use crate::project::CheckedFile;
use crate::rebuild::{first_difference, Outcome, Report};
use crate::registry::{bind, Bound, Kind, Parameter, Signature};
use crate::source::{SourceFile, Span};
use crate::syntax::statement::{parse_statement, Argument, Statement, Value};
use crate::syntax::{self, Node, SyntaxFile};

use anyhow::{anyhow, bail, Context, Result};
use lifestream_formats::battle::{
    CameraActor, CameraBank, CameraBankImage, CameraInstruction, CameraLane, CameraPoint,
    CameraScript, CameraStarts,
};
use lifestream_formats::Parsable;
use lifestream_vfs::{VFSPath, VFS};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Number of camera banks.
const BANKS: usize = 3;

/// Lists the names of a boolean argument by value.
const BOOLEAN: [&str; 2] = ["false", "true"];

/// Lists the operations that only eye programs have.
const EYE_ONLY: [&str; 6] = [
    "orbit",
    "spiral",
    "facing_rotation",
    "sound.play",
    "screen.flash",
    "visual.state",
];

/// Accepts a signed byte.
const BYTE: Kind = Kind::Integer {
    min: -128,
    max: 127,
};

/// Accepts a signed 16-bit value.
const WORD: Kind = Kind::Integer {
    min: -32768,
    max: 32767,
};

/// Lists the camera operations.
const COMMANDS: [Signature; 14] = [
    Signature {
        name: "move",
        parameters: &[
            Parameter {
                name: "to",
                kind: Kind::Value,
            },
            Parameter {
                name: "frames",
                kind: WORD,
            },
        ],
    },
    Signature {
        name: "track",
        parameters: &[
            Parameter {
                name: "to",
                kind: Kind::Value,
            },
            Parameter {
                name: "frames",
                kind: BYTE,
            },
        ],
    },
    Signature {
        name: "set",
        parameters: &[Parameter {
            name: "to",
            kind: Kind::Value,
        }],
    },
    Signature {
        name: "orbit",
        parameters: &[
            Parameter {
                name: "around",
                kind: Kind::Choice(&["acting", "selected"]),
            },
            Parameter {
                name: "shift",
                kind: BYTE,
            },
            Parameter {
                name: "angle",
                kind: WORD,
            },
            Parameter {
                name: "height",
                kind: WORD,
            },
        ],
    },
    Signature {
        name: "spiral",
        parameters: &[
            Parameter {
                name: "angle_step",
                kind: WORD,
            },
            Parameter {
                name: "radius",
                kind: WORD,
            },
            Parameter {
                name: "angle",
                kind: WORD,
            },
            Parameter {
                name: "radius_step",
                kind: WORD,
            },
            Parameter {
                name: "height_step",
                kind: WORD,
            },
            Parameter {
                name: "frames",
                kind: Kind::Integer { min: 1, max: 32767 },
            },
        ],
    },
    Signature {
        name: "easing",
        parameters: &[Parameter {
            name: "mode",
            kind: Kind::Choice(&["cosine", "linear"]),
        }],
    },
    Signature {
        name: "facing_rotation",
        parameters: &[Parameter {
            name: "enabled",
            kind: Kind::Choice(&BOOLEAN),
        }],
    },
    Signature {
        name: "formation.pose",
        parameters: &[Parameter {
            name: "pose",
            kind: Kind::Integer { min: 0, max: 3 },
        }],
    },
    Signature {
        name: "select.target_center",
        parameters: &[],
    },
    Signature {
        name: "select.actor3",
        parameters: &[Parameter {
            name: "enabled",
            kind: Kind::Choice(&BOOLEAN),
        }],
    },
    Signature {
        name: "wait",
        parameters: &[Parameter {
            name: "frames",
            kind: BYTE,
        }],
    },
    Signature {
        name: "wait.set",
        parameters: &[Parameter {
            name: "frames",
            kind: BYTE,
        }],
    },
    Signature {
        name: "sound.play",
        parameters: &[Parameter {
            name: "sound",
            kind: Kind::Integer { min: 0, max: 65535 },
        }],
    },
    Signature {
        name: "visual.state",
        parameters: &[
            Parameter {
                name: "index",
                kind: BYTE,
            },
            Parameter {
                name: "value",
                kind: BYTE,
            },
        ],
    },
];

/// Describes `screen.flash()`, which takes no arguments.
const FLASH: Signature = Signature {
    name: "screen.flash",
    parameters: &[],
};

/// Describes the variant statement of a camera block.
const VARIANT: Signature = Signature {
    name: "variant",
    parameters: &[
        Parameter {
            name: "eye",
            kind: Kind::Value,
        },
        Parameter {
            name: "focus",
            kind: Kind::Value,
        },
    ],
};

/// Describes the named arguments of an actor point.
const POINT: Signature = Signature {
    name: "point",
    parameters: &[
        Parameter {
            name: "point",
            kind: Kind::Value,
        },
        Parameter {
            name: "offset",
            kind: Kind::Value,
        },
    ],
};

/// Describes the point that `move`, `track`, or `set` takes.
enum Target {
    /// An actor, a model point, and an offset.
    Actor(CameraPoint),
    /// A position in battle space.
    Position([i16; 3]),
    /// Camera anchor 0 or 1 of the selected actor's model.
    Anchor(i8),
    /// The formation camera pose.
    Pose,
    /// The current point of the lane.
    Published,
}

/// Holds a compiled program before layout.
struct Program {
    /// Program name.
    name: String,
    /// Byte range of the block head.
    span: Span,
    /// Lane of the program.
    lane: CameraLane,
    /// Encoded statements.
    bytes: Vec<u8>,
    /// Whether the program ends with `fallthrough`.
    fallthrough: bool,
}

/// Holds a camera block before name resolution.
struct Camera {
    /// Byte range of the block head.
    span: Span,
    /// Eye and focus program names of each variant, with their byte ranges.
    variants: Vec<[(String, Span); 2]>,
}

/// Holds the statements of a program region that [`walk`] decoded.
struct Walk {
    /// Statements in source form, without `fallthrough`.
    statements: Vec<String>,
    /// Byte offset after the last statement.
    end: usize,
    /// Whether the last statement is `hold` or `restart`.
    ended: bool,
}

/// Returns the source of a camera bank from its bytes and its parsed form.
///
/// Bytes after a `hold` that no pointer reaches are left out: the game never
/// reads them.
pub fn raise(bytes: &[u8], bank: &CameraBank) -> Result<String> {
    // Program starts with the name and lane of their first use.
    let mut named: BTreeMap<usize, (String, CameraLane)> = BTreeMap::new();
    let mut cameras = Vec::new();
    let pairs = bank
        .ordinary
        .iter()
        .enumerate()
        .map(|(index, pair)| (index.to_string(), pair))
        .chain([("result".to_string(), &bank.result)]);
    for (camera, pair) in pairs {
        let mut variants = Vec::new();
        for (variant, (eye, focus)) in pair.eye.iter().zip(&pair.focus).enumerate() {
            variants.push(call(
                "variant",
                &[
                    ("eye", name(&mut named, eye, &camera, variant)?),
                    ("focus", name(&mut named, focus, &camera, variant)?),
                ],
            ));
        }
        cameras.push((camera, variants));
    }

    let mut writer = Writer::default();
    writer.line(".language camera 1");
    for area in &bank.areas {
        let mut position = area.start;
        while position < area.end {
            let limit = named
                .range(position + 1..)
                .next()
                .map_or(area.end, |(start, _)| *start)
                .min(area.end);
            // No camera reaches bytes outside the named programs; they are left out.
            let Some((name, lane)) = named.get(&position) else {
                position = limit;
                continue;
            };
            let walk = walk(bytes, position, lane, limit)?;
            writer.blank();
            writer.open(&format!("{} {name}", lane_word(lane)));
            for statement in &walk.statements {
                writer.line(statement);
            }
            if walk.ended {
                position = limit;
            } else {
                if walk.end != limit || limit == area.end {
                    bail!(
                        "`{name}` falls through at {:#x}, where no program starts",
                        walk.end
                    );
                }
                writer.line("fallthrough");
                position = walk.end;
            }
            writer.close();
        }
    }
    for (camera, variants) in cameras {
        writer.blank();
        writer.open(&format!("camera {camera}"));
        for variant in variants {
            writer.line(&variant);
        }
        writer.close();
    }
    Ok(writer.finish())
}

/// Decodes the statements of a program from `start` up to a hold or the byte offset `limit`.
fn walk(bytes: &[u8], start: usize, lane: &CameraLane, limit: usize) -> Result<Walk> {
    let script = CameraScript::decode(bytes, start, *lane)?;
    let entries = &script.entries;
    let mut statements = Vec::new();
    let mut ended = false;
    let mut end = start;
    let mut index = 0;
    while let Some(entry) = entries.get(index) {
        if entry.offset >= limit {
            break;
        }
        let following = entries.get(index + 1);
        let (statement, used) = match (&entry.instruction, following) {
            // `wait.set` followed by `wait()` is `wait(frames=N)`.
            (CameraInstruction::LoadWait { duration }, Some(following))
                if matches!(following.instruction, CameraInstruction::Wait)
                    && following.offset < limit =>
            {
                (call("wait", &[("frames", duration.to_string())]), 2)
            }
            // The decoder leaves the `0xc0` lookahead byte as the next instruction.
            (CameraInstruction::Restart { enabled: true }, _) => ("restart".to_string(), 2),
            (instruction, _) => (statement(instruction)?, 1),
        };
        ended = matches!(
            entry.instruction,
            CameraInstruction::Hold | CameraInstruction::Restart { enabled: true }
        );
        end = match entries.get(index + used) {
            Some(next) => next.offset,
            // Only the hold ends the decoded entries.
            None => entry.offset + 1,
        };
        if end > limit {
            bail!(
                "the instruction at {:#x} runs into the next program",
                entry.offset
            );
        }
        statements.push(statement);
        index += used;
        if ended {
            break;
        }
    }
    Ok(Walk {
        statements,
        end,
        ended,
    })
}

/// Returns the program name of a script and records its start and lane on first use.
fn name(
    named: &mut BTreeMap<usize, (String, CameraLane)>,
    script: &CameraScript,
    camera: &str,
    variant: usize,
) -> Result<String> {
    let start = script
        .entries
        .first()
        .map(|entry| entry.offset)
        .context("a camera script has no instruction")?;
    let (name, lane) = named.entry(start).or_insert_with(|| {
        (
            format!("{}_{camera}_{variant}", lane_word(&script.lane)),
            script.lane,
        )
    });
    if *lane != script.lane {
        bail!("the program at byte {start:#x} is an eye and a focus program");
    }
    Ok(name.clone())
}

/// Returns the block keyword of a lane.
fn lane_word(lane: &CameraLane) -> &'static str {
    match lane {
        CameraLane::Eye => "eye",
        CameraLane::Focus => "focus",
    }
}

/// Returns the statement of an instruction.
fn statement(instruction: &CameraInstruction) -> Result<String> {
    let frames = |duration: String| ("frames", duration);
    Ok(match instruction {
        CameraInstruction::Sound { sound } => call("sound.play", &[("sound", sound.to_string())]),
        CameraInstruction::Flash => call("screen.flash", &[]),
        CameraInstruction::VisualControl { index, value } => call(
            "visual.state",
            &[("index", index.to_string()), ("value", value.to_string())],
        ),
        CameraInstruction::Published => call("set", &[("to", "published".to_string())]),
        CameraInstruction::Interpolation { linear } => {
            let mode = if *linear { "linear" } else { "cosine" };
            call("easing", &[("mode", mode.to_string())])
        }
        CameraInstruction::Facing { enabled } => {
            call("facing_rotation", &[("enabled", enabled.to_string())])
        }
        CameraInstruction::FormationPose { index } => {
            call("formation.pose", &[("pose", index.to_string())])
        }
        CameraInstruction::SelectEnemy { enabled } => {
            call("select.actor3", &[("enabled", enabled.to_string())])
        }
        CameraInstruction::SelectTargetCenter => call("select.target_center", &[]),
        CameraInstruction::ActorAnchor { slot, duration } => call(
            "move",
            &[
                ("to", format!("anchor({slot})")),
                frames(duration.to_string()),
            ],
        ),
        CameraInstruction::Formation => call("set", &[("to", "pose".to_string())]),
        CameraInstruction::FormationMotion { duration } => call(
            "move",
            &[("to", "pose".to_string()), frames(duration.to_string())],
        ),
        CameraInstruction::Motion {
            point, duration, ..
        } => call(
            "move",
            &[("to", point_text(point)), frames(duration.to_string())],
        ),
        CameraInstruction::AbsoluteMotion {
            destination: [x, y, z],
            duration,
        } => call(
            "move",
            &[
                ("to", format!("position({x}, {y}, {z})")),
                frames(duration.to_string()),
            ],
        ),
        CameraInstruction::Tracking { point, duration } => call(
            "track",
            &[("to", point_text(point)), frames(duration.to_string())],
        ),
        CameraInstruction::SetPoint { point } => call("set", &[("to", point_text(point))]),
        CameraInstruction::Absolute {
            position: [x, y, z],
        } => call("set", &[("to", format!("position({x}, {y}, {z})"))]),
        CameraInstruction::Orbit {
            actor,
            distance_shift,
            angle,
            height,
        } => {
            let around = match actor {
                CameraActor::Acting => "acting",
                CameraActor::Selected => "selected",
                _ => bail!("an orbit around an actor slot has no source form"),
            };
            call(
                "orbit",
                &[
                    ("around", around.to_string()),
                    ("shift", distance_shift.to_string()),
                    ("angle", angle.to_string()),
                    ("height", height.to_string()),
                ],
            )
        }
        CameraInstruction::Spiral {
            angular_step,
            radius,
            angle,
            radius_step,
            vertical_step,
            duration,
        } => call(
            "spiral",
            &[
                ("angle_step", angular_step.to_string()),
                ("radius", radius.to_string()),
                ("angle", angle.to_string()),
                ("radius_step", radius_step.to_string()),
                ("height_step", vertical_step.to_string()),
                frames(duration.to_string()),
            ],
        ),
        CameraInstruction::Wait => call("wait", &[]),
        CameraInstruction::LoadWait { duration } => {
            call("wait.set", &[frames(duration.to_string())])
        }
        CameraInstruction::Restart { enabled: true } => "restart".to_string(),
        CameraInstruction::Restart { enabled: false } => {
            bail!("a restart without its `0xc0` byte has no source form")
        }
        CameraInstruction::Hold => "hold".to_string(),
        CameraInstruction::Stop { .. } => "stop".to_string(),
    })
}

/// Returns the source form of an actor point, such as `acting(point=0, offset=(0, -400, 0))`.
fn point_text(point: &CameraPoint) -> String {
    // Attachment selector -1 is the actor position.
    let attachment = match point.attachment {
        -1 => "base".to_string(),
        other => other.to_string(),
    };
    let [x, y, z] = point.offset;
    let rest = format!("point={attachment}, offset=({x}, {y}, {z})");
    match &point.actor {
        CameraActor::Acting => format!("acting({rest})"),
        CameraActor::Selected => format!("selected({rest})"),
        CameraActor::Explicit(actor) => format!("actor({actor}, {rest})"),
        CameraActor::Mapped(occurrence) => format!("result({occurrence}, {rest})"),
    }
}

/// Compiles a camera bank file.
///
/// Returns the bank and the warnings, or every problem found.
pub fn lower(
    file: &SyntaxFile,
    source: &str,
) -> Result<(CameraBankImage, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    if let Some(header) = &file.header {
        if header.language != "camera" {
            diagnostics.push(Diagnostic::error(
                Code::Header,
                header.span.clone(),
                "a `.casm` file must be `.language camera 1`",
            ));
        }
    }
    let mut programs: Vec<Program> = Vec::new();
    let mut cameras: BTreeMap<usize, Camera> = BTreeMap::new();
    let mut result: Option<Camera> = None;
    for node in &file.nodes {
        let Node::Block { head, body, .. } = node else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "a camera file contains only program and camera blocks",
            ));
            continue;
        };
        let words: Vec<&str> = head
            .tokens
            .iter()
            .map(|index| file.token_text(source, *index))
            .collect();
        match words.as_slice() {
            [kind @ ("eye" | "focus"), name, "{"] => {
                let lane = match *kind {
                    "eye" => CameraLane::Eye,
                    _ => CameraLane::Focus,
                };
                if programs.iter().any(|program| program.name == *name) {
                    diagnostics.push(Diagnostic::error(
                        Code::Name,
                        head.span.clone(),
                        format!("program `{name}` is defined twice"),
                    ));
                }
                let program = program(file, source, name, &head.span, lane, body);
                match program {
                    Ok(program) => programs.push(program),
                    Err(mut found) => diagnostics.append(&mut found),
                }
            }
            ["camera", identity, "{"] => {
                let camera = match camera(file, source, &head.span, body) {
                    Ok(camera) => camera,
                    Err(mut found) => {
                        diagnostics.append(&mut found);
                        continue;
                    }
                };
                let duplicate = match (*identity, identity.parse::<usize>()) {
                    ("result", _) => result.replace(camera).is_some(),
                    (_, Ok(number)) => cameras.insert(number, camera).is_some(),
                    _ => {
                        diagnostics.push(Diagnostic::error(
                            Code::Entry,
                            head.span.clone(),
                            "expected `camera N {` or `camera result {`",
                        ));
                        false
                    }
                };
                if duplicate {
                    diagnostics.push(Diagnostic::error(
                        Code::Entry,
                        head.span.clone(),
                        format!("camera {identity} is defined twice"),
                    ));
                }
            }
            _ => diagnostics.push(Diagnostic::error(
                Code::Syntax,
                head.span.clone(),
                "expected `eye name {`, `focus name {`, or `camera N {`",
            )),
        }
    }
    if let Some((number, camera)) = cameras
        .iter()
        .enumerate()
        .find(|(index, (number, _))| index != *number)
        .map(|(index, (_, camera))| (index, camera))
    {
        diagnostics.push(Diagnostic::error(
            Code::Entry,
            camera.span.clone(),
            format!("camera numbers run from 0 without gaps; camera {number} is missing"),
        ));
    }
    if cameras.is_empty() {
        diagnostics.push(Diagnostic::error(
            Code::Entry,
            0..0,
            "a bank needs camera 0",
        ));
    }
    let Some(result) = result else {
        diagnostics.push(Diagnostic::error(
            Code::Entry,
            0..0,
            "a bank needs `camera result`",
        ));
        return Err(diagnostics);
    };
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // Resolves the variant names to program indexes.
    let indexes: HashMap<&str, usize> = programs
        .iter()
        .enumerate()
        .map(|(index, program)| (program.name.as_str(), index))
        .collect();
    let mut resolve = |camera: &Camera| -> Vec<[usize; 2]> {
        let mut variants = Vec::new();
        for variant in &camera.variants {
            let mut pair = [0; 2];
            for ((slot, (name, span)), lane) in pair
                .iter_mut()
                .zip(variant)
                .zip([CameraLane::Eye, CameraLane::Focus])
            {
                match indexes.get(name.as_str()) {
                    Some(index) if programs.get(*index).is_some_and(|p| p.lane == lane) => {
                        *slot = *index
                    }
                    Some(_) => diagnostics.push(Diagnostic::error(
                        Code::Kind,
                        span.clone(),
                        format!("`{name}` is not {} program", article(&lane)),
                    )),
                    None => diagnostics.push(Diagnostic::error(
                        Code::Name,
                        span.clone(),
                        format!("no program `{name}`"),
                    )),
                }
            }
            variants.push(pair);
        }
        variants
    };
    let ordinary: Vec<Vec<[usize; 2]>> = cameras.values().map(&mut resolve).collect();
    let result = resolve(&result);
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // The result area starts at the first program that the result camera uses
    // after the last program that an ordinary camera uses.
    let last = ordinary
        .iter()
        .flatten()
        .flatten()
        .max()
        .map_or(0, |last| last + 1);
    let split = result
        .iter()
        .flatten()
        .filter(|index| **index >= last)
        .min()
        .copied()
        .unwrap_or(programs.len());
    let mut warnings = Vec::new();
    for (index, program) in programs.iter().enumerate() {
        if !program.fallthrough {
            continue;
        }
        match programs.get(index + 1) {
            Some(next) if index + 1 != split => {
                if next.lane != program.lane {
                    warnings.push(Diagnostic::warning(
                        Code::Kind,
                        program.span.clone(),
                        format!(
                            "`{}` continues into the {} program `{}`; it runs those statements as {} statements, and stops at the ones that {} programs lack",
                            program.name,
                            lane_word(&next.lane),
                            next.name,
                            lane_word(&program.lane),
                            lane_word(&program.lane)
                        ),
                    ));
                }
            }
            _ => diagnostics.push(Diagnostic::error(
                Code::Entry,
                program.span.clone(),
                format!(
                    "`{}` falls through, but no program follows it in its area",
                    program.name
                ),
            )),
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    let mut image = CameraBankImage::default();
    let mut offsets = Vec::new();
    for (index, program) in programs.iter().enumerate() {
        let area = match index < split {
            true => &mut image.programs,
            false => &mut image.result_programs,
        };
        // Programs start at multiples of four; the zero bytes between them run as `stop`.
        let padding = area.len().next_multiple_of(4) - area.len();
        if padding > 0 && index > 0 && index != split {
            if let Some(previous) = programs.get(index - 1).filter(|p| p.fallthrough) {
                warnings.push(Diagnostic::warning(
                    Code::Behavior,
                    previous.span.clone(),
                    format!(
                        "`{}` falls through {padding} alignment bytes, which run as `stop`",
                        previous.name
                    ),
                ));
            }
        }
        area.resize(area.len() + padding, 0);
        offsets.push(area.len());
        area.extend_from_slice(&program.bytes);
    }
    let starts = |variants: &[[usize; 2]]| {
        let mut starts = CameraStarts::default();
        for (variant, [eye, focus]) in variants.iter().enumerate() {
            if let (Some(slot), Some(offset)) = (starts.eye.get_mut(variant), offsets.get(*eye)) {
                *slot = *offset;
            }
            if let (Some(slot), Some(offset)) = (starts.focus.get_mut(variant), offsets.get(*focus))
            {
                *slot = *offset;
            }
        }
        starts
    };
    image.cameras = ordinary.iter().map(|variants| starts(variants)).collect();
    image.result = starts(&result);
    Ok((image, warnings))
}

/// Returns "an eye" or "a focus".
fn article(lane: &CameraLane) -> &'static str {
    match lane {
        CameraLane::Eye => "an eye",
        CameraLane::Focus => "a focus",
    }
}

/// Compiles the body of a program block.
fn program(
    file: &SyntaxFile,
    source: &str,
    name: &str,
    span: &Span,
    lane: CameraLane,
    body: &[Node],
) -> Result<Program, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut bytes = Vec::new();
    let mut fallthrough = false;
    let mut ended = false;
    for node in body {
        let Node::Statement(line) = node else {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                node.span(),
                "a camera program contains only statements",
            ));
            continue;
        };
        if fallthrough {
            diagnostics.push(Diagnostic::error(
                Code::Syntax,
                line.span.clone(),
                "`fallthrough` must be the last statement of a program",
            ));
        }
        let statement = match parse_statement(file, source, line) {
            Ok(statement) => statement,
            Err(diagnostic) => {
                diagnostics.push(diagnostic);
                continue;
            }
        };
        if matches!(&statement, Statement::Keyword { name, .. } if name == "fallthrough") {
            fallthrough = true;
            continue;
        }
        match instructions(&statement, &lane) {
            Ok(instructions) => {
                for instruction in &instructions {
                    if let Err(error) = instruction.encode(&lane, &mut bytes) {
                        diagnostics.push(Diagnostic::error(
                            Code::Represent,
                            line.span.clone(),
                            format!("{error:#}"),
                        ));
                    }
                }
                ended = matches!(
                    instructions.last(),
                    Some(CameraInstruction::Hold | CameraInstruction::Restart { .. })
                );
            }
            Err(mut found) => diagnostics.append(&mut found),
        }
    }
    if !ended && !fallthrough {
        diagnostics.push(Diagnostic::error(
            Code::Entry,
            span.clone(),
            "a program must end with `hold`, `restart`, or `fallthrough`",
        ));
    }
    match diagnostics.is_empty() {
        true => Ok(Program {
            name: name.to_string(),
            span: span.clone(),
            lane,
            bytes,
            fallthrough,
        }),
        false => Err(diagnostics),
    }
}

/// Reads the variants of a camera block.
fn camera(
    file: &SyntaxFile,
    source: &str,
    span: &Span,
    body: &[Node],
) -> Result<Camera, Vec<Diagnostic>> {
    let mut diagnostics = Vec::new();
    let mut variants = Vec::new();
    for node in body {
        let statement = match node {
            Node::Statement(line) => parse_statement(file, source, line),
            other => Err(Diagnostic::error(
                Code::Syntax,
                other.span(),
                "a camera block contains only `variant` statements",
            )),
        };
        let (arguments, span) = match statement {
            Ok(Statement::Call {
                name,
                arguments,
                span,
                ..
            }) if name == "variant" => (arguments, span),
            Ok(Statement::Call { span, .. } | Statement::Keyword { span, .. }) => {
                diagnostics.push(Diagnostic::error(
                    Code::Syntax,
                    span,
                    "expected `variant(eye=name, focus=name)`",
                ));
                continue;
            }
            Err(diagnostic) => {
                diagnostics.push(diagnostic);
                continue;
            }
        };
        let values = match bind(&VARIANT, &arguments, &span) {
            Ok(values) => values,
            Err(mut found) => {
                diagnostics.append(&mut found);
                continue;
            }
        };
        let names = values
            .iter()
            .zip(&arguments)
            .map(|(value, argument)| match value {
                Bound::Value(Value::Name(name)) => Ok((name.clone(), argument.span.clone())),
                _ => Err(Diagnostic::error(
                    Code::Kind,
                    argument.span.clone(),
                    "expected a program name",
                )),
            })
            .collect::<Result<Vec<_>, _>>();
        match names.map(<[(String, Span); 2]>::try_from) {
            Ok(Ok(pair)) => variants.push(pair),
            Ok(Err(_)) => {}
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    if variants.len() != 3 && diagnostics.is_empty() {
        diagnostics.push(Diagnostic::error(
            Code::Entry,
            span.clone(),
            format!(
                "a camera has three variants; this one has {}",
                variants.len()
            ),
        ));
    }
    match diagnostics.is_empty() {
        true => Ok(Camera {
            span: span.clone(),
            variants,
        }),
        false => Err(diagnostics),
    }
}

/// Returns the instructions of a statement in `lane`.
fn instructions(
    statement: &Statement,
    lane: &CameraLane,
) -> Result<Vec<CameraInstruction>, Vec<Diagnostic>> {
    let (name, arguments, span, name_span) = match statement {
        Statement::Keyword { name, span } => match name.as_str() {
            "hold" => return Ok(vec![CameraInstruction::Hold]),
            // Byte 0 is not an instruction in either lane; stock stops use it.
            "stop" => return Ok(vec![CameraInstruction::Stop { opcode: 0 }]),
            "restart" => return Ok(vec![CameraInstruction::Restart { enabled: true }]),
            _ => (name, &[][..], span, span),
        },
        Statement::Call {
            name,
            arguments,
            span,
            name_span,
        } => (name, arguments.as_slice(), span, name_span),
    };
    if name == "wait" && arguments.is_empty() {
        return Ok(vec![CameraInstruction::Wait]);
    }
    let Some(signature) = COMMANDS
        .iter()
        .chain([&FLASH])
        .find(|signature| signature.name == name)
    else {
        return Err(vec![Diagnostic::error(
            Code::Kind,
            name_span.clone(),
            format!("`{name}` is not a camera operation"),
        )]);
    };
    if *lane == CameraLane::Focus && EYE_ONLY.contains(&name.as_str()) {
        return Err(vec![Diagnostic::error(
            Code::Kind,
            name_span.clone(),
            format!("`{name}` is an eye operation; focus programs do not have it"),
        )]);
    }
    let values = bind(signature, arguments, span)?;
    let integer = |index: usize| match values.get(index) {
        Some(Bound::Integer(value)) => *value,
        _ => 0,
    };
    let word = |index: usize| i16::try_from(integer(index)).unwrap_or(0);
    let byte = |index: usize| i8::try_from(integer(index)).unwrap_or(0);
    let choice = |index: usize| match values.get(index) {
        Some(Bound::Choice(choice)) => *choice,
        _ => 0,
    };
    let target = || match values.first() {
        Some(Bound::Value(value)) => target(value, &argument_span(arguments, "to", span)),
        _ => Err(Diagnostic::error(
            Code::Argument,
            span.clone(),
            "expected `to`",
        )),
    };
    let wrong = |what: &str| {
        vec![Diagnostic::error(
            Code::Kind,
            argument_span(arguments, "to", span),
            format!("`{name}` cannot take {what}"),
        )]
    };
    let frames = |min: i64, max: i64, form: &str| {
        let value = integer(1);
        match (min..=max).contains(&value) {
            true => Ok(value),
            false => Err(vec![Diagnostic::error(
                Code::Represent,
                argument_span(arguments, "frames", span),
                format!("{form} takes {min} to {max} frames"),
            )]),
        }
    };
    Ok(match name.as_str() {
        "move" => vec![match target().map_err(|diagnostic| vec![diagnostic])? {
            Target::Actor(point) => CameraInstruction::Motion {
                ground_focus: matches!(point.actor, CameraActor::Mapped(_))
                    && *lane == CameraLane::Focus,
                point,
                duration: u8::try_from(frames(1, 255, "a move to an actor")?).unwrap_or(0),
            },
            Target::Position(destination) => CameraInstruction::AbsoluteMotion {
                destination,
                duration: frames(1, 127, "a move to a position")? as i16,
            },
            Target::Anchor(slot) => CameraInstruction::ActorAnchor {
                slot,
                duration: frames(1, 127, "a move to an anchor")? as i16,
            },
            Target::Pose => CameraInstruction::FormationMotion {
                duration: frames(1, 127, "a move to the pose")? as i16,
            },
            Target::Published => return Err(wrong("`published`")),
        }],
        "track" => match target().map_err(|diagnostic| vec![diagnostic])? {
            Target::Actor(point) if !matches!(point.actor, CameraActor::Mapped(_)) => {
                vec![CameraInstruction::Tracking {
                    point,
                    duration: i16::from(byte(1)),
                }]
            }
            _ => {
                return Err(wrong(
                    "this point; it follows `acting`, `selected`, or `actor`",
                ))
            }
        },
        "set" => vec![match target().map_err(|diagnostic| vec![diagnostic])? {
            Target::Actor(point) if !matches!(point.actor, CameraActor::Mapped(_)) => {
                CameraInstruction::SetPoint { point }
            }
            Target::Position(position) => CameraInstruction::Absolute { position },
            Target::Pose => CameraInstruction::Formation,
            Target::Published => CameraInstruction::Published,
            _ => return Err(wrong("this point")),
        }],
        "orbit" => vec![CameraInstruction::Orbit {
            actor: match choice(0) {
                0 => CameraActor::Acting,
                _ => CameraActor::Selected,
            },
            distance_shift: byte(1),
            angle: word(2),
            height: word(3),
        }],
        "spiral" => vec![CameraInstruction::Spiral {
            angular_step: word(0),
            radius: word(1),
            angle: word(2),
            radius_step: word(3),
            vertical_step: word(4),
            duration: word(5),
        }],
        "easing" => vec![CameraInstruction::Interpolation {
            linear: choice(0) == 1,
        }],
        "facing_rotation" => vec![CameraInstruction::Facing {
            enabled: choice(0) == 1,
        }],
        "formation.pose" => vec![CameraInstruction::FormationPose { index: byte(0) }],
        "select.target_center" => vec![CameraInstruction::SelectTargetCenter],
        "select.actor3" => vec![CameraInstruction::SelectEnemy {
            enabled: choice(0) == 1,
        }],
        "wait" => vec![
            CameraInstruction::LoadWait {
                duration: i16::from(byte(0)),
            },
            CameraInstruction::Wait,
        ],
        "wait.set" => vec![CameraInstruction::LoadWait {
            duration: i16::from(byte(0)),
        }],
        "sound.play" => vec![CameraInstruction::Sound {
            sound: u16::try_from(integer(0)).unwrap_or(0),
        }],
        "visual.state" => vec![CameraInstruction::VisualControl {
            index: byte(0),
            value: byte(1),
        }],
        _ => vec![CameraInstruction::Flash],
    })
}

/// Returns the byte range of the argument `name`, or `span` when it is missing.
fn argument_span(arguments: &[Argument], name: &str, span: &Span) -> Span {
    arguments
        .iter()
        .find(|argument| argument.name.as_deref() == Some(name))
        .map_or(span.clone(), |argument| argument.span.clone())
}

/// Returns the point of a `to` value.
fn target(value: &Value, span: &Span) -> Result<Target, Diagnostic> {
    let error = |message: &str| Diagnostic::error(Code::Kind, span.clone(), message);
    let integer = |value: Option<&Value>, min: i64, max: i64| match value {
        Some(Value::Integer(number)) if (min..=max).contains(number) => Ok(*number),
        Some(Value::Integer(number)) => Err(Diagnostic::error(
            Code::Range,
            span.clone(),
            format!("{number} is outside {min} to {max}"),
        )),
        _ => Err(error(&format!("expected a number from {min} to {max}"))),
    };
    let coordinates = |values: &[Value]| -> Result<[i16; 3], Diagnostic> {
        match values {
            [x, y, z] => Ok([
                integer(Some(x), -32768, 32767)? as i16,
                integer(Some(y), -32768, 32767)? as i16,
                integer(Some(z), -32768, 32767)? as i16,
            ]),
            _ => Err(error("expected three coordinates")),
        }
    };
    let (name, arguments) = match value {
        Value::Name(name) if name == "pose" => return Ok(Target::Pose),
        Value::Name(name) if name == "published" => return Ok(Target::Published),
        Value::Call { name, arguments } => (name.as_str(), arguments.as_slice()),
        _ => return Err(error("expected a point")),
    };
    let positional: Vec<&Value> = arguments
        .iter()
        .take_while(|argument| argument.name.is_none())
        .map(|argument| &argument.value)
        .collect();
    let named = arguments.get(positional.len()..).unwrap_or(&[]);
    let actor = match (name, positional.as_slice()) {
        ("position", values) if named.is_empty() => {
            let values: Vec<Value> = values.iter().map(|value| (*value).clone()).collect();
            return Ok(Target::Position(coordinates(&values)?));
        }
        ("anchor", [slot]) if named.is_empty() => {
            return Ok(Target::Anchor(integer(Some(slot), 0, 1)? as i8));
        }
        ("acting", []) => CameraActor::Acting,
        ("selected", []) => CameraActor::Selected,
        ("actor", [actor]) => CameraActor::Explicit(integer(Some(actor), -128, 127)? as i8),
        ("result", [actor]) => CameraActor::Mapped(integer(Some(actor), -128, 127)? as i8),
        _ => {
            return Err(error(
                "expected `position(x, y, z)`, `acting(...)`, `selected(...)`, `actor(A, ...)`, `result(N, ...)`, `anchor(S)`, `pose`, or `published`",
            ))
        }
    };
    let values = bind(&POINT, named, span).map_err(|found| {
        found
            .into_iter()
            .next()
            .unwrap_or_else(|| error("invalid point"))
    })?;
    let attachment = match values.first() {
        Some(Bound::Value(Value::Name(name))) if name == "base" => -1,
        Some(Bound::Value(value)) => integer(Some(value), -128, 127)? as i8,
        _ => return Err(error("expected `point`")),
    };
    let offset = match values.get(1) {
        Some(Bound::Value(Value::Tuple(values))) => coordinates(values)?,
        _ => return Err(error("expected `offset=(x, y, z)`")),
    };
    Ok(Target::Actor(CameraPoint {
        actor,
        attachment,
        offset,
    }))
}

/// Returns the VFS path of a stock bank.
fn bank_path(bank: usize) -> VFSPath {
    VFSPath::from(format!("ff7/data/lang-en/battle/camdat{bank}.bin"))
}

/// Decompiles the stock banks into `catalog/battle/cameras/`.
pub fn decompile_all(vfs: &VFS, catalog: &Path) -> Result<()> {
    let folder = catalog.join("battle").join("cameras");
    fs::create_dir_all(&folder)?;
    for bank in 0..BANKS {
        let bytes = vfs.get(bank_path(bank))?;
        let parsed = CameraBank::from_reader(&mut Cursor::new(&bytes))?;
        fs::write(
            folder.join(format!("bank{bank}.casm")),
            raise(&bytes, &parsed)?,
        )?;
    }
    Ok(())
}

/// Compiles `catalog/battle/cameras/` into `output/lang-en/battle/camdatN.bin`.
///
/// Returns the diagnostics of every file that has any, with the file's path and contents.
pub fn compile_all(catalog: &Path, output: &mut Output) -> Result<Vec<CheckedFile>> {
    let folder = catalog.join("battle").join("cameras");
    let target = Path::new("lang-en").join("battle");
    let mut checked = Vec::new();
    for bank in 0..BANKS {
        let path = folder.join(format!("bank{bank}.casm"));
        let source =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let (file, mut diagnostics) = syntax::parse(&source);
        if diagnostics.is_empty() {
            match lower(&file, &source) {
                Ok((image, mut warnings)) => {
                    output.write(target.join(format!("camdat{bank}.bin")), image.to_bytes()?)?;
                    diagnostics.append(&mut warnings);
                }
                Err(mut found) => diagnostics.append(&mut found),
            }
        }
        if !diagnostics.is_empty() {
            checked.push(CheckedFile {
                source: SourceFile::new(path, source),
                diagnostics,
            });
        }
    }
    Ok(checked)
}

/// Returns the names of the camera statements, for the reference check.
pub fn command_names() -> Vec<&'static str> {
    COMMANDS
        .iter()
        .map(|signature| signature.name)
        .chain([FLASH.name, "hold", "stop", "restart"])
        .collect()
}

/// Rebuilds the stock banks and compares them with the stock files.
pub fn rebuild_all(vfs: &VFS) -> Result<Report> {
    let mut report = Report::default();
    for bank in 0..BANKS {
        let stock = vfs.get(bank_path(bank))?;
        let outcome = rebuild(&stock).unwrap_or_else(|error| Outcome::Failed(format!("{error:#}")));
        report.units.push((format!("camdat{bank}"), outcome));
    }
    Ok(report)
}

/// Rebuilds a bank from its stock bytes.
fn rebuild(stock: &[u8]) -> Result<Outcome> {
    let bank = CameraBank::from_reader(&mut Cursor::new(stock))?;
    let source = raise(stock, &bank)?;
    let (file, diagnostics) = syntax::parse(&source);
    if let Some(diagnostic) = diagnostics.first() {
        bail!(
            "the decompiled source does not parse: {}",
            diagnostic.message
        );
    }
    let (image, _) = lower(&file, &source).map_err(|found| {
        anyhow!(
            "the decompiled source does not compile: {}",
            found
                .iter()
                .find(|diagnostic| diagnostic.severity == Severity::Error)
                .map_or("", |diagnostic| diagnostic.message.as_str())
        )
    })?;
    let rebuilt = image.to_bytes()?;
    if first_difference(stock, &rebuilt).is_none() {
        return Ok(Outcome::Identical);
    }
    let again = CameraBank::from_reader(&mut Cursor::new(&rebuilt))?;
    let pairs = |bank: &CameraBank| -> Vec<Vec<CameraInstruction>> {
        bank.ordinary
            .iter()
            .chain([&bank.result])
            .flat_map(|pair| pair.eye.iter().chain(&pair.focus))
            .map(|script| {
                script
                    .entries
                    .iter()
                    // Stop bytes are aliases of each other.
                    .map(|entry| match entry.instruction {
                        CameraInstruction::Stop { .. } => CameraInstruction::Stop { opcode: 0 },
                        ref other => other.clone(),
                    })
                    .collect()
            })
            .collect()
    };
    Ok(match pairs(&bank) == pairs(&again) {
        true => Outcome::Normalized(format!(
            "unread bytes: {} bytes that no camera reaches are left out; every camera runs the same instructions",
            stock.len().saturating_sub(rebuilt.len())
        )),
        false => Outcome::Failed("a camera runs other instructions".to_string()),
    })
}
