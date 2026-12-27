{
  description = "ScarLiX Studio — desktop customization and development platform for Linux/Wayland (Tauri 2 + Svelte 5 + Rust)";

  # Pinned to the current stable channel (NixOS 26.11, released
  # 2026-12-03, supported until 2027-06-30). Its default Node.js is
  # 24 (>= 22 required) and its Rust is well past the workspace
  # rust-version 1.92. Run `nix flake lock` once after cloning to
  # create flake.lock, then commit it; `nix flake update` moves the
  # pin deliberately, never silently.
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;

      version = (builtins.fromJSON (builtins.readFile ./package.json)).version;

      # System libraries the Tauri 2 shell links against (GTK 3 +
      # WebKitGTK 4.1 stack). Shared by the package and the dev shell
      # so the two can never drift apart.
      runtimeLibs =
        pkgs: with pkgs; [
          webkitgtk_4_1
          gtk3
          libsoup_3
          glib-networking # TLS / network backends for WebKitGTK
          librsvg # SVG rendering for gdk-pixbuf loaders
          libayatana-appindicator # tray indicator support in the stack
          openssl
        ];

      mkPackage =
        pkgs:
        pkgs.rustPlatform.buildRustPackage {
          pname = "scarlix-studio";
          inherit version;

          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter =
              path: _type:
              !(builtins.elem (baseNameOf path) [
                "node_modules"
                "target"
                "dist"
                "dist-release"
                ".git"
                "result"
              ]);
          };

          # No cargoHash / npmDepsHash fixed-output hashes to keep in
          # sync by hand: crates come from the committed Cargo.lock
          # (registry-only, no git dependencies) and npm packages from
          # the committed package-lock.json integrity hashes.
          cargoLock.lockFile = ./Cargo.lock;
          npmDeps = pkgs.importNpmLock { npmRoot = ./.; };

          # Cargo.lock lives at the workspace root; the Tauri crate is
          # the build target in src-tauri/.
          buildAndTestSubdir = "src-tauri";

          nativeBuildInputs = with pkgs; [
            cargo-tauri.hook # overrides build/install for Tauri apps
            nodejs # >= 22 for the Svelte/Vite frontend build
            importNpmLock.hooks.npmConfigHook
            pkg-config
            python3 # scripts/generate-icons.py
            wrapGAppsHook4
          ];

          buildInputs = runtimeLibs pkgs;

          # App icons are generated artifacts (the PNGs are not in
          # git); regenerate them before the Tauri bundler looks.
          preBuild = ''
            python3 scripts/generate-icons.py
          '';

          # The workspace test suite runs in CI and in the dev shell
          # (`cargo test --workspace`); the sandbox check phase would
          # only re-run the src-tauri crate tests.
          doCheck = false;

          postInstall = ''
            install -Dm644 packaging/org.scarlix.studio.desktop \
              $out/share/applications/org.scarlix.studio.desktop
            install -Dm644 src-tauri/icons/32x32.png \
              $out/share/icons/hicolor/32x32/apps/org.scarlix.studio.png
            install -Dm644 src-tauri/icons/128x128.png \
              $out/share/icons/hicolor/128x128/apps/org.scarlix.studio.png
            install -Dm644 src-tauri/icons/128x128@2x.png \
              $out/share/icons/hicolor/256x256/apps/org.scarlix.studio.png
            install -Dm644 src-tauri/icons/icon.png \
              $out/share/icons/hicolor/512x512/apps/org.scarlix.studio.png
          '';

          meta = {
            description = "Desktop customization and development platform for Linux/Wayland";
            homepage = "https://github.com/MoZoHuJa/ScarLiX-Studio";
            license = pkgs.lib.licenses.mit;
            mainProgram = "scarlix-studio";
            platforms = systems;
          };
        };

      mkDevShell =
        pkgs:
        pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            pkg-config
            wrapGAppsHook4
            cargo
            rustc
            cargo-tauri
            nodejs # >= 22; package.json engines
            python3 # scripts/generate-icons.py
            git
          ];

          buildInputs = runtimeLibs pkgs;

          # Needed on Wayland so WebKitGTK reports the correct
          # display scale (NixOS Wiki, Tauri page).
          shellHook = ''
            export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            echo "ScarLiX Studio dev shell: cargo $(cargo --version | cut -d' ' -f2), node $(node --version)"
            echo "  npm ci && npm run tauri dev    # GUI (needs a Wayland session)"
            echo "  cargo test --workspace && npm test"
          '';
        };
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        rec {
          scarlix-studio = mkPackage pkgs;
          default = scarlix-studio;
        }
      );

      devShells = forAllSystems (system: {
        default = mkDevShell nixpkgs.legacyPackages.${system};
      });

      checks = forAllSystems (system: {
        default = self.packages.${system}.default;
      });
    };
}
