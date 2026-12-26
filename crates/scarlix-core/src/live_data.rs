//! Live system-data parsers for shell widgets (point 12).
//!
//! Pure text parsers over the kernel's own interfaces — `/proc/stat`,
//! `/proc/meminfo`, `/sys/class/power_supply/*`, `/sys/class/net/*` —
//! plus the Open-Meteo current-weather JSON shape. No I/O happens
//! here: callers read the files (Studio preview command, GPUI
//! prototype) or generate equivalent QML for the Quickshell shell.
//! Every parser returns `None` on malformed input instead of
//! guessing; a widget then falls back to its label, never to faked
//! data.
//!
//! Weather is strictly opt-in: [`WeatherConfig`] exists only when a
//! rice widget carries an explicit latitude/longitude and the
//! `open-meteo` source. Nothing in Studio or the generated shell
//! performs a network call without that configuration, and the
//! Studio preview fetches only on an explicit button click.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Aggregate CPU jiffies from the first `cpu` line of `/proc/stat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

pub fn parse_proc_stat_cpu(text: &str) -> Option<CpuTimes> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("cpu") {
            continue;
        }
        let fields: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
        // user nice system idle iowait irq softirq steal [guest guest_nice]
        if fields.len() < 5 {
            return None;
        }
        let total: u64 = fields.iter().take(8).sum();
        let idle = fields[3] + fields[4];
        return Some(CpuTimes { total, idle });
    }
    None
}

