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
  # Without `XDG_CONFIG_HOME`, qlover reads its configuration from here on macOS.
  inLibrary = pkgs.stdenv.hostPlatform.isDarwin && !config.xdg.enable;
in
{
  options.programs.qlover = {
    enable = lib.mkEnableOption "qlover, a stenography engine";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "qlover.packages.\${system}.default";
      description = "Package of qlover, without plugins.";
    };

    plugins = lib.mkOption {
      type = with lib.types; attrsOf (either package path);
      default = { };
      example = lib.literalExpression ''
        { qlover-defaults = inputs.qlover-defaults.packages.''${system}.plugin; }
      '';
      description = "Folders of plugins by their names.";
    };

    settings = lib.mkOption {
      inherit (toml) type;
      default = { };
      example.profiles.default.system = "qlover-defaults/lapwing";
      description = ''
        Contents of `config.toml`. The GUI and the TUI cannot save their settings if this is set, as the file is then
        read-only.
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
