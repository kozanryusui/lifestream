//! Inspects border texture files (btl_win) from the menu LGP.
//!
//! Loads the single and split border TEX files, reports their format,
//! and analyzes the pixel layout to identify border piece positions.

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::TEX;
use lifestream_vfs::VFSPath;

/// Options of the border texture report.
#[derive(Args)]
pub struct Options {}

/// Prints the format and palette-index layout of the border textures.
pub fn run(_args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;

    let candidates = [
        "ff7/data/menu/btl_win_h.tex",
        "ff7/data/menu/btl_win_l.tex",
        "ff7/data/menu/btl_win_a_h.tex",
        "ff7/data/menu/btl_win_b_h.tex",
        "ff7/data/menu/btl_win_c_h.tex",
        "ff7/data/menu/btl_win_d_h.tex",
    ];

    for path in &candidates {
        let exists = vfs.file_exists(VFSPath::from(*path));
        println!("{}: {}", path, if exists { "FOUND" } else { "not found" });
    }

    // Load and inspect the single hi-res border texture.
    println!("\n=== btl_win_h.tex ===");
    if let Ok(tex) = vfs.get_parsed::<TEX>("ff7/data/menu/btl_win_h.tex") {
        inspect_tex("btl_win_h", &tex);
    }

    println!("\n=== btl_win_l.tex ===");
    if let Ok(tex) = vfs.get_parsed::<TEX>("ff7/data/menu/btl_win_l.tex") {
        inspect_tex("btl_win_l", &tex);
    }

    // Load split textures.
    for suffix in ["a", "b", "c", "d"] {
        let path = format!("ff7/data/menu/btl_win_{}_h.tex", suffix);
        println!("\n=== btl_win_{}_h.tex ===", suffix);
        if let Ok(tex) = vfs.get_parsed::<TEX>(path.as_str()) {
            inspect_tex(&format!("btl_win_{}_h", suffix), &tex);
        }
    }

    // Detailed analysis of the single border texture layout.
    // The lo-res border pieces in window.bin are at rows 224-255.
    // The hi-res border function uses different UV coordinates.
    // Let's find where content is in btl_win_h.
    println!("\n=== Content analysis: btl_win_h.tex ===");
    if let Ok(tex) = vfs.get_parsed::<TEX>("ff7/data/menu/btl_win_h.tex") {
        analyze_content("btl_win_h", &tex);

        // Show full border region (rows 192-255, cols 0-63) as ASCII art.
        // Use palette indices to see the actual tile content.
        println!("\n=== btl_win_h.tex rows 192-255, cols 0-63 (palette index) ===");
        let tw = tex.width;
        if let Some(indices) = get_palette_indices(&tex) {
            for y in 192..256 {
                print!("  {:3}: ", y);
                for x in 0..64 {
                    let idx = indices[y * tw + x];
                    if idx == 0 {
                        print!(" ");
                    } else if idx < 10 {
                        print!("{}", idx);
                    } else {
                        print!("{}", (b'a' + idx - 10) as char);
                    }
                }
                println!();
            }
        } else {
            let rgba = tex.rgba_data();
            println!("  (not paletted, showing alpha)");
            for y in 192..256 {
                print!("  {:3}: ", y);
                for x in 0..64 {
                    let a = rgba[(y * tw + x) * 4 + 3];
                    if a == 0 {
                        print!(" ");
                    } else {
                        print!("#");
                    }
                }
                println!();
            }
        }
    }

    // Inspect split border textures — check if they have larger border tiles.
    for suffix in ["a", "b", "c", "d"] {
        let path = format!("ff7/data/menu/btl_win_{}_h.tex", suffix);
        if let Ok(tex) = vfs.get_parsed::<TEX>(path.as_str()) {
            let tw = tex.width;
            println!(
                "\n=== btl_win_{}_h.tex rows 224-255, cols 0-63 (palette index) ===",
                suffix
            );
            if let Some(indices) = get_palette_indices(&tex) {
                for y in 224..256.min(tex.height) {
                    print!("  {:3}: ", y);
                    for x in 0..64.min(tw) {
                        let idx = indices[y * tw + x];
                        if idx == 0 {
                            print!(" ");
                        } else if idx < 10 {
                            print!("{}", idx);
                        } else {
                            print!("{}", (b'a' + idx - 10) as char);
                        }
                    }
                    println!();
                }
            }
            // Show full-width rows 192-255 for split C (the main border tex).
            if suffix == "c" {
                println!("\n=== btl_win_c_h.tex rows 192-255 FULL WIDTH (palette index) ===",);
                if let Some(indices) = get_palette_indices(&tex) {
                    for y in 192..256.min(tex.height) {
                        print!("  {:3}: ", y);
                        for x in 0..tw {
                            let idx = indices[y * tw + x];
                            if idx == 0 {
                                print!(" ");
                            } else if idx < 10 {
                                print!("{}", idx);
                            } else {
                                print!("{}", (b'a' + idx - 10) as char);
                            }
                        }
                        println!();
                    }
                }
            }
        }
    }

    // Detailed palette analysis for cursor debugging.
    println!("\n=== Cursor palette analysis ===");

    // btl_win_b_h.tex - hand cursor source
    if let Ok(tex) = vfs.get_parsed::<TEX>("ff7/data/menu/btl_win_b_h.tex") {
        println!("\nbtl_win_b_h.tex palettes:");
        for p in 0..tex.palettes().len().min(8) {
            if let Some(pal) = tex.palette(p) {
                let entries: Vec<String> = pal
                    .iter()
                    .take(16)
                    .enumerate()
                    .map(|(i, c)| format!("[{}]=({},{},{},{})", i, c.r, c.g, c.b, c.a))
                    .collect();
                println!("  Palette {}: {}", p, entries.join(" "));
            }
        }

        // Check cursor region pixel indices - show as grid
        if let Some(indices) = tex.palette_indices() {
            println!("\n  Cursor region (192,16)-(240,42) pixel index grid:");
            for y in 16..42 {
                print!("    row {:2}: ", y);
                for x in 192..240 {
                    let idx = indices[y * tex.width + x];
                    print!("{:2} ", idx);
                }
                println!();
            }

            println!("\n  Cursor region used palette indices:");
            let mut used = std::collections::BTreeSet::new();
            for y in 16..42 {
                for x in 192..240 {
                    let idx = indices[y * tex.width + x];
                    used.insert(idx);
                }
            }
            println!("    {:?}", used);

            println!("\n  Color mapping per index:");
            for &idx in &used {
                print!("    idx {:2}:", idx);
                for p in 0..6 {
                    if let Some(pal) = tex.palette(p) {
                        if let Some(c) = pal.get(idx as usize) {
                            print!(" p{}=({:3},{:3},{:3},{:3})", p, c.r, c.g, c.b, c.a);
                        }
                    }
                }
                println!();
            }
        }
    }

    // btl_win_a_h.tex - shadow source
    if let Ok(tex) = vfs.get_parsed::<TEX>("ff7/data/menu/btl_win_a_h.tex") {
        println!("\nbtl_win_a_h.tex palettes:");
        for p in 0..tex.palettes().len().min(6) {
            if let Some(pal) = tex.palette(p) {
                let entries: Vec<String> = pal
                    .iter()
                    .take(16)
                    .enumerate()
                    .map(|(i, c)| format!("[{}]=({},{},{},{})", i, c.r, c.g, c.b, c.a))
                    .collect();
                println!("  Palette {}: {}", p, entries.join(" "));
            }
        }

        // Check shadow region pixel indices
        if let Some(indices) = tex.palette_indices() {
            println!("\n  Shadow region (48,152)-(96,160) used palette indices:");
            let mut used = std::collections::BTreeSet::new();
            for y in 152..160 {
                for x in 48..96 {
                    let idx = indices[y * tex.width + x];
                    used.insert(idx);
                }
            }
            println!("    {:?}", used);

            println!("\n  Color mapping per index:");
            for &idx in &used {
                print!("    idx {:2}:", idx);
                for p in 0..6 {
                    if let Some(pal) = tex.palette(p) {
                        if let Some(c) = pal.get(idx as usize) {
                            print!(" p{}=({:3},{:3},{:3},{:3})", p, c.r, c.g, c.b, c.a);
                        }
                    }
                }
                println!();
            }
        }
    }

    Ok(())
}

