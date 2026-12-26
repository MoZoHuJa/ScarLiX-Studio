//! Print the generated Studio shell.qml for the Cozy Top template
//! plus cpu/ram/weather bar items (weather explicitly configured),
//! so offline qmllint covers every live-data block (point 12; see
//! docs/adapters/quickshell-verification.md).
use scarlix_core::rice::BarItem;
use scarlix_core::ThemeTokens;

fn main() {
    let tokens = ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .unwrap();
    let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
    rice.shell.target = "quickshell".into();
    let item = |kind: &str| BarItem {
        id: kind.into(),
        kind: kind.into(),
        label: kind.into(),
        enabled: true,
        settings: Default::default(),
    };
    rice.shell.bar.end.push(item("cpu"));
    rice.shell.bar.end.push(item("ram"));
    let mut weather = item("weather");
    weather
        .settings
        .insert("weatherSource".into(), serde_json::json!("open-meteo"));
    weather
        .settings
        .insert("latitude".into(), serde_json::json!(48.1486));
    weather
        .settings
        .insert("longitude".into(), serde_json::json!(17.1077));
    weather
        .settings
        .insert("locationName".into(), serde_json::json!("Bratislava"));
    rice.shell.bar.end.push(weather);
    print!("{}", scarlix_adapter_quickshell::render_shell_qml(&rice));
}
