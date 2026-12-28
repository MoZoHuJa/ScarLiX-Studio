# Dekko adapter verification (Milestone Z1)

Read 2026-12-28 from the official repo
(github.com/Aryan-Techie/phonebox-dekko), `config.example.json` and
`docs/CONFIGURATION.md` on main at commit `34da5f6`, together with the
project documentation surveyed in
`workspace/research_notes/scarlix-studio-modern/phonebox-dekko-kiosk.md`.
Nothing was run or installed; behaviour claims below are from the
projects' own documentation, not from a code audit or live traffic.

Dekko is an add-on deck (curated pages) on top of the separate
PhoneBox runtime (github.com/ersinkoc/phonebox). Both projects are
**MIT**, so documented formats — and, with attribution, code — may be
used in MIT Studio. Assets are a different matter: Dekko does not
ship app icons (it reads them from the PC) and the recommended
third-party icon sources are personal-use only, so no icons or other
assets are taken; Studio uses its own glyphs.

## Version pin

- Dekko works only with **PhoneBox 0.13** and refuses versions it was
  not tested with. A Studio export therefore pins PhoneBox 0.13 and
  the Dekko format verified here; a mismatch is a hard refusal.
- Both projects are very young and change fast (Dekko's repo was
  created 2026-12-23 and had dozens of releases within days). The
  format must be re-verified against a pinned commit before any
  exporter is written, and again before each release that ships one.
- **niri is unverified upstream** ("made, not tried yet"); Linux was
  exercised on Omarchy/Hyprland and separately KDE/GNOME. For hugox
  (niri + Noctalia) nothing is proven until the Z1 live gate.

## Verified config format

From `config.example.json` and `docs/CONFIGURATION.md` at `34da5f6`:

- **Shortcuts layout caps:** `shortcuts.grid` is capped at 12,
  `shortcuts.dock` at 6, and `shortcuts.more` at 4 pages. The editor
  must enforce these caps while editing, not only at export.
- **Shortcut item:** a `name` plus one action kind —
  `app`, `url`, `run`, `path`, `shortcut`, or `keys` — with glyph
  and colour fields for presentation.
- **Theme:** either a named palette or a theme object with
  `background`, `foreground`, `accent`, `red`, `orange`, `yellow`,
  `green`, `cyan`, and `purple`; intermediate shades are derived.
  On Linux a `desktop` theme follows the desktop's colours, which is
  the hook a rice-derived theme would use.
- **Standby:** `standby.onLock`, `standby.whenAway`, and
  `standby.darkAfter` control showing the standby page on lock and
  after inactivity, and darkening it later (night clock).
- **Tablet:** `tablet.beside` selects the page shown beside the main
  one in the two-page tablet layout.
- **Page toggles:** `tasks.enabled`, `meetings.enabled`, and
  `recorder.enabled` switch those pages/features on or off.
- **Music:** `music.lyrics` and `music.openPage` control lyrics and
  opening the Music page.

## Behaviour the export design relies on

From the surveyed documentation (not independently verified):

- `dekko settings` writes `~/.config/dekko/config.json`;
  `dekko install` generates pages/shortcuts into PhoneBox's settings
  and installs a helper; `dekko check` validates the config and
  `--dry-run` previews changes, with backups and rollback built in.
  Studio mirrors this check → demo → dry-run → apply shape.
- Dekko talks to PhoneBox only over `http://127.0.0.1:8765`; other
  addresses are refused by its config. The device sends only a tile
  name/ID and gesture type; a `run` command stays in the config on
  the PC and is mapped by the helper through an allowlist of known
  actions. Exception: `keys` also live in PhoneBox's settings,
  because PhoneBox presses them — no password belongs in them.
- Tokens never go to the phone, and what the panel shows is limited
  to display data (tile names/icons and running state, task/meeting
  titles, track and cover, mic/camera state, agent sessions/limits,
  theme, wallpaper, command result). Outbound traffic is narrow and
  documented (for example lyrics from `lrclib.net` only while open);
  this is the model for Studio's per-page privacy manifest.
- Physical touch of the phone is effectively full control of the
  deck — commands run as the user, hold can kill a process tree,
  recording can start. There is no per-page or per-action PIN.
  Standby content is readable while the PC is locked by design.

## Generation (implemented in code)

Studio generates a Dekko `config.json` from the rice kiosk layer
(core `kiosk.rs`, see `docs/rice/kiosk-deck.md`) under these rules:

- Studio runs no server and opens no LAN listener; the export is a
  local file plus instructions, and Studio installs nothing.
- A `run` command exists only locally and enters the export only
  after explicit per-command confirmation with its literal text
  shown; an unconfirmed payload is excluded from the export and
  reported by action id, never silently included. A shared rice is
  redacted to tile name and action type, and import requires the
  recipient to confirm or replace each command.
- Sensitive pages (tasks, meetings in standby, recorder) are opt-in
  and hidden by default while the PC is locked, even where the
  upstream default would show them.
- Every page ships a privacy manifest: what the device displays,
  what leaves the home network and when, and what is opt-in.

## Unknown / not generated

- Whether the Dekko helper actually works on niri (running-app
  dots, focus, idle/lock detection) — untested upstream and
  unverified by Studio.
- Stability of the PhoneBox settings format across versions, and
  whether a Dekko-config export survives a PhoneBox update past 0.13.
- Exact behaviour of any field not listed above; undocumented
  fields are never guessed or generated.
- No Dekko or PhoneBox version is tested by Studio yet. The Z1 gate
  requires live verification with a real phone on hugox (pairing,
  tap/hold, standby on lock, rice-derived theme, revocation), with
  each function recorded as verified or unverified.

## Slovenské zhrnutie

Formát Dekko configu bol overený 2026-12-28 z `config.example.json`
a `docs/CONFIGURATION.md` na main `34da5f6`: `shortcuts.grid` max 12,
`shortcuts.dock` max 6, `shortcuts.more` max 4 stránky; položka má
`name` a jeden druh akcie `app|url|run|path|shortcut|keys` plus glyph
a farby; téma je objekt `background/foreground/accent/red/orange/
yellow/green/cyan/purple`; `standby.onLock/whenAway/darkAfter`,
`tablet.beside`, `tasks/meetings/recorder.enabled`,
`music.lyrics/openPage`. Dekko aj PhoneBox sú MIT, Dekko funguje len
s PhoneBoxom 0.13 a iné verzie odmietne, niri je upstream neoverené
a nič nebolo spustené ani nainštalované. Studio v Z1 exportuje len
lokálny súbor bez vlastného servera a LAN poslucháča; príkazy sú len
lokálne a do exportu idú len po explicitnom potvrdení, zdieľaný rice
je redigovaný, každá stránka má privacy manifest a gate je live
overenie s reálnym telefónom na hugox.
