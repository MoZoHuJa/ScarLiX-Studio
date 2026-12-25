# Packages, sources, lockfiles and trust (Milestones F + K)

Local package import/export (guide section 14) plus the Milestone K
package-manager layer: git/local sources with `catalog.toml`,
component lockfiles pinning exact commits, trust levels, HMAC
signing, and an install-root doctor with rollback to the pre-Studio
state. No hosted registry exists. Implementation:
`crates/scarlix-core/src/package.rs` (format/export/inspect/install),
`package_source.rs` (sources/catalog/lockfile/component install),
`package_trust.rs` (trust/signing/doctor/rollback); manifest schema
`schemas/package/package-1.0.0.json`; Tauri commands `package_*`,
`source_*`, `component_*`; UI in `src/lib/PackageLibrary.svelte` and
`src/lib/SourceLibrary.svelte`.

## Format

A package is a deterministic `.tar.gz` archive:

```text
scarlix-package.json      package manifest (see schema)
project/project.sudp.json payload, mirroring the project layout
project/theme/tokens.json
project/…                 referenced widgets/plugins/assets
```

Deterministic means: entries sorted, header mtime/uid/gid zero,
fixed mode `0644`, gzip mtime 0, manifest JSON with sorted keys and
no timestamps or absolute paths. Exporting the same project twice
produces byte-for-byte identical archives (tested).

The manifest carries id, name, version, license, author/publisher,
SUDP and SDK compatibility, target compatibility, declared
permissions (from the section 15.3 vocabulary), a SHA-256 checksum +
size for every payload file, and optionally a component lockfile
and a signature (below). Export packs only files the project
manifest references (manifest, theme, widgets, plugins, assets;
directories recursively) and refuses symlinks, a missing license,
and a destination inside the project.

## Sanitized export (Milestone I2)

Export sanitizes every text payload file before checksumming:
personal home paths are shortened to `~/…`, secret/token/
autostart/machine-id data is removed or redacted, and the export
report lists each finding plus the "what is never tracked or
exported" checklist. Files with no findings keep their exact
bytes, so clean exports stay byte-for-byte deterministic. See
`docs/capture/README.md`.

## Inspect

Inspection reads the archive in memory and verifies it fully
without extracting or executing anything:

- absolute paths, `..` traversal, backslashes, symlink/hardlink and
  other non-regular entries are refused (`PACKAGE_ARCHIVE_UNSAFE`);
- entry count and sizes are capped (archive ≤ 64 MiB, file ≤ 16 MiB,
  total ≤ 64 MiB, ≤ 1024 entries);
- payload must match the manifest exactly — same paths, sizes and
  SHA-256 checksums (`PACKAGE_MANIFEST_MISMATCH`,
  `PACKAGE_CHECKSUM_MISMATCH`);
- a missing or invalid manifest is a structured error
  (`PACKAGE_MANIFEST_MISSING`, `PACKAGE_INVALID`);
- the signature status is reported exactly (below); a **failed**
  verification blocks install planning
  (`PACKAGE_SIGNATURE_FAILED`).

## Install and uninstall

Both are plan/apply. The install plan shows publisher, declared
permissions, destination (`<install-root>/<id>/<version>`, a
user directory — no root, no system locations) and per-file
create/replace/unchanged. Apply re-reads and re-verifies the
archive (hash must match the plan) and the destination state;
replacing existing files needs explicit approval
(`PACKAGE_OVERWRITE_NOT_APPROVED`). Files are written atomically,
confined to the install directory (traversal and symlink escapes
refused), and an install record
(`scarlix-install-record.json`) listing exactly the installed files
is written last. Install/uninstall run as transactions with
backup/undo (ADR-006).

Uninstall deletes **only** files in the install record, plus the
record itself, and removes directories only when they become empty.
Files modified since install are flagged in the plan and deleting
them needs separate approval
(`PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED`). Unrecorded files in
the install directory are left untouched and reported.

## Sources and catalogs (K1)

A *source* is a git repository or a local directory carrying a
`catalog.toml` index and one directory per plugin with a
`plugin.toml` manifest — the distribution shape the Noctalia
community ecosystem already uses. Verified `plugin.toml` fields
(`id = "<author>/<plugin>"`, `name`, `version`, `plugin_api`,
optional `author`, `license`, `description`, `tags`,
`dependencies`) come from the upstream manifest documentation; see
`docs/adapters/noctalia-plugin-verification.md`. The catalog reader
is deliberately tolerant about the index shape (`[[plugin]]` /
`[[plugins]]` tables, `[plugins.<id>]` tables, unknown fields
ignored) and merges in each plugin's own `plugin.toml`, which is
authoritative for license and dependencies. Missing fields are
reported as unknown — in particular a missing `license` is **not**
defaulted to MIT, even though upstream documentation defaults it:
a default is not a legal grant.

