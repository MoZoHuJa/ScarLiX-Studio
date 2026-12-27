# Packaging: Nix flake and AUR

Point 2 of the post-0.2.0 order. Two distribution routes next to
the release tarball/AppImage (`docs/release/README.md`):

- `flake.nix` in the repository root — Nix dev shell + package.
- `packaging/aur/` — Arch/AUR binary package (`PKGBUILD` +
  `.SRCINFO`), prepared but **not published**.

## Nix / NixOS

`flake.nix` pins `nixpkgs` to the stable `nixos-26.11` channel
(released 2026-12-03, supported until 2027-06-30; default Node.js
24, Rust well past the workspace `rust-version` 1.92). It provides:

- `devShells.default` — `nix develop` gives cargo/rustc,
  cargo-tauri, Node.js, pkg-config, Python 3 and the GTK 3 +
  WebKitGTK 4.1 system libraries (`webkitgtk_4_1`, `gtk3`,
  `libsoup_3`, `glib-networking`, `librsvg`,
  `libayatana-appindicator`, `openssl`), with the Wayland
  `XDG_DATA_DIRS`/`GSETTINGS_SCHEMAS_PATH` export from the NixOS
  Wiki Tauri page.
- `packages.default` (also `packages.scarlix-studio`) —
  `nix build` builds the app with `rustPlatform.buildRustPackage`
  + `cargo-tauri.hook` (the nixpkgs-documented Tauri route).
  Crates come from the committed `Cargo.lock`
  (`cargoLock.lockFile`, registry-only) and npm packages from
  `package-lock.json` via `importNpmLock`, so there are no
  hand-maintained `cargoHash`/`npmDepsHash` values. Icons are
  regenerated with `scripts/generate-icons.py` in `preBuild`
  (PNGs are not in git); the desktop entry and icons are installed
  in `postInstall`. `doCheck = false`: the test suite runs in CI
  and the dev shell, not in the sandbox check phase.
- `checks.default` — the package, so `nix flake check` builds it.

```sh
git clone https://github.com/MoZoHuJa/ScarLiX-Studio.git
cd ScarLiX-Studio
nix flake lock        # first run only: create + commit flake.lock
nix develop           # dev shell
nix build             # -> ./result/bin/scarlix-studio
nix run               # build and run (needs a Wayland session)
```

**Verification status (honest):** neither the development machine
(CachyOS) nor the CI workspace has Nix installed, so the flake was
written against the nixpkgs `cargo-tauri.hook` documentation and
checked statically only — `nix flake check`, `nix develop` and
`nix build` have **not** been run yet. First run on a NixOS/Nix
machine should do `nix flake lock`, commit the resulting
`flake.lock`, then `nix flake check` and report any evaluation or
sandbox errors before this is called verified. In a NixOS system
flake, consume it as an input:

```nix
inputs.scarlix-studio.url = "github:MoZoHuJa/ScarLiX-Studio";
# environment.systemPackages = [
#   inputs.scarlix-studio.packages.${pkgs.system}.default
# ];
```

## Arch / AUR

`packaging/aur/PKGBUILD` builds **`scarlix-studio-bin`**: the
prebuilt upstream release tarball repackaged for pacman. The
`-bin` suffix is the AUR convention for binary repackaging and
leaves the plain `scarlix-studio` name free for a future source
build; the package `provides`/`conflicts` with `scarlix-studio`
so both can never coexist. It installs `/usr/bin/scarlix-studio`,
the desktop entry, hicolor icons (32/128/256/512), the MIT licence
and docs. `options=('!strip' '!debug')` keeps the binary
byte-identical to the checksummed release artifact.

Dependencies are the release binary's direct libraries (`ldd` on
0.2.0): `webkit2gtk-4.1`, `gtk3`, `libsoup3`, `glib2`, `cairo`,
`gdk-pixbuf2`, `dbus`, `gcc-libs`, `glibc`; `librsvg` is an
optdepend for SVG icon rendering. `libayatana-appindicator` and
`openssl` are deliberately absent — the binary does not link them
(no tray feature, rustls).

**The source URL does not resolve yet.** It points at
`https://github.com/MoZoHuJa/ScarLiX-Studio/releases/download/v0.2.0/scarlix-studio-0.2.0-linux-x86_64.tar.gz`,
and the v0.2.0 GitHub release is not published yet (manual owner
step, `docs/release/README.md`). The `sha256sums` entry is the
already-built tarball's hash, so publishing the release with that
exact asset makes the package work unchanged. Until then, test
locally with the tarball placed next to the PKGBUILD under the
source name:

```sh
cd packaging/aur
cp /path/to/scarlix-studio-0.2.0-linux-x86_64.tar.gz \
   scarlix-studio-bin-0.2.0.tar.gz
makepkg --printsrcinfo > .SRCINFO   # must match the committed file
makepkg -f                          # builds the .pkg.tar.zst, no install
```

### Publishing to the AUR (owner steps, not done)

1. Publish the v0.2.0 GitHub release first (tarball asset above),
   otherwise every AUR build fails to download the source.
2. Create an AUR account at <https://aur.archlinux.org> and add an
   SSH public key to it (a dedicated key is fine).
3. Add a contact e-mail to the `# Maintainer:` line in `PKGBUILD`
   and regenerate `.SRCINFO` (`makepkg --printsrcinfo > .SRCINFO`).
4. Clone the (empty) AUR repo and push exactly `PKGBUILD` and
   `.SRCINFO`:
   `git clone ssh://aur@aur.archlinux.org/scarlix-studio-bin.git`,
   copy the two files in, commit, `git push`.
5. For each new release: bump `pkgver`, reset `pkgrel=1`, update
   `sha256sums` from the new tarball, regenerate `.SRCINFO`, push.

Nothing has been sent to the AUR; no AUR account was used.

---

## Slovensky (zhrnutie)

Bod 2 po verzii 0.2.0: `flake.nix` v koreni repozitára (pin na
stabilný kanál `nixos-26.11`, dev shell cez `nix develop`, balík
cez `nix build` — `rustPlatform.buildRustPackage` +
`cargo-tauri.hook`, závislosti z `Cargo.lock` a
`package-lock.json` bez ručných hashov) a AUR balík
`packaging/aur/` ako **`scarlix-studio-bin`** (binárny tarball;
čisté meno `scarlix-studio` zostáva pre budúci zdrojový build).

Úprimný stav overenia: Nix nie je nainštalovaný ani na hugox, ani
v CI pracovnom priestore, takže flake je zatiaľ overený len
staticky podľa dokumentácie nixpkgs — `nix flake check` /
`nix develop` / `nix build` ešte nebežali; pri prvom spustení
treba `nix flake lock` a výsledný `flake.lock` commitnúť. AUR
zdrojová URL začne fungovať až po publikovaní GitHub release
v0.2.0 s tarballom; samotné publikovanie na AUR (účet, SSH kľúč,
push na aur.archlinux.org) je krok majiteľa a nič sa tam zatiaľ
neposlalo.
