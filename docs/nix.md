# Nix

qlover comes without steno systems. The packages of its flake take plugins that have them, such as [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), by the names of the plugins:

```nix
{
  inputs.qlover.url = "github:toyboot4e/qlover";
  inputs.qlover-defaults = {
    url = "github:toyboot4e/qlover-defaults";
    inputs.qlover.follows = "qlover";
  };
}
```

`nix run github:toyboot4e/qlover-defaults` runs qlover with that plugin, without any setup.

## Package

`withPlugins` makes a package to install anywhere, as in `environment.systemPackages`. `qlover-tui` in place of `default` leaves out the GUI:

```nix
inputs.qlover.packages.${system}.default.withPlugins {
  qlover-defaults = inputs.qlover-defaults.packages.${system}.plugin;
}
```

It sets `$QLOVER_PLUGINS`, unless that is set already. Plugins in the folder of the user work too, but those of the package come first.

## Home Manager

```nix
{
  imports = [ inputs.qlover.homeModules.default ];

  programs.qlover = {
    enable = true;
    plugins.qlover-defaults = inputs.qlover-defaults.packages.${system}.plugin;
  };
}
```

`programs.qlover.package` picks another package. `programs.qlover.settings` writes `config.toml`, with the fields of [config.md](config.md). The file is then read-only, so the GUI and the TUI cannot save settings. Leave it out to change them there.

## Other plugins

A plugin without `[sources]` is only a folder, such as `./my-plugin` or a flake input with `flake = false`. `mkPlugin` gets the sources of one that has them:

```nix
inputs.qlover.lib.mkPlugin {
  inherit pkgs;
  name = "my-plugin";
  src = ./my-plugin;
}
```
