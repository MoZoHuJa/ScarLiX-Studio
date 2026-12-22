//! Dev tool: generate the sample Noctalia plugin scaffold into a
//! directory given as argv[1], so it can be checked offline with
//! `noctalia plugins lint <dir>`. Generates inert text only; never
//! executes, installs or enables the plugin.

use std::path::PathBuf;

use scarlix_adapter_noctalia::plugin_scaffold::plan_noctalia_widget_export;
use scarlix_core::theme_engine::apply_export_plan;
use scarlix_core::{PluginManifest, WidgetDescriptor};

fn main() {
    let dest = PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: dump_scaffold <dest-dir>"),
    );
    let plugin = PluginManifest::from_json(include_str!(
        "../../../examples/plugins/example-plugin/plugin.json"
    ))
    .expect("sample plugin parses");
    let widget = WidgetDescriptor::from_json(include_str!(
        "../../../examples/widgets/system-monitor/widget.json"
    ))
    .expect("sample widget parses");
    let plan = plan_noctalia_widget_export(&plugin, &widget, &dest).expect("plan succeeds");
    let report = apply_export_plan(&plan, true, &|_| Ok(())).expect("apply succeeds");
    println!("written: {:?}", report.written);
}
