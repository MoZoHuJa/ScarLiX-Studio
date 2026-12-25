//! Dev tool: write the sample theme's dark+light Noctalia palette
//! to a file given as argv[1], so it can be checked offline with
//! `noctalia theme --theme-json <file> --both`. Writes only the
//! named file; never touches live Noctalia configuration.

use scarlix_adapter_noctalia::palette_json_with_variant;
use scarlix_core::ThemeTokens;

fn main() {
    let dest = std::env::args()
        .nth(1)
        .expect("usage: dump_palette <palette.json>");
    let tokens = ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .expect("sample tokens parse");
    let palette = palette_json_with_variant(&tokens, true, "both").expect("both variants render");
    std::fs::write(&dest, palette).expect("palette file writes");
    println!("written: {dest}");
}
