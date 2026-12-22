# Packages (Milestone F)

Local package import/export (guide section 14). No hosted registry
exists yet. Implementation: `crates/scarlix-core/src/package.rs`,
manifest schema `schemas/package/package-1.0.0.json`, Tauri commands
`package_export`, `package_inspect`, `package_install_plan/apply`,
`package_uninstall_plan/apply`, UI in `src/lib/PackageLibrary.svelte`.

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
permissions (from the section 15.3 vocabulary), and a SHA-256
checksum + size for every payload file. Export packs only files the
project manifest references (manifest, theme, widgets, plugins,
assets; directories recursively) and refuses symlinks, a missing
license, and a destination inside the project.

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
  (`PACKAGE_MANIFEST_MISSING`, `PACKAGE_INVALID`).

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
is written last.

Uninstall deletes **only** files in the install record, plus the
record itself, and removes directories only when they become empty.
Files modified since install are flagged in the plan and deleting
them needs separate approval
(`PACKAGE_UNINSTALL_MODIFIED_NOT_APPROVED`). Unrecorded files in
the install directory are left untouched and reported.

## Rollback

There is no version manager yet. Rollback today is manual and
honest: keep the previous package archive, uninstall the current
version, install the previous one. Because installs are
version-addressed (`<id>/<version>`), two versions can coexist
under the same root; nothing switches between them automatically.

## Signatures: what they do not mean yet

The manifest schema has optional `signature` metadata
(algorithm/signer/value) for forward compatibility. **This version
does not verify signatures.** Inspect reports their presence with a
warning to treat the publisher as unverified. Checksums prove the
archive matches its own manifest, not who produced it. Do not
install packages from sources you do not trust, especially ones
declaring permissions.
