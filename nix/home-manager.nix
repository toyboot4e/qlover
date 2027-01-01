{ self }:
{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.qlover;
  toml = pkgs.formats.toml { };
  file.source = toml.generate "qlover-config.toml" cfg.settings;
  # Without `XDG_CONFIG_HOME`, qlover reads its configuration from `~/Library/Application Support` on macOS.
  inLibrary = pkgs.stdenv.hostPlatform.isDarwin && !config.xdg.enable;
in
{
  options.programs.qlover = {
    enable = lib.mkEnableOption "Qlover, a stenography engine";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "qlover.packages.\${system}.default";
      description = "Package of Qlover, without plugins.";
    };

    plugins = lib.mkOption {
      type = with lib.types; attrsOf (either path attrs);
      default = { };
      example = lib.literalExpression ''
        { inherit (inputs) qlover-defaults; }
      '';
      description = ''
        Folders of plugins by their names, whose sources are fetched. For optional ones, give `{ src, sources }` with the
        folder and their names.
      '';
    };

    settings = lib.mkOption {
      inherit (toml) type;
      default = { };
      example.profiles.default.system = "qlover-defaults/lapwing";
      description = ''
        Contents of `config.toml`. The GUI and the TUI cannot save their settings if this is set, as the file is then
        read-only. To let them save, leave this out, or link a file of yours to `config.toml` with
        `config.lib.file.mkOutOfStoreSymlink` instead.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [
      (if cfg.plugins == { } then cfg.package else cfg.package.withPlugins cfg.plugins)
    ];
    home.file = lib.mkIf (cfg.settings != { } && inLibrary) {
      "Library/Application Support/qlover/config.toml" = file;
    };
    xdg.configFile = lib.mkIf (cfg.settings != { } && !inLibrary) {
      "qlover/config.toml" = file;
    };
  };
}
