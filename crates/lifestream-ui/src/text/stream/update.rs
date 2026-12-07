//! Dialog text update implementation lives here.

use super::*;

/// Advances the text streaming each frame, spawning glyphs just-in-time.
///
/// Uses the game's credit-based system: each frame accumulates credits
/// proportional to [`TextSpeed::chars_per_tick`] plus a scroll bonus
/// from holding confirm. Each glyph costs [`TextSpeed::cost_per_char`]
/// credits. Control actions pause or reset the stream.
///
/// Height of a dialog text line in logical pixels.
pub(super) const LINE_HEIGHT: f32 = 16.0;

/// Duration for automatic page-scroll animation.
const PAGE_SCROLL_DURATION: f32 = 8.0 / 30.0;

/// Top edge of the clipped text viewport in logical window pixels.
pub(super) const TEXT_CLIP_TOP: f32 = 4.0;

/// Top text baseline position in logical window pixels.
pub(super) const TEXT_TOP: f32 = 6.0;

/// Choice cursor hand X position in logical pixels.
const ASK_CURSOR_X: f32 = 5.0;

/// Choice cursor hand Y offset: `selection * 16 + 6`.
const ASK_CURSOR_Y_OFFSET: f32 = 6.0;

/// Height of a choice row in logical UI pixels.
const ASK_ROW_HEIGHT: f32 = 16.0;

/// Marker component for the choice cursor hand entity.
#[derive(Component, Debug)]
pub struct AskCursorHand;

/// Associates a choice cursor hand with its dialog window.
#[derive(Component, Debug)]
pub struct AskCursorOwner {
    /// Entity id of the dialog window content root that owns the cursor.
    ///
    /// Produced when an [`AskState`] enters selection mode. The value stays
    /// valid until the dialog window despawns.
    window_entity: Entity,
}

/// Stores logical glyph geometry for scroll clipping.
///
/// The values use logical window pixels with a top-left origin. The
/// stream system converts them to Bevy center-origin coordinates after
/// applying the current page scroll offset.
#[derive(Component, Debug)]
pub struct DialogGlyphLayout {
    /// Left edge in logical window pixels.
    pub(super) logical_x: f32,
    /// Top edge in logical window pixels.
    pub(super) logical_y: f32,
    /// Drawn quad width in logical window pixels.
    pub(super) width: f32,
    /// Drawn quad height in logical window pixels.
    pub(super) height: f32,
    /// UV rectangle in the selected font atlas.
    pub(super) uv: UiAtlasUv,
}

