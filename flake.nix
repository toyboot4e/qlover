{
  description = "A stenography engine in Rust";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    treefmt-nix.url = "github:numtide/treefmt-nix";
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
    # Plover sources, the oracle of the differential tests.
    plover = {
      url = "github:openstenoproject/plover/d231dc2901a15248b1f8e1a2e68b2a4cfa8935a3";
      flake = false;
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      treefmt-nix,
      crane,
      rust-overlay,
      plover,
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
        treefmt-nix.lib.evalModule pkgsFor.${system} {
          projectRootFile = "flake.nix";
          programs = {
            nixfmt.enable = true;
            rustfmt = {
              enable = true;
              package = toolchainFor.${system};
            };
          };
        }
      );

      toolchainFor = forAllSystems (
        system: pkgsFor.${system}.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml
      );

      # Python with `plover_stroke`, which runs the oracles of the differential tests.
      ploverStrokePythonFor = forAllSystems (
        system: pkgsFor.${system}.python3.withPackages (ps: [ ps.plover-stroke ])
      );

      craneLibFor = forAllSystems (
        system: (crane.mkLib pkgsFor.${system}).overrideToolchain (_: toolchainFor.${system})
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
              ./qlover-tui/src/view/snapshots
              ./qlover/testdata
            ];
          };
          strictDeps = true;
          # The uinput backend reads the keyboard layout with libxkbcommon.
          buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.libxkbcommon ];
        }
      );

      cargoArtifactsFor = forAllSystems (
        system: craneLibFor.${system}.buildDepsOnly commonArgsFor.${system}
      );

      # Libraries that the GUI opens at run time on Linux.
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
        system: name: description: extraArgs:
        let
          package = craneLibFor.${system}.buildPackage (
            commonArgsFor.${system}
            // {
              pname = name;
              cargoArtifacts = cargoArtifactsFor.${system};
              cargoExtraArgs = "--locked -p qlover-app --no-default-features";
              doCheck = false;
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

      qloverFor = forAllSystems (
        system:
        crateFor.${system} "qlover" "A stenography engine in Rust" (
          let
            libs = guiRuntimeLibsFor.${system};
          in
          {
            # The dynamic library is only for debug builds.
            cargoExtraArgs = "--locked -p qlover-app --no-default-features --features gui";
          }
          // pkgsFor.${system}.lib.optionalAttrs (libs != [ ]) {
            postFixup = ''
              patchelf --add-rpath ${pkgsFor.${system}.lib.makeLibraryPath libs} $out/bin/qlover
            '';
          }
        )
      );
    in
    {
      packages = forAllSystems (system: {
        default = self.packages.${system}.qlover;
        qlover = qloverFor.${system};
        qlover-tui = crateFor.${system} "qlover-tui" "A stenography engine in Rust, without the GUI" { };
        qlover-gui = self.packages.${system}.qlover;
        with-defaults = self.packages.${system}.qlover.withPlugins { inherit qlover-defaults; };
        tui-with-defaults = self.packages.${system}.qlover-tui.withPlugins { inherit qlover-defaults; };
        treefmt = treefmtFor.${system}.config.build.wrapper;
      });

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
                cargo-mutants
                cargo-nextest
                gh-actions-lock
                hk
                jq
                just
                lychee
                nixfmt
                rumdl
                shellcheck
                tombi
                zizmor
              ]
              ++ pkgs.lib.optional hasMbx mbx;
            LD_LIBRARY_PATH = pkgsFor.${system}.lib.makeLibraryPath guiRuntimeLibsFor.${system};
            PLOVER_STROKE_PYTHON = pkgsFor.${system}.lib.getExe ploverStrokePythonFor.${system};
            PLOVER_SRC = "${plover}";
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

      formatter = forAllSystems (system: treefmtFor.${system}.config.build.wrapper);

      checks = forAllSystems (
        system:
        let
          craneLib = craneLibFor.${system};
          args = commonArgsFor.${system} // {
            cargoArtifacts = cargoArtifactsFor.${system};
          };
        in
        {
          inherit (self.packages.${system}) qlover qlover-tui;
          treefmt = treefmtFor.${system}.config.build.check self;
          plugins =
            let
              pkgs = pkgsFor.${system};
              package = self.packages.${system}.qlover-tui.withPlugins {
                test = ./qlover/testdata/plugins/test;
              };
            in
            pkgs.runCommand "plugins" { } ''
              ${pkgs.lib.getExe package} --config ${./qlover/testdata}/config.toml doctor | tee $out
            '';
          clippy = craneLib.cargoClippy (args // { cargoClippyExtraArgs = "--all-targets -- -D warnings"; });
          test = craneLib.cargoNextest (
            args
            // {
              # Only the tests read these, so that changes of them do not rebuild the packages.
              src = nixpkgs.lib.fileset.toSource {
                root = ./.;
                fileset = nixpkgs.lib.fileset.unions [
                  (nixpkgs.lib.fileset.fromSource args.src)
                  ./docs
                  ./schema
                ];
              };
              # The tests install plugins with `git`.
              nativeCheckInputs = [ pkgsFor.${system}.gitMinimal ];
              PLOVER_STROKE_PYTHON = pkgsFor.${system}.lib.getExe ploverStrokePythonFor.${system};
              PLOVER_SRC = "${plover}";
            }
          );
          doctest = craneLib.cargoDocTest args;
          doc = craneLib.cargoDoc (args // { cargoDocExtraArgs = "--no-deps --document-private-items"; });
        }
      );
    };
}
