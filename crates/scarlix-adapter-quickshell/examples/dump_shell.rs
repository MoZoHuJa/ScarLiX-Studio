//! Print the generated Studio shell.qml for the Cozy Top template
//! (offline qmllint verification; see docs/adapters/quickshell-verification.md).
use scarlix_core::ThemeTokens;

fn main() {
    let tokens = ThemeTokens::from_json(include_str!(
        "../../../examples/themes/midnight/theme/tokens.json"
    ))
    .unwrap();
    let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
    rice.shell.target = "quickshell".into();
    print!("{}", scarlix_adapter_quickshell::render_shell_qml(&rice));
}