/// Busy percentage between two samples, `None` when the counter did
/// not advance (same sample read twice, counter reset).
pub fn cpu_percent(prev: CpuTimes, cur: CpuTimes) -> Option<f64> {
    let total = cur.total.checked_sub(prev.total)?;
    if total == 0 {
        return None;
    }
    let idle = cur.idle.saturating_sub(prev.idle).min(total);
    Some((total - idle) as f64 * 100.0 / total as f64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemInfo {
    pub total_kb: u64,
    pub available_kb: u64,
}

impl MemInfo {
    pub fn used_percent(&self) -> Option<f64> {
        if self.total_kb == 0 {
            return None;
        }
        let used = self.total_kb.saturating_sub(self.available_kb);
        Some(used as f64 * 100.0 / self.total_kb as f64)
    }
}

pub fn parse_meminfo(text: &str) -> Option<MemInfo> {
    let mut total = None;
    let mut available = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total = parts.next().and_then(|v| v.parse().ok()),
            Some("MemAvailable:") => available = parts.next().and_then(|v| v.parse().ok()),
            _ => {}
        }
    }
    Some(MemInfo {
        total_kb: total?,
        available_kb: available?,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BatteryState {
    Charging,
    Discharging,
    Full,
    NotCharging,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryReading {
    pub percent: u8,
    pub state: BatteryState,
}

/// Parse `/sys/class/power_supply/<dev>/capacity` + `status` file
/// contents. `type` file content must be `Battery` — checked by the
/// caller or via [`parse_power_supply`].
pub fn parse_battery(capacity: &str, status: &str) -> Option<BatteryReading> {
    let percent: u8 = capacity.trim().parse().ok()?;
    if percent > 100 {
        return None;
    }
    let state = match status.trim() {
        "Charging" => BatteryState::Charging,
        "Discharging" => BatteryState::Discharging,
        "Full" => BatteryState::Full,
        "Not charging" => BatteryState::NotCharging,
        _ => BatteryState::Unknown,
    };
    Some(BatteryReading { percent, state })
}

pub fn parse_power_supply(dev_type: &str, capacity: &str, status: &str) -> Option<BatteryReading> {
    if dev_type.trim() != "Battery" {
        return None;
    }
    parse_battery(capacity, status)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetInterface {
    pub name: String,
    pub up: bool,
    pub wireless: bool,
}

/// Pick the interface a network widget should describe: first
/// non-loopback interface that is up (wireless preferred when both
/// are up is *not* assumed — wired order from the caller wins, the
/// list is expected sorted). `None` when nothing is up.
pub fn primary_interface(ifaces: &[NetInterface]) -> Option<&NetInterface> {
    ifaces.iter().find(|i| i.up && i.name != "lo")
}

pub fn parse_operstate(text: &str) -> bool {
    text.trim() == "up"
}

/// Explicit, opt-in weather configuration from a widget's settings.
/// The only supported source is Open-Meteo (no API key); the
/// coordinates are the user's explicit choice, never geolocated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherConfig {
    pub latitude: f64,
    pub longitude: f64,
    pub location_name: Option<String>,
    pub source: String,
}

pub const WEATHER_SOURCE_OPEN_METEO: &str = "open-meteo";

impl WeatherConfig {
    pub fn from_settings(settings: &BTreeMap<String, serde_json::Value>) -> Option<Self> {
        let source = settings.get("weatherSource")?.as_str()?;
        if source != WEATHER_SOURCE_OPEN_METEO {
            return None;
        }
        let latitude = settings.get("latitude")?.as_f64()?;
        let longitude = settings.get("longitude")?.as_f64()?;
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return None;
        }
        let location_name = settings
            .get("locationName")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.chars().count() <= 64);
        Some(WeatherConfig {
            latitude,
            longitude,
            location_name,
            source: source.to_string(),
        })
    }

    /// The exact request URL, shown to the user before any fetch.
    pub fn open_meteo_url(&self) -> String {
        format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code",
            self.latitude, self.longitude
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherReading {
    pub temperature_c: f64,
    pub weather_code: i64,
}

pub fn parse_open_meteo_current(json: &str) -> Option<WeatherReading> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let current = value.get("current")?;
    Some(WeatherReading {
        temperature_c: current.get("temperature_2m")?.as_f64()?,
        weather_code: current.get("weather_code")?.as_i64()?,
    })
}

/// WMO weather-code label (Open-Meteo uses WMO codes). Short forms
/// for a bar pill; unknown codes stay honest as `code N` upstream.
pub fn weather_code_label(code: i64, slovak: bool) -> Option<&'static str> {
    Some(match (code, slovak) {
        (0, false) => "clear",
        (0, true) => "jasno",
        (1 | 2, false) => "partly cloudy",
        (1 | 2, true) => "polojasno",
        (3, false) => "overcast",
        (3, true) => "zamračené",
        (45 | 48, false) => "fog",
        (45 | 48, true) => "hmla",
        (51 | 53 | 55 | 56 | 57, false) => "drizzle",
        (51 | 53 | 55 | 56 | 57, true) => "mrholenie",
        (61 | 63 | 65 | 66 | 67, false) => "rain",
        (61 | 63 | 65 | 66 | 67, true) => "dážď",
        (71 | 73 | 75 | 77, false) => "snow",
        (71 | 73 | 75 | 77, true) => "sneh",
        (80 | 81 | 82, false) => "showers",
        (80 | 81 | 82, true) => "prehánky",
        (85 | 86, false) => "snow showers",
        (85 | 86, true) => "snehové prehánky",
        (95 | 96 | 99, false) => "thunderstorm",
        (95 | 96 | 99, true) => "búrka",
        _ => return None,
    })
}

/// Snapshot the Studio preview renders instead of labels. Every
/// field is optional: missing hardware (no battery on a desktop)
/// stays `None`, never a placeholder value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSystemData {
    pub cpu: Option<CpuTimes>,
    pub mem: Option<MemInfo>,
    pub battery: Option<BatteryReading>,
    pub interfaces: Vec<NetInterface>,
}

/// Read the live snapshot from `/proc` + `/sys` (Linux). Read-only,
/// no network, no subprocess. Missing files degrade to `None`.
pub fn read_live_system_data() -> LiveSystemData {
    let cpu = std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|t| parse_proc_stat_cpu(&t));
    let mem = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| parse_meminfo(&t));
    let battery = read_battery(std::path::Path::new("/sys/class/power_supply"));
    let interfaces = read_interfaces(std::path::Path::new("/sys/class/net"));
    LiveSystemData {
        cpu,
        mem,
        battery,
        interfaces,
    }
}

fn read_battery(root: &std::path::Path) -> Option<BatteryReading> {
    let mut names: Vec<_> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.file_name()))
        .collect();
    names.sort();
    for name in names {
        let dir = root.join(&name);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
        if let Some(b) = parse_power_supply(&read("type"), &read("capacity"), &read("status")) {
            return Some(b);
        }
    }
    None
}

fn read_interfaces(root: &std::path::Path) -> Vec<NetInterface> {
    let mut names: Vec<String> = match std::fs::read_dir(root) {
        Ok(entries) => entries
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .collect(),
        Err(_) => return Vec::new(),
    };
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let dir = root.join(&name);
            NetInterface {
                up: std::fs::read_to_string(dir.join("operstate"))
                    .map(|t| parse_operstate(&t))
                    .unwrap_or(false),
                wireless: dir.join("wireless").exists() || dir.join("phy80211").exists(),
                name,
            }
        })
        .collect()
}

