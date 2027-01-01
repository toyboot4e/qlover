# Nix

Qlover comes without steno systems. The packages of its flake take plugins that have them, such as [qlover-defaults](https://github.com/toyboot4e/qlover-defaults), by the names of the plugins:

```nix
{
  inputs.qlover = {
    url = "github:toyboot4e/qlover";
    inputs.nixpkgs.follows = "nixpkgs";
    inputs.qlover-defaults.follows = "qlover-defaults";
  };
  inputs.qlover-defaults = {
    url = "github:toyboot4e/qlover-defaults";
    flake = false;
  };
}
```

The `follows` are optional. They keep a second nixpkgs, with its own copies of the libraries, and a second qlover-defaults out of your system.

`nix run github:toyboot4e/qlover#with-defaults` runs Qlover with that plugin, without any setup. The package `tui-with-defaults` leaves out the GUI. Both have the version of the plugin in the `flake.lock` of Qlover.

## Package

`withPlugins` makes a package to install anywhere, as in `environment.systemPackages`. `qlover-tui` in place of `default` leaves out the GUI:

```nix
inputs.qlover.packages.${system}.default.withPlugins {
  inherit (inputs) qlover-defaults;
}
```

With the GUI, it has a desktop entry with the icon on Linux, and `Applications/Qlover.app` on macOS, which Home Manager adds to the applications of the user. It sets `$QLOVER_PLUGINS`, unless that is set already. Plugins in the folder of the user work too, but those of the package come first.

## Home Manager

```nix
{
  imports = [ inputs.qlover.homeModules.default ];

  programs.qlover = {
    enable = true;
    plugins = { inherit (inputs) qlover-defaults; };
  };
}
```

`programs.qlover.package` picks another package. `programs.qlover.settings` writes `config.toml`, with the fields of [config.md](config.md). The file is then read-only, so the GUI and the TUI cannot save settings. Leave it out to change them there.

To keep a `config.toml` that they can save in your dotfiles, leave `settings` out and link the file from outside the Nix store:

```nix
{ config, ... }:
{
  xdg.configFile."qlover/config.toml".source =
    config.lib.file.mkOutOfStoreSymlink "/path/to/dotfiles/qlover/config.toml";
}
```

The path has to be absolute and a string, as a Nix path is copied to the store.

## Other plugins

A plugin is any folder with a `plugin.toml`, such as `./my-plugin` or a flake input as above, and needs no Nix code of its own. Nix fetches the commits in its `[sources]`. A package of a plugin works too, but has to come with its sources.

Optional sources of a plugin are left out unless named, here with a folder in `src`:

```nix
plugins.qlover-defaults = {
  src = inputs.qlover-defaults;
  sources = [ "palantype" ];
};
```
