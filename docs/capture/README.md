# Capture, sanitized export and local catalog (Milestone I)

Implementation: `crates/scarlix-core/src/capture.rs`,
`sanitize.rs`, `catalog.rs`;
`crates/scarlix-adapter-noctalia/src/capture.rs`; Tauri commands
`capture_noctalia_live`, `capture_diff`, `capture_snapshot`,
`capture_import_validate`, `export_checklist`, `sanitize_preview`,
`catalog_scan`; UI in `src/lib/CaptureStudio.svelte` and
`src/lib/Catalog.svelte`.

## I1 Capture / diff — "theme from my desktop"

Capture is read-only and reads **only verified sources** (Noctalia
5.8.0, evidence in `docs/adapters/noctalia-verification.md`):

- the config directory — `NOCTALIA_CONFIG_HOME`, else
  `$XDG_CONFIG_HOME/noctalia`, else `~/.config/noctalia`;
- the documented `[theme]` keys (`source`, `custom_palette`,
  `mode`) in `*.toml` there;
- a custom palette file `palettes/<name>.json`, format
  `version: 2`, whose 15 roles map back to SUDP tokens (the exact
  inverse of the export mapping; `background` is read from
  `on_primary` and `success`/`warning` from terminal
  green/yellow, both labelled adapted).

Everything else is **unknown, never guessed**: built-in, community
and wallpaper palettes have no verified on-disk color source, so
capture returns no colors and says why. Legacy palette format 1
and newer-than-2 formats are refused (`CAPTURE_UNKNOWN_FORMAT`).
Roles with no SUDP token (`hover`, `on_*`, …) are listed as
unmapped instead of being forced into a token.

The diff against the open profile reports per token
`same / changed / only-profile / only-captured`; a manual change
on the desktop is a proposal, not drift. Building tokens from a
partial capture needs a fallback profile for the missing tokens —
without one it fails naming them; colors are never invented.

Snapshot writes a new SUDP project (refusing a non-empty
directory) with capture provenance in `extensions.capture`
(source, label, variant, unmapped roles, fallback-filled tokens —
no paths, no timestamps). The license is left unset: the user
decides before packaging.

Import validation is **appearance only**: `command`, `exec`,
`script`, `autostart` (and friends) keys at any depth, plus
secret keys, are rejected before anything is read from a
document. The same gate runs inside palette capture and catalog
package preview.

## I2 Sanitized export

Every package export sanitizes its text payload before checksums
are computed (`sanitize.rs`, deterministic, tested):

- personal home paths (`/home/<user>/…`, `/Users/<user>/…`,
  `C:\Users\<user>\…`) are shortened to `~/…`;
- secret-bearing keys (API keys, tokens, passwords, credentials,
  authorization, cookies, session ids) are dropped;
- token-looking values (provider prefixes, `Bearer …`,
  `token=…` parameters, JWTs) are replaced with `[redacted]`;
- autostart/command keys are dropped — exported themes are
  appearance only;
- machine identifiers (machine/host ids, MAC addresses, serial
  numbers) are dropped, e-mail addresses in free text redacted.

Author names the user set on purpose, colors and SHA-256
checksums are untouched; a file with no findings keeps its exact
original bytes. Binary payloads (images) pass through unscanned —
stated honestly rather than pretended. The export report lists
every finding and the checklist below; the Package Library and
Capture sections show both in the UI.

### What is never tracked or exported

- **Personal paths** — shortened to `~/…`; the account name never
  leaves the machine.
- **Keys, tokens, passwords** — removed, never exported.
- **Autostart & commands** — dropped; appearance only.
- **Machine identifiers** — removed.
- **E-mail addresses in free text** — redacted; the author name
  you set stays.
- **History & timestamps** — no capture timestamps, recent-file
  lists or usage history in an export.

## I3 Local catalog — try vs install

Catalog data comes **only from local sources** the user names:
SUDP project directories, a library directory (one level of
projects/packages), `.tar.gz` packages, plus the bundled Midnight
sample. Nothing is downloaded and no foreign theme or plugin is
fetched automatically.

Each card carries author, version, license, declared dependencies
(adapter targets), declared permissions, `isDark` (from the
background luminance; `unknown` when no tokens are readable), the
dominant color (the theme's primary) and its hue family, a large
palette preview and a split current-vs-card comparison. Filters:
search text, dominant-color family, dark/light.

**Try** restyles Studio itself from the entry's tokens and writes
nothing; **Revert** restores the exact previous draft, **Keep**
leaves the tokens as an unsaved draft. **Install** exists only
for package entries and is the existing plan/apply package flow
(ADR-004/006, undo/doctor included) — trying never installs.

### Trust model

- `own` — a project directory on this machine or the bundled
  sample. Still appearance data, never executed.
- `local-unverified` — a package file from disk. Checksums are
  verified on inspect; **signatures are not verified by this
  version**, so the author is whoever the manifest claims.
- `unknown-author` — no author metadata to judge by.

Warnings name what is missing (no author, no license, unverified
signature, unreadable tokens) instead of a trust score. A future
remote source must pass this same model before any download
exists; per-plugin licenses of any community catalog remain the
responsibility of that future step, not an assumption here.

## Not verified yet

Live capture in the owner's niri/Noctalia session (the code is
tested against fixture config directories and the golden palette),
the redesigned Capture/Catalog GUI in a real session, and any
remote catalog source (none exists).
