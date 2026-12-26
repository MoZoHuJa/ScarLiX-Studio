//! ScarLiX Studio's own Quickshell shell generator (Milestone R).
//!
//! Renders a universal rice into a **Studio-owned** Quickshell
//! configuration: `quickshell/scarlix/shell.qml` (bar, launcher,
//! notification popups) plus the universal `rice/rice.json`, a
//! README and the export manifest. The QML is generated from
//! Studio's own templates in this file — no third-party QML is
//! copied. Quickshell itself is an external **LGPL-3.0** runtime
//! dependency; Studio neither bundles nor links it.
//!
//! Verified 2026-12-25 against the installed `noctalia-qs 0.0.12`
//! package (Quickshell fork powering Noctalia; see
//! `docs/adapters/quickshell-verification.md`):
//!
//! - Config discovery: `qs -c <name>` runs
//!   `<xdg config>/quickshell/<name>/shell.qml`; `qs -p <path>`
//!   runs a config folder directly (`quickshell --help`).
//! - Types from the installed QML type info: `ShellRoot`,
//!   `PanelWindow` (anchors, implicit size, color), `Variants`
//!   over `Quickshell.screens`, `DesktopEntries.applications`
//!   with `DesktopEntry.name` / `execute()`, and
//!   `Quickshell.Services.Notifications.NotificationServer`
//!   (`onNotification`, `keepOnReload`, `trackedNotifications`,
//!   notification `summary`/`body`/`appName`/`tracked`).
//! - A probe `shell.qml` with exactly these constructs passes
//!   `qmllint` offline (exit 0; the known `PanelWindow is not
//!   creatable` interface warning only — the concrete window type
//!   is provided by the runtime plugin).
//!
//! Live bar data (point 12), verified against the installed
//! `noctalia-qs 0.0.12` QML type info on hugox 2026-12-26:
//! battery via `Quickshell.Services.UPower`
//! (`UPower.displayDevice`: `ready`, `isLaptopBattery`,
//! `percentage` 0..1, `state`/`UPowerDeviceState`), network via
//! `Quickshell.Networking` (`Networking.devices.values`,
//! `NetworkDevice.connected`/`name`, `WifiDevice.networks`,
//! `WifiNetwork.name`/`connected`), volume via
//! `Quickshell.Services.Pipewire` (`Pipewire.defaultAudioSink`,
//! `PwNode.audio.volume`/`muted`, `PwObjectTracker` required for
//! live audio properties), CPU/RAM via `Quickshell.Io.FileView`
//! over `/proc/stat` + `/proc/meminfo` (Timer reload, `onLoaded`).
//! Imports and data code are emitted only for kinds present in
//! the rice. Weather has no Quickshell service: it is emitted
//! only when the bar item carries an explicit opt-in
//! `WeatherConfig` (latitude/longitude + `open-meteo` source),
//! as a visible `XMLHttpRequest` to that fixed URL every
//! 30 minutes — without the configuration no network code exists
//! in the generated file at all. Kinds without a verified live
//! source (brightness, temperature, bluetooth, …) stay labeled
//! pills; no system data is faked.
//!
//! Honest limits: the generated shell was **not run in a live
//! session** by Studio; rendering, launcher focus and notification
//! behavior are owner-verified only. The editor owns the
//! generated files: re-export replaces them through the
//! transactional plan/apply, and hand edits belong in the rice.

use std::path::Path;

use scarlix_adapter_sdk::capability::CapabilitySupport;
use scarlix_adapter_sdk::compatibility::{CompatibilityFinding, CompatibilityStatus};
use scarlix_adapter_sdk::manifest::{
    Entrypoint, FeatureSupport, InstallationSupport, ManifestCapabilities, TargetRef, TargetVersion,
};
use scarlix_adapter_sdk::{
    AdapterManifest, CapabilityReport, CompatibilityReport, DesktopAdapter, EnvironmentInfo,
    ProjectInput, Provenance,
};
use scarlix_core::rice::{BarPosition, RiceProject};
use scarlix_core::shell::{
    ReadinessProbe, ShellAction, ShellActionBinding, ShellDescriptor, ShellRuntimeKind,
    StopStrategy,
};
use scarlix_core::theme_engine::{
    adapter_export_manifest_json_ext, content_hash, plan_file, ExportPlan, EXPORT_MANIFEST_FILE,
};
use scarlix_core::{ProjectError, ProjectManifest, ThemeTokens};

pub const ADAPTER_ID: &str = "scarlix.quickshell";
pub const ADAPTER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SHELL_QML_PATH: &str = "quickshell/scarlix/shell.qml";
pub const SHELL_README_PATH: &str = "quickshell/scarlix/README.md";
/// Runtime the templates were lint-verified against. This is not a
/// support claim for a live session.
pub const LINT_VERIFIED_RUNTIME: &str = "noctalia-qs 0.0.12 (Quickshell fork)";

pub struct QuickshellAdapter;

