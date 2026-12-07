//! Prints parsed field metadata.

use lifestream_formats::FLD;

/// Prints parsed field metadata.
pub(super) fn print_field_info(field: &FLD) {
    println!("Field name: {}", field.name);
    println!("Coordinate scale: {}", field.coordinate_scale);

    println!("Number of exits: {:?}", field.exits.len());
    for (k, exit) in field.exits.iter().enumerate() {
        println!("\tExit {}", k);
        println!("\t\tLine start {:?}", exit.trigger_line_start);
        println!("\t\tLine end {:?}", exit.trigger_line_end);
        println!("\t\tDestination X {}", exit.destination_x);
        println!("\t\tDestination Y {}", exit.destination_y);
        println!("\t\tDestination walkmesh {}", exit.destination_walkmesh);
        println!("\t\tDestination field ID {}", exit.destination_field_id);
        println!(
            "\t\tDestination orientation {}",
            exit.destination_orientation
        );
    }
    println!(
        "Exit helper visibility bytes: {:?}",
        field.exit_arrow_visibility
    );

    println!("Number of map arrows: {:?}", field.arrows.len());
    for (k, arrow) in field.raw_arrows.iter().enumerate() {
        println!("\tMap arrow {}", k);
        println!("\t\tPosition {:?}", arrow.position);
        println!("\t\tType {:?}", arrow.arrow_type);
    }

    println!("Number of triggers: {:?}", field.triggers.len());
    for (k, trigger) in field.triggers.iter().enumerate() {
        println!("\tTrigger {}", k);
        println!("\t\tLine start {:?}", trigger.trigger_line_start);
        println!("\t\tLine end {:?}", trigger.trigger_line_end);
        println!("\t\tLayer ID {}", trigger.register_index);
        println!("\t\tLayer state {}", trigger.register_bit);
        println!("\t\tTrigger type {:?}", trigger.behavior);
        println!(
            "\t\tTrigger sound {:?} -> {:?}",
            trigger.sound_id,
            trigger.sound_id.to_sound_id()
        );
    }

    println!("Number of cameras: {:?}", field.cameras.len());
    for (k, camera) in field.cameras.iter().enumerate() {
        println!("\tCamera {}", k);
        println!("\t\tAxis x {:?}", camera.axis_x);
        println!("\t\tAxis y {:?}", camera.axis_y);
        println!("\t\tAxis z {:?}", camera.axis_z);
        println!("\t\tPosition {:?}", camera.position);
        println!(
            "\t\tScreen anchor ({}, {})",
            camera.screen_x, camera.screen_y
        );
        println!("\t\tZoom {:?}", camera.focal_length);
    }

    println!("Number of models {}", field.models.len());
    for (i, model) in field.models.iter().enumerate() {
        println!("\tModel {}", i);
        println!("\tModel name: {}", model.name);
        println!("\t\tModel file: {}", model.hrc);
        println!("\t\tModel type: {:?}", model.model_type);
        println!("\t\tModel scale: {}", model.scale);
        println!("\t\tNumber of animations: {}", model.animations.len());
        for (j, animation) in model.animations.iter().enumerate() {
            println!(
                "\t\t\tAnimation {}: {} (speed_factor: {})",
                j, animation.name, animation.speed_factor
            );
        }
    }

    println!("Number of entities {}", field.entities.len());
    for (i, entity) in field.entities.iter().enumerate() {
        println!("\tEntity {}", i);
        println!("\t\tEntity name: {}", entity.name);
        println!(
            "\t\tNumber of entity script entry slots: {}",
            entity.script_entry_offsets.len()
        );
    }
    println!("Script arena byte length: {}", field.script_arena.len());

    println!("Number of textures: {}", field.textures.len());
    for (i, texture) in field.textures.iter().enumerate() {
        let texture = match texture {
            Some(t) => t,
            None => continue,
        };
        println!("\tTexture {}", i);
        println!("\t\tTexture is big: {}", texture.big);
        println!("\t\tTexture index: {:?}", texture.pixel_format);
    }
    println!("Camera focus height: {}", field.camera_focus_height);
    println!(
        "Camera range: left={}, top={}, right={}, bottom={}",
        field.camera_range.left,
        field.camera_range.top,
        field.camera_range.right,
        field.camera_range.bottom
    );
    println!(
        "Camera diagonal restriction: {:?}",
        field.camera_diagonal_restriction
    );

    for (i, parallax) in field.parallax.iter().enumerate() {
        match parallax {
            Some(p) => {
                println!(
                    "Parallax layer {} (bg layer {}): area {}x{} px, scroll ({}, {}), multiplier ({}, {})",
                    i,
                    i + 2,
                    p.width,
                    p.height,
                    p.initial_scroll_x,
                    p.initial_scroll_y,
                    p.parallax_multiplier_x,
                    p.parallax_multiplier_y,
                );
            }
            None => {
                println!("Parallax layer {} (bg layer {}): None", i, i + 2);
            }
        }
    }

    println!("Number of layers: {}", field.layers.len());
    for (i, layer) in field.layers.iter().enumerate() {
        let layer = match layer {
            Some(l) => l,
            None => continue,
        };
        println!("\tLayer {}", i);
        println!("\t\tWidth: {}", layer.width);
        println!("\t\tHeight: {}", layer.height);

        let mut states: Vec<(u8, u8)> = layer
            .tiles
            .iter()
            .map(|t| (t.visibility_register_index, t.visibility_bitmask))
            .collect();
        states.sort();
        states.dedup();
        println!("\t\tUsed (parameter, state) combinations: {:?}", states);

        println!("\t\tTile count: {}", layer.tiles.len());
        for (k, tile) in layer.tiles.iter().enumerate() {
            println!("\t\t\tLayer {} tile number: {}", i, k);
            println!("\t\t\t\tTile Z order: {:?}", tile.z_order);
            println!(
                "\t\t\t\tTile runtime_z_depth_1: {:?}",
                tile.runtime_z_depth_1
            );
            println!("\t\t\t\tTile legacy_source_x: {:?}", tile.legacy_source_x);
            println!("\t\t\t\tTile legacy_source_y: {:?}", tile.legacy_source_y);
            println!("\t\t\t\tTile source_u: {:?}", tile.source_u);
            println!("\t\t\t\tTile source_v: {:?}", tile.source_v);
            println!("\t\t\t\tTile position_x: {:?}", tile.position_x);
            println!("\t\t\t\tTile position_y: {:?}", tile.position_y);
            println!("\t\t\t\tTile source_x: {:?}", tile.source_x);
            println!("\t\t\t\tTile source_y: {:?}", tile.source_y);
            println!("\t\t\t\tTile source_x2: {:?}", tile.source_x2);
            println!("\t\t\t\tTile source_y2: {:?}", tile.source_y2);
            println!("\t\t\t\tTile unused_width: {:?}", tile.unused_width);
            println!("\t\t\t\tTile unused_height: {:?}", tile.unused_height);
            println!(
                "\t\t\t\tTile palette_index: {:?}",
                tile.active_palette_index
            );
            println!("\t\t\t\tTile param: {:?}", tile.visibility_register_index);
            println!("\t\t\t\tTile state: {:?}", tile.visibility_bitmask);
            println!(
                "\t\t\t\tTile alternate texture page: {:?}",
                tile.alternate_texture_page
            );
            println!(
                "\t\t\t\tTile texture page metadata: {:?}",
                tile.texture_page_metadata
            );
            println!("\t\t\t\tTile blend mode: {:?}", tile.blend_mode);
            println!("\t\t\t\tTile texture index: {:?}", tile.texture_index);
            println!("\t\t\t\tTile texture index 2: {:?}", tile.texture_index2);
            println!("\t\t\t\tTile pixel format: {:?}", tile.pixel_format);
        }
    }
}