The built-in **Noctalia Community Plugins** source
(`https://github.com/noctalia-dev/community-plugins`) ships as a
*definition only*. Nothing is fetched, cloned or installed
automatically, ever:

- reading a catalog is offline and read-only over a local directory
  or an already-cloned checkout (`SOURCE_NOT_FETCHED` before that);
- the only network operation is an explicit refresh
  (`source_refresh` with `approveNetwork`), which clones/fetches
  over HTTPS into a user-chosen cache with git credential prompting
  disabled, a timeout, and fast-forward-only updates — a diverged
  checkout is reported, never force-reset;
- git source URLs must be plain HTTPS without embedded credentials,
  so secrets never land in source lists, lockfiles or logs;
  ssh/file/ext transports are refused.

Installing a plugin from a catalog is an explicit plan/apply into
the Studio library (`<install-root>/<author.name>/<version>`). The
plan shows the per-plugin license, declared dependencies (metadata
only upstream; Studio does not install them), exact files, and the
trust warnings below. **Studio never enables a plugin in Noctalia
and never executes plugin code** — enabling is the user's explicit
step in Noctalia. Symlinked payload files are refused; sizes and
file counts are capped; a changed checkout makes the plan stale.

## Lockfiles and channels (K2)

A lockfile (`scarlix.lockfile` 1.0.0) can be built from selected
catalog plugins and embedded in a package manifest at export. Each
component records:

- a namespaced `author.name` id (collisions between authors are
  impossible by construction);
- kind, version, and the per-plugin license as declared;
- source id + location, component path, declared dependencies;
- the **exact source commit** (40/64-char hex; a branch name is
  refused — a lockfile never pins a moving ref).

Channels: `stable` pins commits and only reports updates;
`rolling` follows the source head when the user refreshes, but
every install still records the exact commit that was installed.
Checking a lockfile against a freshly read catalog is offline and
reports `pinned`, `update-available`, `missing-from-catalog` or
`license-changed` per component. Updating is always an explicit
install, never automatic, on either channel.

## Trust levels (K3)

- **native** — trusted as-is. For a Noctalia plugin this means
  unsandboxed Luau code with the user's access once the user
  enables it in Noctalia. Installing code natively requires an
  explicit acknowledgement next to that warning
  (`TRUST_ACKNOWLEDGEMENT_REQUIRED`).
- **sandboxed** — offered only when it is real: data/appearance
  components with no code files. Luau plugin code cannot be
  sandboxed by Studio (Noctalia runs plugins as trusted code), so
  requesting `sandboxed` for code is refused with the limit named
  (`TRUST_SANDBOX_UNAVAILABLE`), never silently downgraded.
- **try-then-promote** — install into a `.try` staging area first,
  inspect, then explicitly promote to the library (promotion of
  code needs the same acknowledgement) or discard. Nothing is
  enabled or executed in either state; discard deletes only
  recorded files.

## Signing: what it does and does not prove (K3)

No Ed25519 crate is part of this workspace's dependency set, so
Studio does not claim public-key signatures. What it implements
itself is **HMAC-SHA256** (RFC 2104 construction over the existing
`sha2` crate, verified against the RFC 4231 test vectors) over the
canonical manifest (sorted keys, signature field removed).

- The shared key is read from a named environment variable
  (default `SCARLIX_PACKAGE_SIGNING_KEY`) at sign/verify time. Only
  the variable *name* travels through the UI; the key is never
  stored in a project, a package or a log, and keys under 16 bytes
  are refused.
- Inspect reports one of `unsigned`, `verified`, `failed`,
  `no-key` or `unsupported-algorithm` (e.g. an `ed25519` signature
  from elsewhere), each with an honest explanation. `failed`
  blocks install.
- An HMAC proves the package was produced by a holder of the
  shared key and is unchanged since. It does **not** prove a
  public publisher identity — anyone with the key can sign.
  Checksums alone prove even less: the archive matches its own
  manifest, not who produced it. Do not install packages from
  sources you do not trust, especially ones declaring permissions.

## Doctor and rollback to the pre-Studio state (K3)

The install-root doctor (`package_doctor`) is read-only: it finds
every Studio install record under the root (packages and
components), reports per-file `ok` / `missing` / `modified`, and
lists unmanaged directories it will never touch.

Pre-Studio rollback is plan/apply over the same records: it deletes
exactly the recorded files (modified ones only with explicit
approval), each component as a transaction with backup so the
removal itself is undoable, and leaves unmanaged files and backups
in place. Version-addressed installs (`<id>/<version>`) can still
coexist; nothing switches between them automatically.

## Not yet verified

Live refresh of the community source over the network, enabling an
installed plugin in a real Noctalia session, and the new GUI
sections await owner verification. Tests cover the offline paths
(fixture source, catalog, lockfile, trust flow, signing, doctor,
rollback) with no network access.
