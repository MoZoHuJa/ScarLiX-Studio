//! Dev tool: generate a palette from an image file given as
//! argv[1] (optional argv[2] = mode id) and print the seeds and
//! derived colors. Read-only; the image is sampled, never copied.

use scarlix_core::palette::{generate_from_image_file, PaletteMode};
use scarlix_core::ThemeTokens;

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: palette_from_image <image> [mode]");
    let mode = PaletteMode::parse(&std::env::args().nth(2).unwrap_or_else(|| "midnight".into()))
        .expect("known mode");
    let base = ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .expect("sample tokens parse");
    let generated = generate_from_image_file(&base, std::path::Path::new(&path), mode)
        .expect("palette generates");
    println!("source: {}", generated.source);
    for seed in &generated.seed_colors {
        println!("seed {} share {:.4}", seed.hex, seed.share);
    }
    for (name, hex) in &generated.tokens.colors {
        println!("{name} {hex}");
    }
    for check in &generated.contrast {
        println!(
            "contrast {} {:.2} aa={}",
            check.pair, check.ratio, check.passes_aa
        );
    }
}