fn color(tokens: &ThemeTokens, name: &str, fallback: &str) -> String {
    tokens
        .colors
        .get(name)
        .filter(|c| c.starts_with('#') && c.len() == 7)
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

/// Escape a string for a QML double-quoted literal.
fn qml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Bar kinds with a verified live data source in the generated
/// shell (point 12). Everything else renders as its label.
pub const LIVE_KINDS: &[&str] = &[
    "clock", "date", "battery", "network", "volume", "cpu", "ram", "memory", "weather",
];

fn pill_qml(item: &scarlix_core::rice::BarItem, indent: &str) -> String {
    let (id, kind, label) = (&item.id, item.kind.as_str(), item.label.as_str());
    // QML ids must be unique per file; derive from the rice item id.
    let text_id: String = format!(
        "pill_{}",
        id.chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect::<String>()
    );
    let fallback = qml_string(label);
    // Live kinds bind to root data properties (see live_data_qml);
    // an empty live value falls back to the label, never to a
    // made-up number. Battery hides entirely without a battery.
    let (text, visible) = match kind {
        "clock" => ("Qt.formatDateTime(root.now, \"hh:mm\")".to_string(), None),
        "date" => (
            "Qt.formatDateTime(root.now, \"dd.MM.yyyy\")".to_string(),
            None,
        ),
        "battery" => (
            format!("root.batteryText !== \"\" ? root.batteryText : {fallback}"),
            Some("root.batteryPresent".to_string()),
        ),
        "network" => (
            format!("root.networkText !== \"\" ? root.networkText : {fallback}"),
            None,
        ),
        "volume" => (
            format!("root.volumeText !== \"\" ? root.volumeText : {fallback}"),
            None,
        ),
        "cpu" => (
            format!("root.cpuText !== \"\" ? root.cpuText : {fallback}"),
            None,
        ),
        "ram" | "memory" => (
            format!("root.ramText !== \"\" ? root.ramText : {fallback}"),
            None,
        ),
        "weather"
            if scarlix_core::live_data::WeatherConfig::from_settings(&item.settings).is_some() =>
        {
            (
                format!("root.weatherText !== \"\" ? root.weatherText : {fallback}"),
                None,
            )
        }
        _ => (fallback, None),
    };
    let visible = visible
        .map(|v| format!("{indent}    visible: {v}\n"))
        .unwrap_or_default();
    let click = if kind == "launcher" {
        format!(
            "{indent}    MouseArea {{ anchors.fill: parent; onClicked: root.launcherOpen = !root.launcherOpen }}\n"
        )
    } else {
        String::new()
    };
    format!(
        "{indent}Rectangle {{\n\
         {visible}\
         {indent}    radius: root.radius\n\
         {indent}    color: root.surface\n\
         {indent}    implicitWidth: {text_id}.implicitWidth + root.padding * 2\n\
         {indent}    implicitHeight: root.thickness - 10\n\
         {indent}    Text {{\n\
         {indent}        id: {text_id}\n\
         {indent}        anchors.centerIn: parent\n\
         {indent}        text: {text}\n\
         {indent}        color: root.textColor\n\
         {indent}        font.family: root.fontFamily\n\
         {indent}        font.pixelSize: root.fontSize\n\
         {indent}    }}\n\
         {click}\
         {indent}}}\n"
    )
}

/// Which live-data blocks a rice needs, from its enabled bar items.
struct LiveNeeds {
    clock: bool,
    battery: bool,
    network: bool,
    volume: bool,
    cpu: bool,
    ram: bool,
    weather: Option<scarlix_core::live_data::WeatherConfig>,
}

fn live_needs(rice: &RiceProject) -> LiveNeeds {
    let mut needs = LiveNeeds {
        clock: false,
        battery: false,
        network: false,
        volume: false,
        cpu: false,
        ram: false,
        weather: None,
    };
    for (_, items) in rice.shell.bar.lanes() {
        for item in items.iter().filter(|i| i.enabled) {
            match item.kind.as_str() {
                "clock" | "date" => needs.clock = true,
                "battery" => needs.battery = true,
                "network" => needs.network = true,
                "volume" => needs.volume = true,
                "cpu" => needs.cpu = true,
                "ram" | "memory" => needs.ram = true,
                "weather" => {
                    if needs.weather.is_none() {
                        needs.weather =
                            scarlix_core::live_data::WeatherConfig::from_settings(&item.settings);
                    }
                }
                _ => {}
            }
        }
    }
    needs
}

/// QML imports for the live blocks actually emitted.
fn live_imports(needs: &LiveNeeds) -> String {
    let mut out = String::new();
    if needs.battery {
        out.push_str("import Quickshell.Services.UPower\n");
    }
    if needs.network {
        out.push_str("import Quickshell.Networking\n");
    }
    if needs.volume {
        out.push_str("import Quickshell.Services.Pipewire\n");
    }
    if needs.cpu || needs.ram {
        out.push_str("import Quickshell.Io\n");
    }
    out
}

/// Root-level live data properties/objects. Only the blocks the
/// rice uses are emitted; weather network code exists only with
/// an explicit opt-in configuration (point 12).
fn live_data_qml(needs: &LiveNeeds) -> String {
    let mut out = String::new();
    if needs.clock {
        out.push_str(
            "    property var now: new Date()\n\
             \x20   Timer { interval: 10000; running: true; repeat: true; onTriggered: root.now = new Date() }\n",
        );
    }
    if needs.battery {
        out.push_str(
            "    readonly property bool batteryPresent: UPower.displayDevice !== null && UPower.displayDevice.ready && UPower.displayDevice.isLaptopBattery\n\
             \x20   readonly property string batteryText: root.batteryPresent ? Math.round(UPower.displayDevice.percentage * 100) + \"%\" + (UPower.displayDevice.state === UPowerDeviceState.Charging ? \"+\" : \"\") : \"\"\n",
        );
    }
    if needs.network {
        out.push_str(
            "    readonly property string networkText: {\n\
             \x20       const dev = Networking.devices.values.find(d => d.connected);\n\
             \x20       if (!dev) return \"\";\n\
             \x20       if (dev.networks) {\n\
             \x20           const net = dev.networks.values.find(n => n.connected);\n\
             \x20           if (net) return net.name;\n\
             \x20       }\n\
             \x20       return dev.name;\n\
             \x20   }\n",
        );
    }
    if needs.volume {
        out.push_str(
            "    PwObjectTracker { objects: Pipewire.defaultAudioSink ? [Pipewire.defaultAudioSink] : [] }\n\
             \x20   readonly property string volumeText: Pipewire.defaultAudioSink && Pipewire.defaultAudioSink.audio ? (Pipewire.defaultAudioSink.audio.muted ? \"muted \" : \"\") + Math.round(Pipewire.defaultAudioSink.audio.volume * 100) + \"%\" : \"\"\n",
        );
    }
    if needs.cpu {
        out.push_str(
            "    property string cpuText: \"\"\n\
             \x20   property var cpuPrev: null\n\
             \x20   FileView {\n\
             \x20       id: procStat\n\
             \x20       path: \"/proc/stat\"\n\
             \x20       printErrors: false\n\
             \x20       onLoaded: {\n\
             \x20           const line = text().split(\"\\n\").find(l => l.startsWith(\"cpu \"));\n\
             \x20           if (!line) return;\n\
             \x20           const f = line.trim().split(/\\s+/).slice(1, 9).map(Number);\n\
             \x20           const total = f.reduce((a, b) => a + b, 0);\n\
             \x20           const idle = f[3] + f[4];\n\
             \x20           if (root.cpuPrev && total > root.cpuPrev.total) {\n\
             \x20               const dt = total - root.cpuPrev.total;\n\
             \x20               const di = Math.min(idle - root.cpuPrev.idle, dt);\n\
             \x20               root.cpuText = Math.round((dt - di) * 100 / dt) + \"%\";\n\
             \x20           }\n\
             \x20           root.cpuPrev = { total: total, idle: idle };\n\
             \x20       }\n\
             \x20   }\n",
        );
    }
    if needs.ram {
        out.push_str(
            "    property string ramText: \"\"\n\
             \x20   FileView {\n\
             \x20       id: procMeminfo\n\
             \x20       path: \"/proc/meminfo\"\n\
             \x20       printErrors: false\n\
             \x20       onLoaded: {\n\
             \x20           const total = /^MemTotal:\\s+(\\d+)/m.exec(text());\n\
             \x20           const avail = /^MemAvailable:\\s+(\\d+)/m.exec(text());\n\
             \x20           if (total && avail && Number(total[1]) > 0)\n\
             \x20               root.ramText = Math.round((Number(total[1]) - Number(avail[1])) * 100 / Number(total[1])) + \"%\";\n\
             \x20       }\n\
             \x20   }\n",
        );
    }
    if needs.cpu || needs.ram {
        let reloads = [
            needs.cpu.then_some("procStat.reload();"),
            needs.ram.then_some("procMeminfo.reload();"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
        out.push_str(&format!(
            "    Timer {{ interval: 2000; running: true; repeat: true; onTriggered: {{ {reloads} }} }}\n"
        ));
    }
    if let Some(weather) = &needs.weather {
        let url = weather.open_meteo_url();
        let place = weather
            .location_name
            .as_deref()
            .map(|n| format!("{n}: "))
            .unwrap_or_default();
        out.push_str(&format!(
            "    // Weather is opt-in: the rice explicitly configures Open-Meteo\n\
             \x20   // for {place}latitude {lat:.4}, longitude {lon:.4}. This is the\n\
             \x20   // only network call in this shell; remove the weather widget\n\
             \x20   // or its settings in Studio and re-export to disable it.\n\
             \x20   property string weatherText: \"\"\n\
             \x20   function fetchWeather() {{\n\
             \x20       const xhr = new XMLHttpRequest();\n\
             \x20       xhr.onreadystatechange = function() {{\n\
             \x20           if (xhr.readyState !== XMLHttpRequest.DONE || xhr.status !== 200) return;\n\
             \x20           try {{\n\
             \x20               const cur = JSON.parse(xhr.responseText).current;\n\
             \x20               const labels = {{ 0: \"clear\", 1: \"partly cloudy\", 2: \"partly cloudy\", 3: \"overcast\", 45: \"fog\", 48: \"fog\", 51: \"drizzle\", 53: \"drizzle\", 55: \"drizzle\", 61: \"rain\", 63: \"rain\", 65: \"rain\", 71: \"snow\", 73: \"snow\", 75: \"snow\", 80: \"showers\", 81: \"showers\", 82: \"showers\", 95: \"thunderstorm\", 96: \"thunderstorm\", 99: \"thunderstorm\" }};\n\
             \x20               root.weatherText = Math.round(cur.temperature_2m) + \"°C\" + (labels[cur.weather_code] ? \" \" + labels[cur.weather_code] : \"\");\n\
             \x20           }} catch (e) {{}}\n\
             \x20       }};\n\
             \x20       xhr.open(\"GET\", {url:?});\n\
             \x20       xhr.send();\n\
             \x20   }}\n\
             \x20   Timer {{ interval: 1800000; running: true; repeat: true; triggeredOnStart: true; onTriggered: root.fetchWeather() }}\n",
            lat = weather.latitude,
            lon = weather.longitude,
        ));
    }
    out
}

fn lane_qml(rice: &RiceProject, lane: &str) -> String {
    let items = match lane {
        "start" => &rice.shell.bar.start,
        "center" => &rice.shell.bar.center,
        _ => &rice.shell.bar.end,
    };
    let mut out = String::new();
    for item in items.iter().filter(|i| i.enabled) {
        if item.kind == "spacer" {
            out.push_str("                    Item { Layout.fillWidth: true }\n");
        } else {
            out.push_str(&pill_qml(item, "                    "));
        }
    }
    if out.is_empty() {
        out.push_str("                    Item { width: 1 }\n");
    }
    out
}

/// Render the Studio-owned `shell.qml` for a rice. Deterministic:
/// same rice in, same bytes out.
pub fn render_shell_qml(rice: &RiceProject) -> String {
    let tokens = &rice.theme.tokens;
    let bar = &rice.shell.bar;
    let background = color(tokens, "background", "#10131a");
    let surface = color(tokens, "surface", "#171b24");
    let primary = color(tokens, "primary", "#8ab4ff");
    let text = color(tokens, "text", "#e8ecf4");
    let muted = color(tokens, "textMuted", "#9aa4b5");
    let family = rice
        .apps
        .font_family
        .clone()
        .or_else(|| tokens.typography.as_ref().and_then(|t| t.family.clone()))
        .filter(|f| !f.trim().is_empty())
        .unwrap_or_else(|| "sans-serif".to_string());
    let size = tokens
        .typography
        .as_ref()
        .and_then(|t| t.size_base)
        .unwrap_or(14.0)
        .clamp(8.0, 32.0);
    let anchors = match bar.position {
        BarPosition::Top => "top: true; left: true; right: true",
        BarPosition::Bottom => "bottom: true; left: true; right: true",
        BarPosition::Left => "left: true; top: true; bottom: true",
        BarPosition::Right => "right: true; top: true; bottom: true",
    };
    let vertical = matches!(bar.position, BarPosition::Left | BarPosition::Right);
    let implicit = if vertical {
        format!("implicitWidth: {}", bar.thickness.round() as i64)
    } else {
        format!("implicitHeight: {}", bar.thickness.round() as i64)
    };
    let layout = if vertical {
        "ColumnLayout"
    } else {
        "RowLayout"
    };
    let needs = live_needs(rice);
    format!(
        "// Generated by ScarLiX Studio from a universal rice. Edit the rice, not this file.\n\
         // Studio-owned templates; Quickshell (LGPL-3.0) is an external runtime.\n\
         pragma ComponentBehavior: Bound\n\
         import QtQuick\n\
         import QtQuick.Layouts\n\
         import Quickshell\n\
         import Quickshell.Services.Notifications\n\
         {live_imports}\
         \n\
         ShellRoot {{\n\
         \x20   id: root\n\
         \x20   property bool launcherOpen: false\n\
         \x20   readonly property color background: {background:?}\n\
         \x20   readonly property color surface: {surface:?}\n\
         \x20   readonly property color primary: {primary:?}\n\
         \x20   readonly property color textColor: {text:?}\n\
         \x20   readonly property color mutedColor: {muted:?}\n\
         \x20   readonly property string fontFamily: {family}\n\
         \x20   readonly property int fontSize: {size:.0}\n\
         \x20   readonly property int thickness: {thickness:.0}\n\
         \x20   readonly property int padding: {padding:.0}\n\
         \x20   readonly property int radius: {radius:.0}\n\
         \x20   readonly property int spacing: {spacing:.0}\n\
         {live_data}\
         \n\
         \x20   NotificationServer {{\n\
         \x20       id: notifs\n\
         \x20       keepOnReload: true\n\
         \x20       onNotification: notification => {{ notification.tracked = true; }}\n\
         \x20   }}\n\
         \n\
         \x20   Variants {{\n\
         \x20       model: Quickshell.screens\n\
         \x20       PanelWindow {{\n\
         \x20           required property var modelData\n\
         \x20           screen: modelData\n\
         \x20           visible: {bar_visible}\n\
         \x20           anchors {{ {anchors} }}\n\
         \x20           {implicit}\n\
         \x20           color: root.background\n\
         \x20           {layout} {{\n\
         \x20               anchors.fill: parent\n\
         \x20               anchors.margins: 6\n\
         \x20               spacing: root.spacing\n\
         {start}\
         \x20               Item {{ Layout.fillWidth: true }}\n\
         {center}\
         \x20               Item {{ Layout.fillWidth: true }}\n\
         {end}\
         \x20           }}\n\
         \x20       }}\n\
         \x20   }}\n\
         \n\
         \x20   PanelWindow {{\n\
         \x20       visible: root.launcherOpen\n\
         \x20       anchors {{ top: true }}\n\
         \x20       implicitWidth: 520\n\
         \x20       implicitHeight: 420\n\
         \x20       color: root.surface\n\
         \x20       ColumnLayout {{\n\
         \x20           anchors.fill: parent\n\
         \x20           anchors.margins: 12\n\
         \x20           spacing: 8\n\
         \x20           Text {{\n\
         \x20               text: {launcher_title}\n\
         \x20               color: root.primary\n\
         \x20               font.family: root.fontFamily\n\
         \x20               font.pixelSize: root.fontSize + 4\n\
         \x20           }}\n\
         \x20           ListView {{\n\
         \x20               Layout.fillWidth: true\n\
         \x20               Layout.fillHeight: true\n\
         \x20               clip: true\n\
         \x20               model: DesktopEntries.applications\n\
         \x20               delegate: Rectangle {{\n\
         \x20                   id: appRow\n\
         \x20                   required property var modelData\n\
         \x20                   width: ListView.view.width\n\
         \x20                   height: 36\n\
         \x20                   radius: root.radius\n\
         \x20                   color: \"transparent\"\n\
         \x20                   Text {{\n\
         \x20                       anchors.verticalCenter: parent.verticalCenter\n\
         \x20                       x: 10\n\
         \x20                       text: appRow.modelData.name\n\
         \x20                       color: root.textColor\n\
         \x20                       font.family: root.fontFamily\n\
         \x20                       font.pixelSize: root.fontSize\n\
         \x20                   }}\n\
         \x20                   MouseArea {{\n\
         \x20                       anchors.fill: parent\n\
         \x20                       onClicked: {{\n\
         \x20                           appRow.modelData.execute();\n\
         \x20                           root.launcherOpen = false;\n\
         \x20                       }}\n\
         \x20                   }}\n\
         \x20               }}\n\
         \x20           }}\n\
         \x20       }}\n\
         \x20   }}\n\
         \n\
         \x20   PanelWindow {{\n\
         \x20       anchors {{ top: true; right: true }}\n\
         \x20       implicitWidth: 380\n\
         \x20       implicitHeight: 320\n\
         \x20       color: \"transparent\"\n\
         \x20       Column {{\n\
         \x20           anchors.top: parent.top\n\
         \x20           anchors.right: parent.right\n\
         \x20           anchors.margins: 10\n\
         \x20           spacing: 8\n\
         \x20           Repeater {{\n\
         \x20               model: notifs.trackedNotifications\n\
         \x20               delegate: Rectangle {{\n\
         \x20                   id: notifCard\n\
         \x20                   required property var modelData\n\
         \x20                   width: 360\n\
         \x20                   height: 72\n\
         \x20                   radius: root.radius\n\
         \x20                   color: root.surface\n\
         \x20                   Column {{\n\
         \x20                       anchors.fill: parent\n\
         \x20                       anchors.margins: 10\n\
         \x20                       spacing: 2\n\
         \x20                       Text {{\n\
         \x20                           text: notifCard.modelData.summary\n\
         \x20                           color: root.textColor\n\
         \x20                           font.family: root.fontFamily\n\
         \x20                           font.pixelSize: root.fontSize\n\
         \x20                           elide: Text.ElideRight\n\
         \x20                       }}\n\
         \x20                       Text {{\n\
         \x20                           text: notifCard.modelData.body\n\
         \x20                           color: root.mutedColor\n\
         \x20                           font.family: root.fontFamily\n\
         \x20                           font.pixelSize: root.fontSize - 2\n\
         \x20                           elide: Text.ElideRight\n\
         \x20                       }}\n\
         \x20                   }}\n\
         \x20                   MouseArea {{\n\
         \x20                       anchors.fill: parent\n\
         \x20                       onClicked: notifCard.modelData.dismiss()\n\
         \x20                   }}\n\
         \x20               }}\n\
         \x20           }}\n\
         \x20       }}\n\
         \x20   }}\n\
         }}\n",
        family = qml_string(&family),
        thickness = bar.thickness.clamp(16.0, 80.0),
        padding = bar.padding.clamp(0.0, 40.0),
        radius = bar.radius.clamp(0.0, 40.0),
        spacing = bar.widget_spacing.clamp(0.0, 32.0),
        bar_visible = bar.enabled,
        start = lane_qml(rice, "start"),
        center = lane_qml(rice, "center"),
        end = lane_qml(rice, "end"),
        launcher_title = qml_string(&format!("{} launcher", rice.name)),
        live_imports = live_imports(&needs),
        live_data = live_data_qml(&needs),
    )
}

pub fn render_shell_readme(rice: &RiceProject) -> String {
    format!(
        "# {name} — Studio Quickshell shell\n\n\
         Generated by ScarLiX Studio from a universal rice. Edit the rice and re-export; hand edits to `shell.qml` are replaced on re-export.\n\n\
         ## Run\n\n\
         Quickshell is an external runtime (LGPL-3.0); install it from your distribution first. Then either run this folder directly:\n\n\
         ```sh\nqs -p ./quickshell/scarlix\n```\n\n\
         or copy the folder into your Quickshell config directory and run it by name:\n\n\
         ```sh\ncp -r quickshell/scarlix ~/.config/quickshell/scarlix\nqs -c scarlix\n```\n\n\
         Stop it with Ctrl+C in its terminal, or kill the exact process you started. Studio never starts or stops it for you outside the guarded shell-switching flow.\n\n\
         ## What it does\n\n\
         - Bar from the rice lanes with live data where a verified source exists: clock/date, battery (UPower, hidden without a battery, `+` while charging), network (connected device/SSID via Quickshell Networking), volume (Pipewire default sink), CPU/RAM (`/proc/stat`, `/proc/meminfo`, refreshed every 2 s). The launcher pill toggles the launcher; kinds without a verified source (brightness, temperature, bluetooth, …) stay labels — no system data is faked.\n\
         - Weather is opt-in only: it appears solely when the weather bar item carries an explicit latitude/longitude and the `open-meteo` source in Studio, and then this shell calls `api.open-meteo.com` every 30 minutes for exactly those coordinates (visible in `shell.qml`). Without that configuration the generated shell contains no network code.\n\
         - Launcher listing installed desktop entries; click launches the app.\n\
         - Notification popups via Quickshell's notification server; click dismisses. Only one notification server can own the bus name — if another shell/daemon runs, notifications stay with it.\n\n\
         ## Verification\n\n\
         Templates were lint-verified offline against {runtime} (`qmllint`, exit 0). Live rendering in a session is owner-verified only.\n",
        name = rice.name,
        runtime = LINT_VERIFIED_RUNTIME,
    )
}

pub fn validate_rice_for_quickshell(rice: &RiceProject) -> Result<(), ProjectError> {
    let issues = rice.validate();
    if issues.is_empty() {
        Ok(())
    } else {
        Err(ProjectError::invalid(issues))
    }
}

/// Plan a Quickshell rice export (Studio-owned shell.qml + README +
/// universal model + manifest) into a user-chosen directory.
pub fn plan_quickshell_rice_export(
    manifest: &ProjectManifest,
    rice: &RiceProject,
    dest_dir: &Path,
) -> Result<ExportPlan, ProjectError> {
    let mut issues = manifest.validate();
    if let Err(e) = validate_rice_for_quickshell(rice) {
        issues.extend(e.issues);
    }
    if !issues.is_empty() {
        return Err(ProjectError::invalid(issues));
    }
    if dest_dir.exists() && !dest_dir.is_dir() {
        return Err(ProjectError::new(
            "EXPORT_DEST_INVALID",
            format!("{} exists and is not a directory", dest_dir.display()),
        ));
    }
    let qml_content = render_shell_qml(rice);
    let readme_content = render_shell_readme(rice);
    let rice_content = scarlix_core::rice::canonical_rice_json(rice);
    let provenance = Provenance::studio(ADAPTER_ID, ADAPTER_VERSION, &manifest.project.id);
    let manifest_content = adapter_export_manifest_json_ext(
        manifest,
        ADAPTER_ID,
        ADAPTER_VERSION,
        &[
            (SHELL_QML_PATH, &content_hash(&qml_content)),
            (SHELL_README_PATH, &content_hash(&readme_content)),
            (scarlix_core::rice::RICE_PATH, &content_hash(&rice_content)),
        ],
        Some(serde_json::to_value(&provenance).expect("provenance serializes")),
        None,
    );
    let mut warnings = vec![
        format!(
            "Run manually with Quickshell (external LGPL-3.0 runtime): qs -p <dest>/quickshell/scarlix, or copy the folder to ~/.config/quickshell/scarlix and run qs -c scarlix. Templates are lint-verified against {LINT_VERIFIED_RUNTIME}; live rendering is owner-verified only."
        ),
        "Live bar data: clock/date, battery (UPower), network (Quickshell Networking), volume (Pipewire), CPU/RAM (/proc). Kinds without a verified source stay labels — no system data is faked. Desktop/lock widgets are not rendered by this shell yet; they stay in rice/rice.json.".into(),
        "Only one notification server can own the bus name; if another shell or daemon is running, notifications stay with it.".into(),
    ];
    if let Some(weather) = live_needs(rice).weather {
        warnings.push(format!(
            "Weather widget is configured (opt-in): the generated shell will call Open-Meteo every 30 minutes for latitude {:.4}, longitude {:.4}{}. Remove the widget settings in Studio to disable all network calls.",
            weather.latitude,
            weather.longitude,
            weather
                .location_name
                .as_deref()
                .map(|n| format!(" ({n})"))
                .unwrap_or_default()
        ));
    } else if rice
        .shell
        .bar
        .lanes()
        .iter()
        .flat_map(|(_, items)| items.iter())
        .any(|i| i.enabled && i.kind == "weather")
    {
        warnings.push(
            "Weather widget has no explicit location/source configured, so it renders as a label and the shell makes no network calls. Set latitude, longitude and the open-meteo source on the widget in Studio to opt in.".into(),
        );
    }
    let files = vec![
        plan_file(dest_dir, SHELL_QML_PATH, qml_content, None, &mut warnings)?,
        plan_file(
            dest_dir,
            SHELL_README_PATH,
            readme_content,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            scarlix_core::rice::RICE_PATH,
            rice_content,
            None,
            &mut warnings,
        )?,
        plan_file(
            dest_dir,
            EXPORT_MANIFEST_FILE,
            manifest_content,
            None,
            &mut warnings,
        )?,
    ];
    if files.iter().any(|f| f.action == "replace") {
        warnings.push(
            "existing files at the destination would be replaced; explicit approval is required to apply"
                .into(),
        );
    }
    Ok(ExportPlan {
        adapter_id: ADAPTER_ID.into(),
        adapter_version: ADAPTER_VERSION.into(),
        project_id: manifest.project.id.clone(),
        project_name: manifest.project.name.clone(),
        project_version: manifest.project.version.clone(),
        format_version: manifest.format_version.clone(),
        dest_dir: dest_dir.display().to_string(),
        files,
        warnings,
    })
}

pub fn shell_descriptor() -> ShellDescriptor {
    let unknown = |action: ShellAction| {
        ShellActionBinding::unknown(
            action,
            "Studio shell has no verified IPC action surface yet; launcher toggles from its bar pill",
        )
    };
    ShellDescriptor {
        id: "scarlix-quickshell".into(),
        name: "ScarLiX Shell (Quickshell)".into(),
        adapter_id: ADAPTER_ID.into(),
        runtime: ShellRuntimeKind::QuickshellConfig,
        start_argv: vec!["qs".into(), "-c".into(), "scarlix".into()],
        stop: StopStrategy::SignalExactPid,
        readiness: ReadinessProbe::ProcessAlive,
        actions: ShellAction::all().iter().map(|a| unknown(*a)).collect(),
        compositors: vec!["niri".into(), "hyprland".into(), "sway".into()],
        notes: format!(
            "Studio-owned generated shell (bar with live battery/network/volume/CPU/RAM data, launcher, notifications; weather opt-in only). Lint-verified against {LINT_VERIFIED_RUNTIME}; live session unverified."
        ),
    }
}

fn binary_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
        .unwrap_or(false)
}

impl DesktopAdapter for QuickshellAdapter {
    fn manifest(&self) -> AdapterManifest {
        AdapterManifest {
            manifest_version: "1.0.0".into(),
            id: ADAPTER_ID.into(),
            name: "ScarLiX Quickshell Shell Generator".into(),
            version: ADAPTER_VERSION.into(),
            sdk_compatibility: ">=1.0.0 <2.0.0".into(),
            description: format!(
                "Generates Studio's own Quickshell shell (bar, launcher, notification popups) from a universal rice. Quickshell is an external LGPL-3.0 runtime; templates lint-verified against {LINT_VERIFIED_RUNTIME}, live session unverified."
            ),
            license: "MIT".into(),
            entrypoint: Entrypoint {
                kind: "builtin".into(),
                module: "quickshell".into(),
            },
            capabilities: ManifestCapabilities {
                environment_detection: true,
                theme: FeatureSupport {
                    validate: true,
                    export: true,
                    preview: false,
                },
                widget: FeatureSupport::default(),
                plugin: FeatureSupport::default(),
                installation: InstallationSupport {
                    plan: true,
                    apply: false,
                    uninstall_plan: true,
                },
            },
            targets: vec![TargetRef {
                id: "quickshell".into(),
                version: TargetVersion {
                    minimum: None,
                    maximum: None,
                    // Lint-verified only; no live version claimed.
                    tested: vec![],
                },
            }],
            permissions: vec![
                "desktop.target.detect".into(),
                "filesystem.export.write".into(),
            ],
        }
    }

    fn detect_environment(&self) -> EnvironmentInfo {
        let installed = binary_in_path("qs") || binary_in_path("quickshell");
        EnvironmentInfo {
            adapter_id: ADAPTER_ID.into(),
            target_id: "quickshell".into(),
            installed: Some(installed),
            version: None,
            version_tested: false,
            support_status: if installed { "unknown" } else { "not-installed" }.into(),
            warning: Some(format!(
                "Templates are lint-verified against {LINT_VERIFIED_RUNTIME}; no live session is verified and the installed version was not probed."
            )),
            details: vec![if installed {
                "qs/quickshell binary found in PATH (version not probed)".into()
            } else {
                "qs/quickshell binary not found in PATH".into()
            }],
        }
    }

    fn shell_descriptor(&self) -> Option<ShellDescriptor> {
        Some(shell_descriptor())
    }

    fn capabilities(&self) -> CapabilityReport {
        use CompatibilityStatus::*;
        CapabilityReport {
            adapter_id: ADAPTER_ID.into(),
            capabilities: vec![
                CapabilitySupport::new("theme.colors", Adapted, Some("Tokens render as QML color properties in the generated shell.")),
                CapabilitySupport::new("theme.variant", Partial, Some("One generated shell per export; regenerate for the other variant.")),
                CapabilitySupport::new("theme.typography", Adapted, Some("Family and size render in the generated QML.")),
                CapabilitySupport::new("theme.spacing", Adapted, Some("Spacing/padding/radius render from the bar layout.")),
                CapabilitySupport::new("theme.opacity", Unknown, Some("Bar opacity is not rendered yet (solid background).")),
                CapabilitySupport::new("theme.blur", Unknown, Some("No blur rendering in the generated shell yet.")),
                CapabilitySupport::new("theme.icons", Unsupported, Some("SUDP 1.0 has no icon tokens.")),
                CapabilitySupport::new("widget.static", Partial, Some("Bar pills are generated; desktop widgets are not rendered yet.")),
                CapabilitySupport::new("plugin.lifecycle", Unsupported, Some("No plugin system in the generated shell.")),
                CapabilitySupport::new("rice.bar-layout", Partial, Some("Lanes/position/thickness render; clock/date, battery (UPower), network (Networking), volume (Pipewire) and CPU/RAM (/proc) are live, weather only with explicit opt-in location+source, other pills are labels (no faked data).")),
                CapabilitySupport::new("rice.desktop-widgets", Unsupported, Some("Desktop/lock widgets are not rendered by the generated shell yet.")),
                CapabilitySupport::new("rice.compositor-keybinds", Unsupported, Some("Keybinds belong to the compositor layer.")),
                CapabilitySupport::new("rice.window-rules", Unsupported, Some("Window rules belong to the compositor layer.")),
                CapabilitySupport::new("rice.compositor-layout", Unsupported, Some("Compositor layout belongs to the compositor layer.")),
                CapabilitySupport::new("preview.live", Unsupported, Some("No live preview; run the generated shell manually to see it.")),
                CapabilitySupport::new("install.user-scope", Partial, Some("Export writes to a user-chosen directory; copying into ~/.config/quickshell/ is a documented manual step.")),
            ],
        }
    }

    fn validate_project(&self, input: &ProjectInput<'_>) -> CompatibilityReport {
        let mut findings = vec![CompatibilityFinding::new(
            "quickshell.live.unverified",
            "shell.runtime",
            CompatibilityStatus::Unknown,
            format!(
                "Generated shell is lint-verified against {LINT_VERIFIED_RUNTIME}; live rendering, launcher focus and notifications are owner-verified only."
            ),
        )];
        if input.tokens.is_none() {
            findings.push(CompatibilityFinding::new(
                "quickshell.theme.missing",
                "theme",
                CompatibilityStatus::Unsupported,
                "Project has no theme tokens; there is nothing to generate from.",
            ));
        }
        CompatibilityReport {
            adapter_id: ADAPTER_ID.into(),
            target_id: "quickshell".into(),
            target_version: None,
            findings,
        }
    }

    fn plan_export(
        &self,
        input: &ProjectInput<'_>,
        dest_dir: &Path,
    ) -> Result<ExportPlan, ProjectError> {
        let tokens = input.tokens.ok_or_else(|| {
            ProjectError::new(
                "ADAPTER_NO_THEME",
                "project has no theme tokens to generate a shell from",
            )
        })?;
        let mut rice = scarlix_core::rice::rice_from_template(
            "cozy-top",
            &input.manifest.project.name,
            tokens.clone(),
        )?;
        rice.shell.target = "quickshell".into();
        plan_quickshell_rice_export(input.manifest, &rice, dest_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rice() -> (ProjectManifest, RiceProject) {
        let manifest = ProjectManifest::from_json(
            r#"{"format":"SUDP","formatVersion":"1.0.0","project":{"id":"org.example.my-rice","name":"Cozy","version":"1.0.0","type":"rice"}}"#,
        )
        .unwrap();
        let tokens = ThemeTokens::from_json(include_str!(
            "../../../examples/themes/midnight/theme/tokens.json"
        ))
        .unwrap();
        let mut rice = scarlix_core::rice::rice_from_template("cozy-top", "Cozy", tokens).unwrap();
        rice.shell.target = "quickshell".into();
        (manifest, rice)
    }

    #[test]
    fn shell_qml_has_bar_launcher_notifications_and_escapes_labels() {
        let (_, mut rice) = sample_rice();
        rice.shell.bar.start[0].label = "Launch \"now\" \\o/".into();
        let qml = render_shell_qml(&rice);
        assert!(qml.contains("ShellRoot"));
        assert!(qml.contains("PanelWindow"));
        assert!(qml.contains("DesktopEntries.applications"));
        assert!(qml.contains("NotificationServer"));
        assert!(qml.contains("trackedNotifications"));
        assert!(qml.contains("root.launcherOpen = !root.launcherOpen"));
        assert!(qml.contains("Launch \\\"now\\\" \\\\o/"));
        assert_eq!(qml, render_shell_qml(&rice));
    }

    #[test]
    fn live_pills_bind_to_verified_services_only_when_present() {
        let (_, rice) = sample_rice();
        let qml = render_shell_qml(&rice);
        // cozy-top carries network/volume/battery in the end lane.
        assert!(qml.contains("import Quickshell.Services.UPower"));
        assert!(qml.contains("UPower.displayDevice.percentage"));
        assert!(qml.contains("visible: root.batteryPresent"));
        assert!(qml.contains("import Quickshell.Networking"));
        assert!(qml.contains("Networking.devices.values.find"));
        assert!(qml.contains("import Quickshell.Services.Pipewire"));
        assert!(qml.contains("PwObjectTracker"));
        assert!(qml.contains("root.now"));
        // No weather configured: no network code at all.
        assert!(!qml.contains("XMLHttpRequest"));
        assert!(!qml.contains("open-meteo"));
        // No cpu/ram in this template: no /proc readers either.
        assert!(!qml.contains("/proc/stat"));
    }

    #[test]
    fn cpu_ram_and_weather_opt_in_render_explicitly() {
        let (_, mut rice) = sample_rice();
        let item = |id: &str, kind: &str| scarlix_core::rice::BarItem {
            id: id.into(),
            kind: kind.into(),
            label: kind.into(),
            enabled: true,
            settings: Default::default(),
        };
        rice.shell.bar.end.push(item("cpu", "cpu"));
        rice.shell.bar.end.push(item("ram", "ram"));
        let mut weather = item("weather", "weather");
        rice.shell.bar.end.push(weather.clone());
        // Unconfigured weather: label only, still no network code.
        let qml = render_shell_qml(&rice);
        assert!(qml.contains("/proc/stat"));
        assert!(qml.contains("/proc/meminfo"));
        assert!(!qml.contains("XMLHttpRequest"));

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
        *rice.shell.bar.end.last_mut().unwrap() = weather;
        let qml = render_shell_qml(&rice);
        assert!(qml.contains("XMLHttpRequest"));
        assert!(qml.contains("https://api.open-meteo.com/v1/forecast?latitude=48.1486"));
        assert!(qml.contains("root.weatherText"));
        assert_eq!(qml, render_shell_qml(&rice));
    }

    #[test]
    fn plan_contains_shell_readme_and_warnings() {
        let (manifest, rice) = sample_rice();
        let dest = std::env::temp_dir().join(format!("scarlix-quickshell-{}", std::process::id()));
        let plan = plan_quickshell_rice_export(&manifest, &rice, &dest).unwrap();
        assert!(plan.files.iter().any(|f| f.relative_path == SHELL_QML_PATH));
        assert!(plan
            .files
            .iter()
            .any(|f| f.relative_path == SHELL_README_PATH));
        assert!(plan
            .warnings
            .iter()
            .any(|w| w.contains("owner-verified only")));
    }

    #[test]
    fn contract_checks_pass_and_no_live_version_claimed() {
        let (manifest, rice) = sample_rice();
        let adapter = QuickshellAdapter;
        let input = ProjectInput {
            manifest: &manifest,
            tokens: Some(&rice.theme.tokens),
        };
        let dest = std::env::temp_dir().join(format!(
            "scarlix-quickshell-contract-{}",
            std::process::id()
        ));
        let failures = scarlix_adapter_sdk::contract::run_contract_checks(&adapter, &input, &dest);
        assert!(failures.is_empty(), "{failures:?}");
        assert!(adapter.manifest().targets[0].version.tested.is_empty());
    }
}
