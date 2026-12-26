# Live bar widget data (point 12)

Bar widgets show real values instead of labels wherever a verified
data source exists. The rule everywhere: unknown or missing
hardware falls back to the widget label (battery hides entirely),
never to a made-up number.

## Sources per kind

| Kind | Generated Quickshell shell | Studio preview | GPUI prototype |
|---|---|---|---|
| clock / date | `root.now` + 10 s Timer | local time | local time |
| battery | `Quickshell.Services.UPower` `UPower.displayDevice` (`ready`, `isLaptopBattery`, `percentage` 0..1, `state`); pill hidden without a battery, `+` while charging | `/sys/class/power_supply/*/capacity` + `status` (type `Battery`) | same `/sys` files |
| network | `Quickshell.Networking` `Networking.devices.values`, connected `NetworkDevice`, Wi-Fi SSID from `WifiDevice.networks` | first up non-loopback `/sys/class/net/*` (`operstate`) | same `/sys` files |
| volume | `Quickshell.Services.Pipewire` `Pipewire.defaultAudioSink.audio.volume`/`muted` with the required `PwObjectTracker` | label (no Pipewire read in Studio) | label |
| cpu | `Quickshell.Io.FileView` over `/proc/stat`, 2 s Timer reload, delta of aggregate jiffies | backend `/proc/stat` counters, delta in the frontend | same parser |
| ram / memory | `FileView` over `/proc/meminfo` (`MemTotal`/`MemAvailable`) | backend `/proc/meminfo` | same parser |
| weather | opt-in only, see below | opt-in, fetch on click only | not read, no network |
| brightness, temp, bluetooth, … | label (no verified source yet) | label | label |

Imports and data code are emitted only for kinds present in the
rice: a bar without a battery widget contains no UPower import,
and without CPU/RAM widgets no `/proc` readers.

API evidence: the installed `noctalia-qs 0.0.12` QML type info on
hugox (`/usr/lib/qt6/qml/Quickshell/.../*.qmltypes`, checked
2026-12-26) plus Quickshell service documentation/examples for
`FileView.onLoaded`/`reload()` and the `PwObjectTracker`
requirement. The generated `shell.qml` is lint-checked offline
with `qmllint`; live rendering in a session remains
owner-verified. See `docs/adapters/quickshell-verification.md`.

## Weather is strictly opt-in

There is no Quickshell weather service and Studio never guesses a
location. A weather bar item carries explicit settings in the
rice (`settings` on the bar item, edited in Rice Studio → Bar):

```json
{
  "weatherSource": "open-meteo",
  "latitude": 48.1486,
  "longitude": 17.1077,
  "locationName": "Bratislava"
}
```

- Without a complete, valid configuration the widget renders as
  its label and the generated shell contains **no network code
  at all** (no `XMLHttpRequest`, no URL). Core validation rejects
  coordinates without a named source and out-of-range values.
- With the configuration, the generated shell contains a visible
  `XMLHttpRequest` to
  `https://api.open-meteo.com/v1/forecast?latitude=…&longitude=…&current=temperature_2m,weather_code`,
  refreshed every 30 minutes, with a comment naming the place and
  coordinates. The export plan warns about it before apply.
- Studio itself fetches only when the user clicks "Fetch weather
  now (Open-Meteo)" in the preview; there is no background or
  silent fetching. Open-Meteo needs no API key; the coordinates
  are the only data sent.
- Toggling weather on in Studio pre-fills Bratislava coordinates
  as a visible, editable example — check them before exporting or
  fetching. Toggling off clears the settings.

## Code map

- `crates/scarlix-core/src/live_data.rs` — pure parsers
  (`/proc/stat`, `/proc/meminfo`, power_supply, operstate,
  Open-Meteo JSON, WMO labels), `WeatherConfig`, the read-only
  `/proc`+`/sys` snapshot and the explicit-click fetch.
- `crates/scarlix-adapter-quickshell` — conditional QML live
  blocks per kind.
- `src-tauri` commands `live_system_data` / `fetch_weather`;
  Rice Studio plate polls every 2 s and shows live chip values.
- `prototypes/gpui-shell/src/live.rs` — mirrored parsers (the
  prototype stays outside the workspace; `scarlix-core` would
  pull HTTP/archive/image deps into its standalone build).
