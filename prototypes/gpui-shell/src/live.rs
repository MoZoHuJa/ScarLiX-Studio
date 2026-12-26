//! Live system-data parsers for the GPUI bar (point 12).
//!
//! These mirror `scarlix-core::live_data` (same `/proc/stat`,
//! `/proc/meminfo`, `/sys/class/power_supply`, `/sys/class/net`
//! rules and the same "unknown stays `None`, never faked" policy).
//! They are duplicated instead of shared because this prototype is
//! deliberately outside the Studio workspace and `scarlix-core`
//! would pull its HTTP/archive/image dependencies into the
//! standalone GPUI build; the parsers are ~100 lines and both
//! copies carry the same fixture tests. Weather is not read here:
//! it stays opt-in in Studio/the generated Quickshell shell, and
//! this prototype makes no network calls.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        if fields.len() < 5 {
            return None;
        }
        return Some(CpuTimes {
            total: fields.iter().take(8).sum(),
            idle: fields[3] + fields[4],
        });
    }
    None
}

pub fn cpu_percent(prev: CpuTimes, cur: CpuTimes) -> Option<f64> {
    let total = cur.total.checked_sub(prev.total)?;
    if total == 0 {
        return None;
    }
    let idle = cur.idle.saturating_sub(prev.idle).min(total);
    Some((total - idle) as f64 * 100.0 / total as f64)
}

pub fn parse_mem_used_percent(text: &str) -> Option<f64> {
    let mut total = None;
    let mut available = None;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total = parts.next().and_then(|v| v.parse::<u64>().ok()),
            Some("MemAvailable:") => available = parts.next().and_then(|v| v.parse::<u64>().ok()),
            _ => {}
        }
    }
    let (total, available) = (total?, available?);
    if total == 0 {
        return None;
    }
    Some(total.saturating_sub(available) as f64 * 100.0 / total as f64)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

pub fn parse_power_supply(dev_type: &str, capacity: &str, status: &str) -> Option<Battery> {
    if dev_type.trim() != "Battery" {
        return None;
    }
    let percent: u8 = capacity.trim().parse().ok()?;
    if percent > 100 {
        return None;
    }
    Some(Battery {
        percent,
        charging: status.trim() == "Charging",
    })
}

/// Snapshot read from `/proc` + `/sys`; missing hardware is `None`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveSnapshot {
    pub cpu: Option<CpuTimes>,
    pub mem_used_percent: Option<f64>,
    pub battery: Option<Battery>,
    pub network: Option<String>,
}

pub fn read_live() -> LiveSnapshot {
    let cpu = std::fs::read_to_string("/proc/stat")
        .ok()
        .and_then(|t| parse_proc_stat_cpu(&t));
    let mem_used_percent = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| parse_mem_used_percent(&t));
    let battery = read_battery();
    let network = read_network();
    LiveSnapshot {
        cpu,
        mem_used_percent,
        battery,
        network,
    }
}

fn read_battery() -> Option<Battery> {
    let root = std::path::Path::new("/sys/class/power_supply");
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

fn read_network() -> Option<String> {
    let root = std::path::Path::new("/sys/class/net");
    let mut names: Vec<String> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names.into_iter().find(|name| {
        name != "lo"
            && std::fs::read_to_string(root.join(name).join("operstate"))
                .map(|t| t.trim() == "up")
                .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsers_match_core_fixtures() {
        let a = parse_proc_stat_cpu("cpu  100 0 100 800 0 0 0 0 0 0\n").unwrap();
        let b = parse_proc_stat_cpu("cpu  200 0 200 1600 0 0 0 0\n").unwrap();
        assert_eq!(cpu_percent(a, b), Some(20.0));
        assert_eq!(cpu_percent(a, a), None);
        assert_eq!(parse_proc_stat_cpu("intr 1\n"), None);
        assert_eq!(
            parse_mem_used_percent("MemTotal: 16000 kB\nMemAvailable: 4000 kB\n"),
            Some(75.0)
        );
        assert_eq!(
            parse_power_supply("Battery\n", "85\n", "Charging\n"),
            Some(Battery {
                percent: 85,
                charging: true
            })
        );
        assert_eq!(parse_power_supply("Mains\n", "85", "Charging"), None);
    }
}
