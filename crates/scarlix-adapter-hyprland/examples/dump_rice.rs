//! Print the generated Hyprland Lua module for the Cozy Top
//! template (offline `Hyprland --verify-config` verification; see
//! docs/adapters/hyprland-verification.md).
use scarlix_core::ThemeTokens;

fn main() {
    let tokens = ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .unwrap();
    let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
    rice.compositor.target = "hyprland".into();
    rice.compositor.gaming = true;
    rice.compositor.autostart_apps = vec!["noctalia".into()];
    print!(
        "{}",
        scarlix_adapter_hyprland::render_hyprland_rice_lua(&rice).unwrap()
    );
}
