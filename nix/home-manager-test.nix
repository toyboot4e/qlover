{
  pkgs,
  module,
  package,
  plugin,
}:
let
  inherit (pkgs) lib;

  # Stands in for the options of Home Manager that the module sets, so that the flake needs no input of it.
  homeManager = {
    options = {
      home.packages = lib.mkOption {
        type = lib.types.listOf lib.types.package;
        default = [ ];
      };
      home.file = lib.mkOption {
        type = with lib.types; attrsOf anything;
        default = { };
      };
      xdg.enable = lib.mkOption {
        type = lib.types.bool;
        default = false;
      };
      xdg.configFile = lib.mkOption {
        type = with lib.types; attrsOf anything;
        default = { };
      };
    };
  };

  eval =
    {
      isDarwin ? false,
      config,
    }:
    let
      hostPlatform = pkgs.stdenv.hostPlatform // {
        inherit isDarwin;
      };
      result =
        (lib.evalModules {
          modules = [
            module
            homeManager
            config
          ];
          specialArgs.pkgs = pkgs // {
            stdenv = pkgs.stdenv // {
              inherit hostPlatform;
            };
          };
        }).config;
    in
    {
      packages = map (p: p.name) result.home.packages;
      files = lib.attrNames result.home.file;
      configFiles = lib.attrNames result.xdg.configFile;
    };

  settings.profiles.default.system = "qlover-defaults/lapwing";

  failures = lib.runTests {
    testDisabled = {
      expr = eval { config.programs.qlover.settings = settings; };
      expected = {
        packages = [ ];
        files = [ ];
        configFiles = [ ];
      };
    };
    testWithoutSettings = {
      expr = eval { config.programs.qlover.enable = true; };
      expected = {
        packages = [ package.name ];
        files = [ ];
        configFiles = [ ];
      };
    };
    testPlugins = {
      expr =
        (eval {
          config.programs.qlover = {
            enable = true;
            plugins.test = plugin;
          };
        }).packages;
      expected = [ (package.withPlugins { test = plugin; }).name ];
    };
    testSettings = {
      expr = eval {
        config.programs.qlover = {
          enable = true;
          inherit settings;
        };
      };
      expected = {
        packages = [ package.name ];
        files = [ ];
        configFiles = [ "qlover/config.toml" ];
      };
    };
    testSettingsOnDarwin = {
      expr = eval {
        isDarwin = true;
        config.programs.qlover = {
          enable = true;
          inherit settings;
        };
      };
      expected = {
        packages = [ package.name ];
        files = [ "Library/Application Support/qlover/config.toml" ];
        configFiles = [ ];
      };
    };
    testSettingsOnDarwinWithXdg = {
      expr = eval {
        isDarwin = true;
        config = {
          xdg.enable = true;
          programs.qlover = {
            enable = true;
            inherit settings;
          };
        };
      };
      expected = {
        packages = [ package.name ];
        files = [ ];
        configFiles = [ "qlover/config.toml" ];
      };
    };
  };
in
lib.throwIf (failures != [ ]) "home-manager: ${lib.generators.toPretty { } failures}" (
  pkgs.runCommand "home-manager" { } "touch $out"
)
