//! Print the generated Noctalia rice config for the sample rice.
//! Used for offline verification with the installed binary:
//! `cargo run -p scarlix-adapter-noctalia --example dump_rice`

use scarlix_adapter_noctalia::rice_layout::render_noctalia_rice_toml;
use scarlix_core::rice::RiceProject;

fn main() {
    let rice = RiceProject::from_json(include_str!(
        "../../../examples/rices/midnight-cozy/rice/rice.json"
    ))
    .expect("sample rice parses");
    print!(
        "{}",
        render_noctalia_rice_toml(&rice).expect("sample rice renders")
    );
}
