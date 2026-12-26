# Registry / marketplace (point 9)

A registry is a static index plus the artifact files it points
at — no hosted ScarLiX service exists or is required. The user
adds registry **sources** in the Registry section; a source is a
local directory / index file (offline: a fixture, a synced
folder, a USB stick) or an HTTPS index URL. Plain HTTP is
accepted only for loopback hosts (local test servers) and is
labelled as such. Nothing is fetched automatically: fetching a
remote index and downloading an artifact each need explicit
network approval, redirects are never followed, and URLs with
embedded credentials are refused.

Implementation: `crates/scarlix-core/src/registry.rs`; index
schema `schemas/registry/index-1.0.0.json`; Tauri commands
`registry_*`; UI in `src/lib/Registry.svelte` (EN/SK).

## Index format (`scarlix.registry` 1.0.0)

```json
{
  "format": "scarlix.registry",
  "version": "1.0.0",
  "name": "Example Registry",
  "entries": [
    {
      "id": "org.example.midnight-theme",
      "kind": "preset",
      "name": "Midnight",
      "version": "1.0.0",
      "channel": "stable",
      "license": "MIT",
      "author": "Example Author",
      "trust": "sandboxed",
      "artifact": {
        "url": "artifacts/midnight-1.0.0.tar.gz",
        "sha256": "<64 hex chars>",
        "size": 12345
      },
      "signature": { "algorithm": "hmac-sha256", "signer": "…", "value": "…" }
    }
  ],
  "signature": { "algorithm": "hmac-sha256", "signer": "…", "value": "…" }
}
```

- `kind` is `preset`, `plugin`, `theme` or `widget`; the artifact
  is a ScarLiX package (`.tar.gz`, see `docs/packages/README.md`)
  in every case.
- `channel` is `stable`, `beta` or `rolling`. A source follows
  one channel; entries on other channels are listed but not
  installable from that source. Updating is always an explicit
  install of a named version, never automatic.
- `artifact.url` is a safe relative path resolved against the
  index location, or an absolute HTTPS URL (HTTP loopback only).
  `sha256` + `size` pin the exact artifact bytes.
- `license` is required — a missing license is not a license
  grant. Unknown fields are preserved and covered by signatures.

## Verification before install

Planning an install performs, in order:

1. fetch the index (local offline, or remote with approval) and
   validate it against the format rules;
2. verify index and entry signatures (below) — a **failed**
   verification blocks the install, and a source with
   `requireSignature` installs only when both verify;
3. download the artifact into the cache directory and verify its
   size and SHA-256 against the index pin — a mismatch writes
   nothing and refuses;
4. inspect the package fully (manifest, per-file checksums,
   package signature) without extracting or executing anything,
   and cross-check manifest id/version against the entry;
5. re-check the declared trust level against the actual payload:
   a `sandboxed` claim for code is refused with the limit named,
   and installing code `native` needs the explicit K3
   acknowledgement at apply time;
6. produce the existing transactional package install plan
   (`<install-root>/<id>/<version>`, backup/undo). Apply
   re-verifies the cached artifact hash and the signature gates,
   so a fabricated or stale plan cannot bypass them.

Studio never enables a plugin in its shell and never executes
artifact code, at any trust level.

## Signing: what it does and does not prove

Same model as Milestone K3: **HMAC-SHA256** over the canonical
JSON (sorted keys, signature value blanked; signer, algorithm
and unknown fields are authenticated). The shared key is read
from a named environment variable (per-source `signingKeyEnv`,
default `SCARLIX_PACKAGE_SIGNING_KEY`); only the variable name is
stored in the sources file, never the key, and keys under 16
bytes are refused for signing.

Statuses are reported exactly: `verified`, `failed` (blocks
install), `unsigned`, `no-key`, `unsupported-algorithm` (e.g. an
Ed25519 signature from elsewhere — no Ed25519 dependency is
bundled, so it is reported unverified, never claimed checked).
An HMAC proves the index/entry is unchanged and was produced by
a holder of the shared key; it does **not** prove a public
publisher identity — anyone with the key can sign. Artifact
hashes alone prove even less: the download matches the index,
not who produced either.

Publishing helpers in core: `registry_entry_for_package` builds
an entry from a local package archive (manifest metadata +
archive hash/size), `sign_registry_entry` / `sign_registry_index`
sign with the shared key.

## Sources file

User-added sources persist as JSON (`scarlix.registry-sources`)
at the path named in the UI (default
`~/.config/scarlix-studio/registry-sources.json`): id, name,
location, channel, `requireSignature`, `signingKeyEnv` (name
only). Writes are atomic; duplicate ids are refused.

## Not yet verified

No public registry exists to test against; verification is
offline fixtures plus a loopback HTTP test server in the core
tests (fetch, signature/hash refusal, channel gate,
plan/apply). A real HTTPS registry, the GUI section in a live
session, and enabling an installed plugin in its shell await
owner verification.