/// Advances dialog playback by one fixed tick in the scene's late fixed phase.
///
/// [`DialogContent::rules`] selects the field or world playback rules. Glyphs
/// and the choice hand take the [`RenderLayers`] of the window root, so they draw
/// on the same camera as the window frame and background.
pub fn ui_stream_text(
    mut commands: Commands,
    speed: Res<TextSpeed>,
    fixed_input: Option<Res<FixedPlayerInput>>,
    input_status: Res<DialogInputPolicy>,
    mut ui: LifestreamUi,
    mut stream_query: Query<(
        Entity,
        &DialogContent,
        &WindowPhase,
        &RenderLayers,
        &mut TextStream,
        &mut ScrollSpeed,
        Option<&Children>,
        Option<&mut AskState>,
    )>,
    mut cursor_hand_query: Query<(&AskCursorOwner, &mut Transform), With<AskCursorHand>>,
    mut glyph_layout_query: Query<
        (&DialogGlyphLayout, &Mesh2d, &mut Transform),
        (With<DialogGlyph>, Without<AskCursorHand>),
    >,
    mut sfx_messages: MessageWriter<PlaySound>,
) {
    // One fixed tick is one game frame at 30 Hz.
    let dt = 1.0 / 30.0;

    for (
        window_entity,
        dialog,
        window_phase,
        layer,
        mut stream,
        mut scroll,
        maybe_children,
        mut maybe_ask,
    ) in &mut stream_query
    {
        let world = dialog.rules == TextRules::World;
        // World text stops while its window grows or shrinks; field text
        // continues while its window shrinks.
        if world && !matches!(window_phase, WindowPhase::Open) {
            continue;
        }
        let input_enabled = dialog.interactable && !matches!(window_phase, WindowPhase::Closing);
        let dialog_input_enabled = input_enabled && (world || input_status.allowed);
        let pressed = |button| {
            fixed_input
                .as_ref()
                .is_some_and(|input| input.was_pressed(button))
        };
        let held = fixed_input
            .as_ref()
            .is_some_and(|input| input.is_held(InputButton::Ok));
        let confirm_pressed = dialog_input_enabled && pressed(InputButton::Ok);
        let confirm_held = dialog_input_enabled && held;
        let text_scroll = stream.text_scroll;
        match &mut stream.phase {
            TextStreamPhase::Streaming => {
                // Scale frame delta to game ticks (30 Hz).
                let tick_scale = dt * 30.0;

                // Accelerate scroll_speed while confirm is held,
                // decelerate otherwise.
                // Only interactable windows respond to player input.
                if confirm_held {
                    // Field text accelerates by two per frame, world text by one.
                    let acceleration = if world { 1.0 } else { 2.0 };
                    scroll.0 = (scroll.0 + acceleration * tick_scale).min(128.0);
                } else {
                    scroll.0 = (scroll.0 - tick_scale).max(1.0);
                }

                // Accumulate credits using the game's formula:
                // credits += chars_per_tick + (scroll_speed >> 4) * cost_per_char
                let scroll_bonus = (scroll.0 as u32 >> 4) as f32;
                let credits_per_tick = speed.chars_per_tick + scroll_bonus * speed.cost_per_char;
                stream.accumulator += if dialog.immediate {
                    256.0
                } else {
                    credits_per_tick * tick_scale
                };

                let cost = if dialog.immediate {
                    1.0
                } else {
                    speed.cost_per_char
                };
                while (if world {
                    stream.accumulator > cost
                } else {
                    stream.accumulator >= cost
                }) && stream.cursor < stream.actions.len()
                {
                    match &stream.actions[stream.cursor] {
                        StreamAction::EmitGlyph(glyph) => {
                            spawn_glyph(
                                &mut commands,
                                window_entity,
                                dialog,
                                glyph,
                                &ui.gui,
                                &mut ui.meshes,
                                layer,
                                stream.text_scroll,
                            );
                            stream.cursor += 1;
                            stream.accumulator -= cost;
                        }
                        StreamAction::WaitForInput => {
                            stream.phase = TextStreamPhase::WaitingForInput;
                            stream.cursor += 1;
                            stream.accumulator = 0.0;
                            break;
                        }
                        StreamAction::WaitTimed(ticks) => {
                            stream.phase = TextStreamPhase::WaitingTimed { remaining: *ticks };
                            stream.cursor += 1;
                            stream.accumulator = 0.0;
                            break;
                        }
                        StreamAction::ClearWindow => {
                            stream.phase = TextStreamPhase::WaitingForClear;
                            stream.cursor += 1;
                            stream.accumulator = 0.0;
                            break;
                        }
                        StreamAction::ScrollWait => {
                            stream.phase = TextStreamPhase::WaitingForScrollOut;
                            stream.cursor += 1;
                            stream.accumulator = 0.0;
                            scroll.0 = 1.0;
                            break;
                        }
                        StreamAction::AutoPageScroll => {
                            stream.phase = TextStreamPhase::WaitingForPageScroll;
                            stream.cursor += 1;
                            stream.accumulator = 0.0;
                            scroll.0 = 1.0;
                            break;
                        }
                    }
                }

                if stream.cursor >= stream.actions.len() {
                    stream.phase = TextStreamPhase::Done;
                }
            }
            TextStreamPhase::WaitingForInput => {
                // Non-interactable windows skip the wait entirely.
                if !dialog.interactable || confirm_pressed {
                    stream.phase = TextStreamPhase::Streaming;
                }
            }
            TextStreamPhase::WaitingForClear => {
                // Wait for confirm, then despawn all glyph children and
                // resume streaming on the next page.
                if !dialog.interactable || confirm_pressed {
                    clear_visible_text(
                        &mut commands,
                        &mut stream,
                        &mut scroll,
                        maybe_children,
                        &mut glyph_layout_query,
                    );
                    stream.phase = TextStreamPhase::Streaming;
                }
            }
            TextStreamPhase::WaitingForScrollOut => {
                // Non-interactable windows skip the wait entirely.
                if !dialog.interactable || confirm_pressed {
                    begin_scroll_out(&mut stream, maybe_children, &mut glyph_layout_query);
                }
            }
            TextStreamPhase::ScrollingOut { target, distance } => {
                let scroll_finished = step_scroll_out(
                    dialog,
                    maybe_children,
                    text_scroll,
                    target,
                    distance,
                    dt,
                    confirm_held,
                    &mut scroll,
                    &mut glyph_layout_query,
                    &mut ui.meshes,
                );

                if scroll_finished {
                    clear_visible_text(
                        &mut commands,
                        &mut stream,
                        &mut scroll,
                        maybe_children,
                        &mut glyph_layout_query,
                    );
                    stream.phase = TextStreamPhase::Streaming;
                }
            }
            TextStreamPhase::WaitingForPageScroll => {
                // Non-interactable windows skip the wait entirely.
                if !dialog.interactable || confirm_pressed {
                    stream.phase = TextStreamPhase::PageScrolling { elapsed: 0.0 };
                }
            }
            TextStreamPhase::PageScrolling { elapsed } => {
                *elapsed += dt;
                let progress = (*elapsed / PAGE_SCROLL_DURATION).min(1.0);
                let scroll = stream.text_scroll + LINE_HEIGHT * progress;
                update_glyph_clipping(
                    dialog,
                    maybe_children,
                    scroll,
                    &mut glyph_layout_query,
                    &mut ui.meshes,
                );

                if progress >= 1.0 {
                    stream.text_scroll += LINE_HEIGHT;
                    despawn_scrolled_out_glyphs(
                        &mut commands,
                        maybe_children,
                        stream.text_scroll,
                        &mut glyph_layout_query,
                    );
                    update_glyph_clipping(
                        dialog,
                        maybe_children,
                        stream.text_scroll,
                        &mut glyph_layout_query,
                        &mut ui.meshes,
                    );
                    stream.phase = TextStreamPhase::Streaming;
                }
            }
            TextStreamPhase::WaitingTimed { remaining } => {
                if *remaining == 0 {
                    stream.phase = TextStreamPhase::Streaming;
                } else {
                    *remaining -= 1;
                }
            }
            TextStreamPhase::Done => {
                if let Some(ask) = maybe_ask.as_ref() {
                    // Choice dialog: spawn cursor and enter selection mode.
                    let cursor_y = ask.selection as f32 * ASK_ROW_HEIGHT + ASK_CURSOR_Y_OFFSET;
                    let surface = UiWindowSurface::new(
                        window_entity,
                        dialog.width,
                        dialog.height,
                        layer.clone(),
                        UiArtSet::Low,
                    );
                    ui.hand_cursor(
                        &mut commands,
                        &surface,
                        (AskCursorHand, AskCursorOwner { window_entity }),
                        UiPointLowRes::new(ASK_CURSOR_X, cursor_y),
                        UiWindowLayer::Cursor.z(),
                    );
                    stream.phase = TextStreamPhase::WaitingForAsk;
                } else if confirm_pressed {
                    // Message: defer close notification until animation
                    // completes so the VM does not reuse the window slot
                    // while the close animation is still playing.
                    commands.entity(window_entity).insert((
                        WindowPhase::Closing,
                        PendingClose {
                            ask_selection: None,
                        },
                    ));
                }
            }
            TextStreamPhase::WaitingForAsk => {
                if !dialog_input_enabled {
                    continue;
                }

                let Some(ref mut ask) = maybe_ask else {
                    // Shouldn't happen, but recover gracefully.
                    stream.phase = TextStreamPhase::Done;
                    continue;
                };

                let mut selection_changed = false;

                if pressed(InputButton::Up) && ask.selection > ask.first {
                    ask.selection -= 1;
                    selection_changed = true;
                }
                if pressed(InputButton::Down) && ask.selection < ask.last {
                    ask.selection += 1;
                    selection_changed = true;
                }

                // Reposition cursor and play feedback sound when selection changes.
                if selection_changed {
                    sfx_messages.write(PlaySound::menu(SoundEffect::Cursor));
                    let cursor_y = ask.selection as f32 * ASK_ROW_HEIGHT + ASK_CURSOR_Y_OFFSET;
                    let hand_position = window_cursor_position(
                        ASK_CURSOR_X,
                        cursor_y,
                        f32::from(dialog.width),
                        f32::from(dialog.height),
                        UiWindowLayer::Cursor.z(),
                    );
                    for (owner, mut transform) in &mut cursor_hand_query {
                        if owner.window_entity == window_entity {
                            transform.translation.x = hand_position.x;
                            transform.translation.y = hand_position.y;
                            break;
                        }
                    }
                }

                if confirm_pressed {
                    // The original game plays the cursor sound on confirm.
                    sfx_messages.write(PlaySound::menu(SoundEffect::Cursor));

                    // Defer selection writeback until the close animation
                    // completes so the VM does not reuse the window slot
                    // while the close animation is still playing.
                    commands.entity(window_entity).insert((
                        WindowPhase::Closing,
                        PendingClose {
                            ask_selection: Some(ask.selection),
                        },
                    ));
                }
            }
        }
    }
}
