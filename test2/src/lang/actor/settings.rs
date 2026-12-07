//! Writes and reads the `[battle]` section of a battle model's `model.toml`.
//!
//! The section holds the model settings and camera settings that the game
//! keeps at the start of the actor member:
//!
//! | Key | Value |
//! | --- | --- |
//! | `extent` | Distance for approaches and effect radii, in native battle units |
//! | `disappearance` | Default disappearance mode, 0 to 63 |
//! | `attachment_points` | Model point of each of the 16 point slots |
//! | `pointer_y` | Y of the selection pointer, in native battle units; enemies also place status icons at `pointer_y - 900` |
//! | `unused_y` | Word without effect, in native battle units |
//! | `status_y` | Y of the status icons of a party model, in native battle units; enemies do not read it |
//! | `class` | Model class: an enemy with a class other than 0 keeps its facing when hit; a party model with class 0 draws weapon 15 with an HP-dependent color. Written only when not 0 |
//! | `keeps_facing` | The model keeps its facing when hit; written only when true |
//! | `draws_weapon` | The model draws its weapon; written only when true |
//! | `shadow.scale` | Shadow width along X and Z, 1.0 is the base size |
//! | `shadow.offset`, `shadow.at_origin` | Shadow shift along native Z, or a shadow fixed at the battle origin |
//! | `camera.factors` | Camera offset factors along X, Y, and Z |
//! | `camera.height` | Camera height adjustment, in native battle units |
//! | `camera.anchors` | Two camera anchors, each an eye and a focus relative to the actor |
//!
//! Scales are multiples of 1/4096 and camera factors multiples of 1/256, so
//! that they convert to the native fixed-point values without rounding. The
//! three reserved words and the high byte of the flag word are 0 in every
//! stock model and have no key.

use crate::diagnostic::{Code, Diagnostic};
use crate::source::Span;

use anyhow::{bail, Result};
use lifestream_formats::battle::{
    ActorCameraAnchor, ActorCameraSettings, ActorModelSettings, ActorShadow, ActorShadowOffset,
    Disappearance, ModelClass,
};
use std::array::from_fn;
use std::fmt::Write;
use toml_edit::{Item, Value};

/// Returns the `[battle]` section for the model and camera settings of a member.
///
/// Fails for values that the section cannot hold: reserved words other than
/// 0 and attachment slots without a model point.
pub fn render(model: &ActorModelSettings, camera: &ActorCameraSettings) -> Result<String> {
    if model.reserved != 0
        || model.reserved_flags != 0
        || camera.reserved != 0
        || camera.trailing_reserved != 0
    {
        bail!("a reserved header word is not 0");
    }
    let mut points = Vec::new();
    for point in &model.attachments {
        match point {
            Some(point) => points.push(point.to_string()),
            None => bail!("an attachment slot has no model point"),
        }
    }
    let triple = |values: &[i16; 3]| format!("[{}, {}, {}]", values[0], values[1], values[2]);
    let mut out = String::new();
    let _ = writeln!(out, "\n[battle]");
    let _ = writeln!(out, "extent = {}", model.extent);
    let _ = writeln!(out, "disappearance = {}", model.disappearance.to_raw());
    let _ = writeln!(out, "attachment_points = [{}]", points.join(", "));
    let _ = writeln!(out, "pointer_y = {}", model.pointer_y);
    let _ = writeln!(out, "unused_y = {}", model.unused_y);
    let _ = writeln!(out, "status_y = {}", model.status_y);
    if let ModelClass::Other(class) = model.class {
        let _ = writeln!(out, "class = {class}");
    }
    if model.keeps_facing {
        let _ = writeln!(out, "keeps_facing = true");
    }
    if model.draws_weapon {
        let _ = writeln!(out, "draws_weapon = true");
    }
    let _ = writeln!(out, "\n[battle.shadow]");
    let _ = writeln!(
        out,
        "scale = [{:?}, {:?}]",
        f64::from(model.shadow.scale_x) / 4096.0,
        f64::from(model.shadow.scale_z) / 4096.0
    );
    match &model.shadow.offset {
        ActorShadowOffset::Origin => {
            let _ = writeln!(out, "at_origin = true");
        }
        ActorShadowOffset::Offset(offset) => {
            let _ = writeln!(out, "offset = {offset}");
        }
    }
    let [x, y, z] = camera.offset_scale.map(|factor| f64::from(factor) / 256.0);
    let _ = writeln!(out, "\n[battle.camera]");
    let _ = writeln!(out, "factors = [{x:?}, {y:?}, {z:?}]");
    let _ = writeln!(out, "height = {}", camera.height);
    let _ = writeln!(out, "anchors = [");
    for anchor in &camera.anchors {
        let _ = writeln!(
            out,
            "    {{ eye = {}, focus = {} }},",
            triple(&anchor.position),
            triple(&anchor.focus)
        );
    }
    let _ = writeln!(out, "]");
    Ok(out)
}