fn inspect_tex(_name: &str, tex: &TEX) {
    println!(
        "  Size: {}x{}, format: {:?}, palettes: {}",
        tex.width,
        tex.height,
        tex.pixel_format,
        tex.palettes().len()
    );

    // Count opaque pixels.
    let rgba = tex.rgba_data();
    let total = tex.width * tex.height;
    let opaque: usize = (0..total).filter(|&i| rgba[i * 4 + 3] > 0).count();
    println!(
        "  Opaque pixels: {} / {} ({:.1}%)",
        opaque,
        total,
        opaque as f64 / total as f64 * 100.0
    );

    // Show palette colors if paletted.
    if let Some(pal) = tex.palette(0) {
        println!("  Palette 0 (first 8 entries):");
        for (i, c) in pal.iter().take(8).enumerate() {
            println!("    [{}] RGBA({}, {}, {}, {})", i, c.r, c.g, c.b, c.a);
        }
    }
}

fn analyze_content(name: &str, tex: &TEX) {
    let rgba = tex.rgba_data();
    let w = tex.width;
    let h = tex.height;

    // Find opaque bounds.
    let mut min_x = w;
    let mut max_x = 0;
    let mut min_y = h;
    let mut max_y = 0;

    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 0 {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    println!(
        "  {} opaque bounds: x={}..={}, y={}..={}",
        name, min_x, max_x, min_y, max_y
    );

    // Show opaque pixel count per 8-pixel row band.
    println!("  Opaque pixels per 8px row band:");
    for band in 0..(h / 8) {
        let y_start = band * 8;
        let mut count = 0;
        for y in y_start..(y_start + 8) {
            for x in 0..w {
                if y < h && rgba[(y * w + x) * 4 + 3] > 0 {
                    count += 1;
                }
            }
        }
        if count > 0 {
            println!("    rows {:3}-{:3}: {} opaque", y_start, y_start + 7, count);
        }
    }
}

/// Returns the raw palette indices if the texture is paletted.
fn get_palette_indices(tex: &TEX) -> Option<Vec<u8>> {
    tex.palette_indices().map(|s| s.to_vec())
}
