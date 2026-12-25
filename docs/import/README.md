# Dotfiles Import (Milestone M4)

`crates/scarlix-core/src/import_dotfiles.rs`, UI
`src/lib/ImportStudio.svelte`.

Supported layouts, detected from structure with evidence listed in
the report: GNU stow (`<package>/.config/...`), dotdrop
(`config.yaml` with `dotfiles:`/`profiles:`), `presets.json`
(existing validated parser), Nix modules (`programs.`/`home.`/
`xdg.` structure, parsed as text — never evaluated), Chezmoi
(`dot_`/`private_`/`run_` naming, templates read as text).

- **Reading only.** The host reads a user-chosen directory with
  bounds (depth, file count, per-file size; symlinks not followed,
  `.git`/`node_modules`/`target` skipped). Nothing is executed.
- **Appearance-only gate.** Scripts and executable entries are
  listed as excluded; JSON payloads pass the capture
  appearance-only validation (command/exec/script/autostart keys
  rejected).
- **License audit.** A LICENSE file is classified by well-known
  text markers (MIT, GPL-2.0/3.0, Apache-2.0, BSD, MPL-2.0);
  missing/unrecognized stays `unknown` with an explicit note. No
  license is invented for someone else's dotfiles.
- **Machine-specific highlights.** Absolute `/home/` paths, monitor
  names (`DP-`, `eDP-`, `HDMI-`), hostname and username lines are
  flagged with excerpts.
- **Color extraction.** `key = "#RRGGBB"` style pairs map known key
  names (including base16) to token roles over a fallback theme;
  extracted roles are listed, the rest is marked as fallback.
- **Import target.** A project directory only
  (`theme/tokens.json` + `import-report.json`) through the
  transactional plan/apply pipeline. Live configuration is never
  written by import.
