{
  description = "A stenography engine in Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    crane.url = "github:ipetkov/crane";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Only the packages with systems use it, so that the others stay without its licenses.
    qlover-defaults = {
      url = "github:toyboot4e/qlover-defaults";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      crane,
      rust-overlay,
      qlover-defaults,
      ...
    }:
    let
      plugins = import ./nix/plugins.nix { inherit (nixpkgs) lib; };

      forAllSystems = nixpkgs.lib.genAttrs nixpkgs.lib.systems.flakeExposed;

      pkgsFor = forAllSystems (
        system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        }
      );

      treefmtFor = forAllSystems (
        system:
        pkgsFor.${system}.treefmt.withConfig {
          configFile = ./treefmt.toml;
          runtimeInputs = with pkgsFor.${system}; [
            nixfmt
            rumdl
            tombi
            toolchainFor.${system}
          ];
        }
      );

      toolchainFor = forAllSystems (
        system: pkgsFor.${system}.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml
      );

      # The packages need only the compiler, without the linters and the targets of other platforms.
      packageToolchainFor = forAllSystems (
        system:
        pkgsFor.${system}.rust-bin.fromRustupToolchain {
          inherit ((fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain) channel;
          profile = "minimal";
        }
      );

      # The differential tests compare qlover with these sources. As an input, they would be in the lock files of users.
      ploverFor = forAllSystems (
        system:
        pkgsFor.${system}.fetchFromGitHub {
          owner = "openstenoproject";
          repo = "plover";
          rev = "d231dc2901a15248b1f8e1a2e68b2a4cfa8935a3";
          hash = "sha256-2KWvrICRbUaoUnUoOSq63i2GFkmM3792QMcRVWWmrMI=";
        }
      );

      ploverStrokePythonFor = forAllSystems (
        system: pkgsFor.${system}.python3.withPackages (ps: [ ps.plover-stroke ])
      );

      craneLibFor = forAllSystems (
        system: (crane.mkLib pkgsFor.${system}).overrideToolchain (_: toolchainFor.${system})
      );

      packageCraneLibFor = forAllSystems (
        system: (crane.mkLib pkgsFor.${system}).overrideToolchain (_: packageToolchainFor.${system})
      );

      commonArgsFor = forAllSystems (
        system:
        let
          pkgs = pkgsFor.${system};
          craneLib = craneLibFor.${system};
        in
        {
          pname = "qlover";
          inherit (craneLib.crateNameFromCargoToml { cargoToml = ./Cargo.toml; }) version;
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              (craneLib.fileset.commonCargoSources ./.)
              ./qlover-gui/icons
              ./qlover-update/release.pub
            ];
          };
          strictDeps = true;
          # The uinput backend reads the keyboard layout with libxkbcommon.
          buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.libxkbcommon ];
        }
      );

      guiRuntimeLibsFor = forAllSystems (
        system:
        let
          pkgs = pkgsFor.${system};
        in
        pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux (
          with pkgs;
          [
            libGL
            libx11
            libxcursor
            libxi
            libxkbcommon
            libxrandr
            vulkan-loader
            wayland
          ]
        )
      );

      crateFor = forAllSystems (
        system: name: description: cargoExtraArgs: extraArgs:
        let
          craneLib = packageCraneLibFor.${system};
          args = commonArgsFor.${system} // {
            pname = name;
            inherit cargoExtraArgs;
            doCheck = false;
          };
          package = craneLib.buildPackage (
            args
            // {
              # By default, this also checks the dependencies, which the build does not need.
              cargoArtifacts = craneLib.buildDepsOnly (
                args // { buildPhaseCargoCommand = "cargoWithProfile build ${cargoExtraArgs}"; }
              );
              passthru.withPlugins = plugins.withPlugins pkgsFor.${system} package;

              meta = {
                inherit description;
                license = nixpkgs.lib.licenses.cc0;
                mainProgram = "qlover";
              };
            }
            // extraArgs
          );
        in
        package
      );

      # Only the tests read these, so that changes of them do not rebuild the packages.
      testSrcFor = forAllSystems (
        system:
        nixpkgs.lib.fileset.toSource {
          root = ./.;
          fileset = nixpkgs.lib.fileset.unions [
            (nixpkgs.lib.fileset.fromSource commonArgsFor.${system}.src)
            ./docs
            ./qlover-tui/src/view/snapshots
            ./qlover/src/output/x11/ime.py
            ./qlover/testdata
            ./schema
          ];
        }
      );

      e2eFor = nixpkgs.lib.genAttrs [ "aarch64-linux" "x86_64-linux" ] (
        system:
        let
          craneLib = craneLibFor.${system};
          args = commonArgsFor.${system} // {
            pname = "qlover-tests";
            CARGO_PROFILE = "dev";
            cargoExtraArgs = "--locked -p qlover";
          };
          tests = craneLib.mkCargoDerivation (
            args
            // {
              src = testSrcFor.${system};
              cargoArtifacts = craneLib.buildDepsOnly args;
              nativeBuildInputs = [ pkgsFor.${system}.jq ];
              buildPhaseCargoCommand = ''
                cargo test --locked -p qlover --lib --no-run --message-format json-render-diagnostics > messages
              '';
              installPhaseCommand = ''
                install -D "$(jq -r 'select(.executable != null).executable' messages)" $out/bin/qlover-tests
              '';
              doInstallCargoArtifacts = false;
            }
          );
        in
        import ./nix/e2e {
          pkgs = pkgsFor.${system};
          inherit tests;
        }
      );

      qloverFor = forAllSystems (
        system:
        # The dynamic library is only for debug builds.
        crateFor.${system} "qlover" "A stenography engine in Rust"
          "--locked -p qlover-app --no-default-features --features gui"
          (
            let
              pkgs = pkgsFor.${system};
              libs = guiRuntimeLibsFor.${system};
              # Wayland finds the icon of a window by the name of this file, which is the ID of the application.
              desktopItem = pkgs.makeDesktopItem {
                name = "qlover";
                desktopName = "Qlover";
                comment = "Stenography engine";
                exec = "qlover";
                icon = "qlover";
                categories = [ "Utility" ];
                startupWMClass = "qlover";
              };
              infoPlist = (pkgs.formats.plist { }).generate "Info.plist" {
                CFBundleDisplayName = "Qlover";
                CFBundleExecutable = "qlover";
                CFBundleIconFile = "qlover";
                CFBundleIdentifier = "io.github.toyboot4e.qlover";
                CFBundleInfoDictionaryVersion = "6.0";
                CFBundleName = "Qlover";
                CFBundlePackageType = "APPL";
                CFBundleShortVersionString = commonArgsFor.${system}.version;
                CFBundleVersion = commonArgsFor.${system}.version;
                LSApplicationCategoryType = "public.app-category.utilities";
                NSHighResolutionCapable = true;
              };
            in
            pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
              postInstall = ''
                install -Dm644 -t $out/share/applications ${desktopItem}/share/applications/*
                install -Dm644 ${./qlover-gui/icons/app.png} $out/share/icons/hicolor/256x256/apps/qlover.png
                install -Dm644 ${./qlover-gui/icons/app.svg} $out/share/icons/hicolor/scalable/apps/qlover.svg
              '';
              postFixup = ''
                patchelf --add-rpath ${pkgs.lib.makeLibraryPath libs} $out/bin/qlover
              '';
            }
            // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isDarwin {
              postInstall = ''
                contents=$out/Applications/Qlover.app/Contents
                install -Dm644 ${infoPlist} $contents/Info.plist
                install -Dm644 ${./qlover-gui/icons/app-macos.icns} $contents/Resources/qlover.icns
                mkdir $contents/MacOS
                ln -s $out/bin/qlover $contents/MacOS/qlover
              '';
            }
          )
      );
    in
    {
      packages = forAllSystems (
        system:
        {
          default = self.packages.${system}.qlover;
          qlover = qloverFor.${system};
          qlover-tui =
            crateFor.${system} "qlover-tui" "A stenography engine in Rust, without the GUI"
              "--locked -p qlover-app --no-default-features"
              { };
          qlover-gui = self.packages.${system}.qlover;
          with-defaults = self.packages.${system}.qlover.withPlugins { inherit qlover-defaults; };
          tui-with-defaults = self.packages.${system}.qlover-tui.withPlugins { inherit qlover-defaults; };
          treefmt = treefmtFor.${system};
        }
        // nixpkgs.lib.optionalAttrs (e2eFor ? ${system}) { e2e = e2eFor.${system}; }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = pkgsFor.${system}.lib.getExe self.packages.${system}.qlover;
          meta = self.packages.${system}.qlover.meta;
        };
      });

      homeModules.default = import ./nix/home-manager.nix { inherit self; };

      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor.${system};
          mbx = pkgs.callPackage ./nix/mbx.nix { };
          hasMbx = pkgs.lib.meta.availableOn pkgs.stdenv.hostPlatform mbx;
        in
        {
          default = craneLibFor.${system}.devShell {
            inputsFrom = [ qloverFor.${system} ];
            packages =
              with pkgsFor.${system};
              [
                actionlint
                ast-grep
                bun
                cargo-deny
                cargo-edit
                cargo-mutants
                cargo-nextest
                gh-actions-lock
                hk
                jq
                just
                libicns
                lychee
                minisign
                nixfmt
                resvg
                rumdl
                shellcheck
                tombi
                treefmt
                zizmor
              ]
              ++ pkgs.lib.optional hasMbx mbx;
            LD_LIBRARY_PATH = pkgsFor.${system}.lib.makeLibraryPath guiRuntimeLibsFor.${system};
            PLOVER_STROKE_PYTHON = pkgsFor.${system}.lib.getExe ploverStrokePythonFor.${system};
            PLOVER_SRC = "${ploverFor.${system}}";
            shellHook = ''
              if git rev-parse --git-dir >/dev/null 2>&1; then
                hk install --quiet >/dev/null
              fi
            ''
            # Plain `cargo` goes through mbx, to share builds between worktrees.
            + pkgs.lib.optionalString hasMbx ''
              export PATH="${mbx}/libexec/mbx:$PATH"
            '';
          };
        }
      );

      formatter = treefmtFor;

      checks = forAllSystems (
        system:
        let
          craneLib = craneLibFor.${system};
          # Link-time optimization makes the checks slow. The dependencies need the same profile, or cargo rebuilds them.
          fastProfile = {
            CARGO_PROFILE_RELEASE_LTO = "false";
            CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16";
          };
          # The packages need neither the checked dependencies nor those of the tests, which take most of the time.
          packageArtifacts = packageCraneLibFor.${system}.buildDepsOnly (
            commonArgsFor.${system}
            // fastProfile
            // {
              buildPhaseCargoCommand = "cargoWithProfile build --locked";
              doCheck = false;
            }
          );
          cargoArtifacts = craneLib.buildDepsOnly (
            commonArgsFor.${system} // fastProfile // { cargoArtifacts = packageArtifacts; }
          );
          args = commonArgsFor.${system} // fastProfile // { inherit cargoArtifacts; };
          withFastProfile =
            package: package.overrideAttrs (fastProfile // { cargoArtifacts = packageArtifacts; });
          qlover-tui = withFastProfile self.packages.${system}.qlover-tui;
          testSrc = testSrcFor.${system};
        in
        {
          inherit qlover-tui;
          qlover = withFastProfile self.packages.${system}.qlover;
          treefmt = treefmtFor.${system}.check self;
          home-manager = import ./nix/home-manager-test.nix {
            pkgs = pkgsFor.${system};
            module = self.homeModules.default;
            package = self.packages.${system}.default;
            plugin = ./qlover/testdata/plugins/test;
          };
          assets = import ./nix/assets-test.nix {
            pkgs = pkgsFor.${system};
            package = withFastProfile self.packages.${system}.qlover;
            inherit (plugins) withPlugins;
            plugin = ./qlover/testdata/plugins/test;
          };
          plugins =
            let
              pkgs = pkgsFor.${system};
              package = plugins.withPlugins pkgs qlover-tui {
                test = ./qlover/testdata/plugins/test;
              };
            in
            pkgs.runCommand "plugins" { } ''
              ${pkgs.lib.getExe package} --config ${./qlover/testdata}/config.toml doctor | tee $out
            '';
          clippy = craneLib.cargoClippy (
            args
            // {
              src = testSrc;
              cargoClippyExtraArgs = "--all-targets -- -D warnings";
            }
          );
          test = craneLib.cargoNextest (
            args
            // {
              src = testSrc;
              # The tests install plugins with `git`, and download releases with `curl`.
              nativeCheckInputs = with pkgsFor.${system}; [
                curl
                gitMinimal
              ];
              __darwinAllowLocalNetworking = true;
              PLOVER_STROKE_PYTHON = pkgsFor.${system}.lib.getExe ploverStrokePythonFor.${system};
              PLOVER_SRC = "${ploverFor.${system}}";
            }
          );
          doctest = craneLib.cargoDocTest (args // { src = testSrc; });
          doc = craneLib.cargoDoc (args // { cargoDocExtraArgs = "--no-deps --document-private-items"; });
        }
        // nixpkgs.lib.optionalAttrs (e2eFor ? ${system}) {
          e2e = pkgsFor.${system}.testers.runNixOSTest {
            name = "qlover-e2e";
            nodes.machine.boot.kernelModules = [ "uinput" ];
            testScript = ''
              machine.wait_for_unit("multi-user.target")
              machine.succeed("${nixpkgs.lib.getExe e2eFor.${system}} >&2")
            '';
          };
        }
      );
    };
}