/// Collects the problems found while reading the section.
struct Reader {
    /// Problems found so far.
    diagnostics: Vec<Diagnostic>,
    /// Byte range of the section, for missing keys.
    section: Span,
}

/// Returns the model and camera settings of the `[battle]` section.
///
/// `battle` is the section item of the parsed `model.toml`.
pub fn read(battle: &Item) -> Result<(ActorModelSettings, ActorCameraSettings), Vec<Diagnostic>> {
    let mut reader = Reader {
        diagnostics: Vec::new(),
        section: battle.span().unwrap_or(0..0),
    };
    let shadow = battle.get("shadow");
    let camera = battle.get("camera");
    let points =
        reader.integers::<16>(battle.get("attachment_points"), "attachment_points", 0, 127);
    let [scale_x, scale_z] = reader.fixed::<2>(
        shadow.and_then(|shadow| shadow.get("scale")),
        "shadow.scale",
        4096.0,
    );
    let at_origin = shadow
        .and_then(|shadow| shadow.get("at_origin"))
        .and_then(Item::as_bool)
        .unwrap_or(false);
    let offset = shadow.and_then(|shadow| shadow.get("offset"));
    let offset = match (at_origin, offset) {
        (true, None) => ActorShadowOffset::Origin,
        (false, Some(_)) => match reader.integer(offset, "shadow.offset", -32768, 32767) {
            // `-1` is the native form of `at_origin`.
            -1 => {
                reader.error(
                    offset,
                    "`shadow.offset = -1` has no native form; use `at_origin = true`",
                );
                ActorShadowOffset::Origin
            }
            value => ActorShadowOffset::Offset(value as i16),
        },
        _ => {
            reader.error(
                shadow,
                "`[battle.shadow]` needs either `offset` or `at_origin = true`",
            );
            ActorShadowOffset::Origin
        }
    };
    let model = ActorModelSettings {
        class: match reader.optional(battle.get("class"), "class", 0, 0xffff) as u16 {
            0 => ModelClass::Standard,
            class => ModelClass::Other(class),
        },
        disappearance: Disappearance::from_raw(reader.integer(
            battle.get("disappearance"),
            "disappearance",
            0,
            63,
        ) as u8),
        keeps_facing: reader.switch(battle.get("keeps_facing"), "keeps_facing"),
        draws_weapon: reader.switch(battle.get("draws_weapon"), "draws_weapon"),
        reserved_flags: 0,
        extent: reader.integer(battle.get("extent"), "extent", -32768, 32767) as i16,
        shadow: ActorShadow {
            scale_x,
            scale_z,
            offset,
        },
        pointer_y: reader.integer(battle.get("pointer_y"), "pointer_y", -32768, 32767) as i16,
        unused_y: reader.integer(battle.get("unused_y"), "unused_y", -32768, 32767) as i16,
        status_y: reader.integer(battle.get("status_y"), "status_y", -32768, 32767) as i16,
        attachments: points.map(|point| Some(point as u8)),
        reserved: 0,
    };

    let anchors = camera
        .and_then(|camera| camera.get("anchors"))
        .and_then(Item::as_array);
    let mut records = Vec::new();
    for anchor in anchors.iter().flat_map(|anchors| anchors.iter()) {
        let table = anchor.as_inline_table();
        let eye = reader.value_integers::<3>(table.and_then(|table| table.get("eye")), "eye");
        let focus = reader.value_integers::<3>(table.and_then(|table| table.get("focus")), "focus");
        records.push(ActorCameraAnchor {
            position: eye.map(|value| value as i16),
            focus: focus.map(|value| value as i16),
        });
    }
    let anchors = match <[ActorCameraAnchor; 2]>::try_from(records) {
        Ok(anchors) => anchors,
        Err(_) => {
            reader.error(
                camera.and_then(|camera| camera.get("anchors")),
                "`camera.anchors` needs two anchors `{ eye = [x, y, z], focus = [x, y, z] }`",
            );
            from_fn(|_| ActorCameraAnchor {
                position: [0; 3],
                focus: [0; 3],
            })
        }
    };
    let camera = ActorCameraSettings {
        offset_scale: reader.fixed::<3>(
            camera.and_then(|camera| camera.get("factors")),
            "camera.factors",
            256.0,
        ),
        reserved: 0,
        anchors,
        height: reader.integer(
            camera.and_then(|camera| camera.get("height")),
            "camera.height",
            -32768,
            32767,
        ) as i16,
        trailing_reserved: 0,
    };
    match reader.diagnostics.is_empty() {
        true => Ok((model, camera)),
        false => Err(reader.diagnostics),
    }
}

