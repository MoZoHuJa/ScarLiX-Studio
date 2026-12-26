//! ScarLiX GPUI shell prototype (point 8).
//!
//! A standalone native-Rust bar/widget demo on GPUI 0.3.0, deliberately
//! outside the Studio workspace build: Studio's GUI stays Tauri + Svelte.
//! On Wayland it opens a `zwlr_layer_shell_v1` top bar (GPUI 0.3 exposes
//! `WindowKind::LayerShell`); `--window` forces a normal window, which is
//! also the fallback where layer-shell is unavailable.
//!
//! The bar shows workspace indicators (local state, click to switch),
//! a live clock, live CPU/RAM/network/battery chips read from
//! `/proc` + `/sys` (point 12; missing hardware shows nothing, never
//! a faked value), and demo buttons, themed from the Studio Midnight
//! tokens. It does not talk to niri yet, makes no network calls and
//! never touches the live desktop config.

use std::time::{Duration, Instant};

use chrono::Timelike;
use gpui::{
    div, layer_shell::*, point, prelude::*, px, rgb, rgba, size, App, Bounds, Context, FontWeight,
    Size, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions,
};
use gpui_platform::application;
use scarlix_gpui_shell_prototype::live::{cpu_percent, read_live, CpuTimes, LiveSnapshot};
use scarlix_gpui_shell_prototype::{format_clock, Tokens, Workspaces};

struct Bar {
    tokens: Tokens,
    workspaces: Workspaces,
    clicks: usize,
    accent_on: bool,
    live: LiveSnapshot,
    prev_cpu: Option<CpuTimes>,
    ticks: u64,
}

impl Bar {
    fn new(cx: &mut Context<Self>) -> Self {
        // Tick once a second so the clock stays live.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let updated = this.update(cx, |bar, cx| {
                bar.ticks += 1;
                // Refresh live chips about every 2 s (4 x 500 ms).
                if bar.ticks % 4 == 0 {
                    bar.prev_cpu = bar.live.cpu;
                    bar.live = read_live();
                }
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        })
        .detach();
        Self {
            tokens: Tokens::midnight(),
            workspaces: Workspaces::new(5),
            clicks: 0,
            accent_on: false,
            live: read_live(),
            prev_cpu: None,
            ticks: 0,
        }
    }
}

impl Render for Bar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.tokens;
        let now = chrono::Local::now();
        let clock = format_clock(
            u64::from(now.hour()) * 3600 + u64::from(now.minute()) * 60 + u64::from(now.second()),
        );
        let accent = if self.accent_on { t.accent } else { t.primary };

        let mut workspaces = div().flex().items_center().gap_2();
        for i in 0..self.workspaces.count {
            let active = i == self.workspaces.active;
            workspaces = workspaces.child(
                div()
                    .id(("workspace", i))
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .rounded(px(t.radius_medium))
                    .bg(rgb(if active { accent } else { t.surface_elevated }))
                    .text_color(rgb(if active { t.background } else { t.text_muted }))
                    .font_weight(FontWeight::BOLD)
                    .child(format!("{}", i + 1))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.workspaces.select(i) {
                            cx.notify();
                        }
                    })),
            );
        }

        let mut live_chips = div().flex().items_center().gap_2();
        let chip = |text: String| {
            div()
                .px_3()
                .py_1()
                .rounded(px(t.radius_medium))
                .bg(rgb(t.surface_elevated))
                .text_color(rgb(t.text_muted))
                .child(text)
        };
        if let (Some(prev), Some(cur)) = (self.prev_cpu, self.live.cpu) {
            if let Some(pct) = cpu_percent(prev, cur) {
                live_chips = live_chips.child(chip(format!("CPU {:.0}%", pct)));
            }
        }
        if let Some(pct) = self.live.mem_used_percent {
            live_chips = live_chips.child(chip(format!("RAM {:.0}%", pct)));
        }
        if let Some(name) = &self.live.network {
            live_chips = live_chips.child(chip(name.clone()));
        }
        if let Some(battery) = &self.live.battery {
            live_chips = live_chips.child(chip(format!(
                "{}%{}",
                battery.percent,
                if battery.charging { "+" } else { "" }
            )));
        }

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .bg(rgba(t.rgba(t.surface)))
            .border_b_1()
            .border_color(rgb(t.border))
            .text_color(rgb(t.text))
            .child(workspaces)
            .child(live_chips)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_color(rgb(t.secondary))
                            .font_weight(FontWeight::BOLD)
                            .child("ScarLiX shell prototype"),
                    )
                    .child(div().text_color(rgb(t.text_muted)).child(clock)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("accent-toggle")
                            .cursor_pointer()
                            .px_3()
                            .py_1()
                            .rounded(px(t.radius_medium))
                            .bg(rgb(t.surface_elevated))
                            .hover(|s| s.bg(rgb(t.border)))
                            .child(if self.accent_on {
                                "Accent: gold"
                            } else {
                                "Accent: violet"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.accent_on = !this.accent_on;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("counter")
                            .cursor_pointer()
                            .px_3()
                            .py_1()
                            .rounded(px(t.radius_medium))
                            .bg(rgb(accent))
                            .text_color(rgb(t.background))
                            .font_weight(FontWeight::BOLD)
                            .hover(|s| s.opacity(0.85))
                            .child(format!("Clicks: {}", self.clicks))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clicks += 1;
                                this.workspaces.next();
                                cx.notify();
                            })),
                    ),
            )
    }
}