/// Fetch current weather from Open-Meteo. Only called from an
/// explicit user action with a [`WeatherConfig`] the user set;
/// blocking ureq like the AI client, bounded timeout, no redirects
/// beyond ureq defaults for a plain GET of a fixed host.
pub fn fetch_open_meteo(config: &WeatherConfig) -> Result<WeatherReading, String> {
    use std::io::Read;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .max_redirects(0)
        .build()
        .into();
    let response = agent
        .get(&config.open_meteo_url())
        .call()
        .map_err(|e| format!("Open-Meteo request failed: {e}"))?;
    let mut buf = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(64 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Open-Meteo response unreadable: {e}"))?;
    let body =
        String::from_utf8(buf).map_err(|_| "Open-Meteo response is not valid UTF-8".to_string())?;
    parse_open_meteo_current(&body).ok_or_else(|| "Open-Meteo response malformed".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_stat_cpu_and_percent() {
        let a =
            parse_proc_stat_cpu("cpu  100 0 100 800 0 0 0 0 0 0\ncpu0 1 2 3 4 5 6 7 8\n").unwrap();
        assert_eq!(
            a,
            CpuTimes {
                total: 1000,
                idle: 800
            }
        );
        let b = parse_proc_stat_cpu("cpu  200 0 200 1600 0 0 0 0\n").unwrap();
        assert_eq!(cpu_percent(a, b), Some(20.0));
        assert_eq!(cpu_percent(a, a), None);
        assert_eq!(parse_proc_stat_cpu("intr 1 2 3\n"), None);
        assert_eq!(parse_proc_stat_cpu("cpu 1 2\n"), None);
    }

    #[test]
    fn meminfo_used_percent() {
        let mem = parse_meminfo(
            "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:   4000000 kB\n",
        )
        .unwrap();
        assert_eq!(mem.used_percent(), Some(75.0));
        assert_eq!(parse_meminfo("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn battery_parsing_and_type_guard() {
        assert_eq!(
            parse_power_supply("Battery\n", "85\n", "Charging\n"),
            Some(BatteryReading {
                percent: 85,
                state: BatteryState::Charging
            })
        );
        assert_eq!(parse_power_supply("Mains\n", "85", "Charging"), None);
        assert_eq!(parse_battery("101", "Full"), None);
        assert_eq!(parse_battery("x", "Full"), None);
        assert_eq!(
            parse_battery("100", "Full").unwrap().state,
            BatteryState::Full
        );
    }

    #[test]
    fn primary_interface_skips_loopback_and_down() {
        let ifaces = vec![
            NetInterface {
                name: "enp46s0".into(),
                up: true,
                wireless: false,
            },
            NetInterface {
                name: "lo".into(),
                up: true,
                wireless: false,
            },
            NetInterface {
                name: "wlan0".into(),
                up: false,
                wireless: true,
            },
        ];
        assert_eq!(primary_interface(&ifaces).unwrap().name, "enp46s0");
        assert_eq!(primary_interface(&ifaces[1..]), None);
        assert!(parse_operstate("up\n"));
        assert!(!parse_operstate("down\n"));
    }

    #[test]
    fn weather_config_requires_explicit_opt_in() {
        assert_eq!(WeatherConfig::from_settings(&BTreeMap::new()), None);
        let mut s = BTreeMap::new();
        s.insert("latitude".into(), serde_json::json!(48.1486));
        s.insert("longitude".into(), serde_json::json!(17.1077));
        // No source named yet: still no network configuration.
        assert_eq!(WeatherConfig::from_settings(&s), None);
        s.insert("weatherSource".into(), serde_json::json!("open-meteo"));
        s.insert("locationName".into(), serde_json::json!("Bratislava"));
        let cfg = WeatherConfig::from_settings(&s).unwrap();
        assert!(cfg
            .open_meteo_url()
            .starts_with("https://api.open-meteo.com/"));
        assert!(cfg.open_meteo_url().contains("latitude=48.1486"));
        s.insert("latitude".into(), serde_json::json!(999.0));
        assert_eq!(WeatherConfig::from_settings(&s), None);
    }

    #[test]
    fn open_meteo_parse_and_labels() {
        let r = parse_open_meteo_current(
            r#"{"current":{"time":"2026-12-26T21:00","temperature_2m":3.4,"weather_code":61}}"#,
        )
        .unwrap();
        assert_eq!(r.temperature_c, 3.4);
        assert_eq!(weather_code_label(r.weather_code, true), Some("dážď"));
        assert_eq!(weather_code_label(0, false), Some("clear"));
        assert_eq!(weather_code_label(42, false), None);
        assert_eq!(parse_open_meteo_current("{}"), None);
        assert_eq!(parse_open_meteo_current("not json"), None);
    }
}