impl Reader {
    /// Records a problem at `item`, or at the section when the item is missing.
    fn error(&mut self, item: Option<&Item>, message: &str) {
        let span = item
            .and_then(Item::span)
            .unwrap_or_else(|| self.section.clone());
        self.diagnostics
            .push(Diagnostic::error(Code::Kind, span, message));
    }

    /// Returns an integer key from `min` to `max`.
    fn integer(&mut self, item: Option<&Item>, key: &str, min: i64, max: i64) -> i64 {
        match item.and_then(Item::as_integer) {
            Some(value) if (min..=max).contains(&value) => value,
            Some(value) => {
                let span = item
                    .and_then(Item::span)
                    .unwrap_or_else(|| self.section.clone());
                self.diagnostics.push(Diagnostic::error(
                    Code::Range,
                    span,
                    format!("`{key}` = {value} is outside {min} to {max}"),
                ));
                0
            }
            None => {
                self.error(
                    item,
                    &format!("`{key}` needs an integer from {min} to {max}"),
                );
                0
            }
        }
    }

    /// Returns an optional integer key from `min` to `max`, 0 when it is missing.
    fn optional(&mut self, item: Option<&Item>, key: &str, min: i64, max: i64) -> i64 {
        match item {
            Some(_) => self.integer(item, key, min, max),
            None => 0,
        }
    }

    /// Returns an optional boolean key, false when it is missing.
    fn switch(&mut self, item: Option<&Item>, key: &str) -> bool {
        match item {
            Some(entry) => entry.as_bool().unwrap_or_else(|| {
                self.error(item, &format!("`{key}` needs `true` or `false`"));
                false
            }),
            None => false,
        }
    }

    /// Returns an array key of `N` integers from `min` to `max`.
    fn integers<const N: usize>(
        &mut self,
        item: Option<&Item>,
        key: &str,
        min: i64,
        max: i64,
    ) -> [i64; N] {
        let values: Option<Vec<i64>> = item
            .and_then(Item::as_array)
            .map(|array| array.iter().filter_map(Value::as_integer).collect());
        match values.map(<[i64; N]>::try_from) {
            Some(Ok(values)) if values.iter().all(|value| (min..=max).contains(value)) => values,
            _ => {
                self.error(
                    item,
                    &format!("`{key}` needs {N} integers from {min} to {max}"),
                );
                [0; N]
            }
        }
    }

    /// Returns an inline array value of `N` signed 16-bit integers.
    fn value_integers<const N: usize>(&mut self, value: Option<&Value>, key: &str) -> [i64; N] {
        let values: Option<Vec<i64>> = value
            .and_then(Value::as_array)
            .map(|array| array.iter().filter_map(Value::as_integer).collect());
        match values.map(<[i64; N]>::try_from) {
            Some(Ok(values)) if values.iter().all(|value| (-32768..=32767).contains(value)) => {
                values
            }
            _ => {
                let span = value
                    .and_then(Value::span)
                    .unwrap_or_else(|| self.section.clone());
                self.diagnostics.push(Diagnostic::error(
                    Code::Kind,
                    span,
                    format!("`{key}` needs {N} integers from -32768 to 32767"),
                ));
                [0; N]
            }
        }
    }

    /// Returns an array key of `N` numbers as unsigned fixed-point values with `unit` steps per 1.0.
    fn fixed<const N: usize>(&mut self, item: Option<&Item>, key: &str, unit: f64) -> [u16; N] {
        let values: Option<Vec<Option<f64>>> = item.and_then(Item::as_array).map(|array| {
            array
                .iter()
                .map(|value| {
                    value
                        .as_float()
                        .or_else(|| value.as_integer().map(|value| value as f64))
                })
                .collect()
        });
        let mut out = [0; N];
        let fits = values.as_ref().is_some_and(|values| values.len() == N)
            && values
                .iter()
                .flatten()
                .zip(out.iter_mut())
                .all(|(value, slot)| {
                    let Some(value) = value else {
                        return false;
                    };
                    let steps = value * unit;
                    // The value must convert without rounding.
                    if steps.fract() != 0.0 || !(0.0..=65535.0).contains(&steps) {
                        return false;
                    }
                    *slot = steps as u16;
                    true
                });
        if !fits {
            self.diagnostics.push(Diagnostic::error(
                Code::Represent,
                item.and_then(Item::span)
                    .unwrap_or_else(|| self.section.clone()),
                format!("`{key}` needs {N} numbers from 0 that are multiples of 1/{unit}"),
            ));
        }
        out
    }
}
