# Widget SDK contracts and service catalog (Milestone W)

A widget **contract** declares capabilities and permissions above the
existing declarative descriptor (`widget.rs`) and the WASM sandbox
(`wasm_sandbox.rs`). The host enforces exactly the declaration. A bad
contract is a hard rejection with every issue listed — there is no
"run anyway" path. Schema: `schemas/widget-sdk/contract-1.0.0.json`;
authoritative validator: `crates/scarlix-core/src/widget_sdk.rs`.

## Capabilities

| Capability | Permission | Sandbox imports | Backend-only |
|---|---|---|---|
| `render.declarative` | — | — | no |
| `layout.wasm-pure` | — | `scarlix.log` | no |
| `data.system-metrics` | `system.metrics.read` | `scarlix.log`, `scarlix.metrics_cpu_permille` | no |
| `data.weather` | `network.http` | — | yes |
| `data.docker-containers` | `docker.containers.read` | — | yes |
| `service.backend-fetch` | `network.http` | — | yes |
| `settings.read` | `filesystem.project.read` | — | no |

Least privilege is exact: every declared permission must be justified
by a capability, and every capability's permission must be declared.
Data providers must be allowlisted and carry their capability +
permission. Unknown capabilities/permissions/providers, duplicates,
and unknown JSON fields (so an `apiKey` value cannot be smuggled in)
are all rejected.

## Lifecycle: runs only while in use

`activation` is `on-visible` or `on-demand`; `always` is rejected and
`suspendWhenHidden` must be `true`. The runtime state machine
(`WidgetLifecycle`, mirrored in `widgetSdkLogic.js`) is
dormant → active → suspended → dormant: refresh is decided only while
visible **and** in use, hidden widgets suspend immediately and drop
state after `idleTimeoutMs`. Even an invalid always-on policy that
somehow reaches the runtime is refused there too.

## Layout as a pure WASM function

`layout.mode: "wasm-pure"` modules export
`scarlix_layout(width, height, componentCount) -> i32` packed as
`columns | rows<<8 | gapPx<<16`. They may import nothing but
`scarlix.log` — any data/filesystem/network import is denied. The
host runs under the sandbox fuel/memory limits (layout fuel cap
5,000,000), calls the function twice with identical input and rejects
non-deterministic or out-of-range results instead of rendering them.
`REFERENCE_LAYOUT_WAT` is the built-in reference module; the host
`reference_layout` and the JS mirror must agree with it (tested).

## Service catalog (weather, system, Docker first)

| Widget | Transport | Credential | Status |
|---|---|---|---|
| Weather | HTTPS `api.open-meteo.com` | none | needs explicit coordinates |
| System | local `/proc` + `/sys` | none | ready |
| Docker | local unix socket, read-only GET | none | needs Docker socket |

Service data flows through the **local backend only**
(`service.backend: "local"`; `"frontend"` is rejected). The frontend
receives values and missing-provider lists, never a key, socket or
direct network handle. Docker is read via
`/var/run/docker.sock` (`GET /containers/json?all=1`, bounded
response, no TCP); the socket path is chosen by the backend, never by
the contract.

API-key services (example:
`examples/widgets/weather-service/contract.json`) declare
`credential: "api-key"` plus a `credentialRef` **name**. The key lives
in the OS credential store (same store as AI keys) and is used solely
by the backend; the fetch plan reports reference + presence and
`keySentToFrontend: false`. Endpoint hosts must be bare public
hostnames over HTTPS — no scheme/port/path, IP literal or `localhost`.

## GUI

The **Widget SDK** section shows the catalog, the selected contract
JSON with hard validation, capability/permission chips, a layout
playground (reference layout + backend WASM run), a lifecycle
simulator, backend service-data fetch (weather coordinates are
explicit inputs, never geolocated) and credential-reference status.

## Not yet verified

Live GUI in a session, a real Docker daemon socket, a real API-key
weather fetch (only the plan/presence path and the keyless Open-Meteo
path exist), and any compositor-driven visibility signal feeding the
lifecycle machine (the GUI simulator injects visibility manually).