fn print_help() {
    println!(
        "scarlix-gpui-shell-prototype 0.1.0 (GPUI 0.3.0)\n\
         Usage: scarlix-gpui-shell-prototype [--window] [--self-test] [--help] [--version]\n\
         Default: Wayland layer-shell top bar. --window: normal window.\n\
         --self-test: headless logic check and timing, no window."
    );
}

fn self_test() -> i32 {
    let start = Instant::now();
    let t = Tokens::midnight();
    let mut ws = Workspaces::new(5);
    let live = read_live();
    let ok = Tokens::parse_hex("#9B87FF") == Some(t.primary)
        && format_clock(86_461) == "00:01:01"
        && ws.select(4)
        && !ws.select(5)
        && scarlix_gpui_shell_prototype::live::parse_mem_used_percent(
            "MemTotal: 16000 kB\nMemAvailable: 4000 kB\n",
        ) == Some(75.0);
    println!(
        "live: cpu={:?} ram={:?} network={:?} battery={:?}",
        live.cpu.is_some(),
        live.mem_used_percent.map(|p| format!("{p:.0}%")),
        live.network,
        live.battery
    );
    println!(
        "self-test {} in {:?}; tokens bg=#{:06x} primary=#{:06x} accent=#{:06x}",
        if ok { "OK" } else { "FAILED" },
        start.elapsed(),
        t.background,
        t.primary,
        t.accent
    );
    i32::from(!ok)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print_help();
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("scarlix-gpui-shell-prototype 0.1.0");
        return;
    }
    if args.iter().any(|a| a == "--self-test") {
        std::process::exit(self_test());
    }
    let windowed = args.iter().any(|a| a == "--window");

    application().run(move |cx: &mut App| {
        let options = if windowed {
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(64.)),
                    cx,
                ))),
                app_id: Some("org.scarlix.gpui-shell-prototype".to_string()),
                ..Default::default()
            }
        } else {
            WindowOptions {
                titlebar: None,
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: Size::new(px(1600.), px(48.)),
                })),
                app_id: Some("org.scarlix.gpui-shell-prototype".to_string()),
                window_background: WindowBackgroundAppearance::Transparent,
                kind: WindowKind::LayerShell(LayerShellOptions {
                    namespace: "scarlix-gpui-shell".to_string(),
                    layer: Layer::Top,
                    anchor: Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
                    exclusive_zone: Some(px(48.)),
                    keyboard_interactivity: KeyboardInteractivity::OnDemand,
                    ..Default::default()
                }),
                ..Default::default()
            }
        };
        cx.open_window(options, |_, cx| cx.new(Bar::new))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
}
