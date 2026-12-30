{ lib }:
{
  # Builds the folder of a plugin with the sources that its `plugin.toml` pins, as `qlover plugin fetch` gets them.
  mkPlugin =
    {
      pkgs,
      name,
      src,
    }:
    let
      sources = (fromTOML (builtins.readFile "${src}/plugin.toml")).sources or { };
      fetch =
        source:
        builtins.fetchGit {
          url = source.git;
          inherit (source) rev;
          allRefs = true;
          # Other servers may not send a single commit.
          shallow = lib.hasPrefix "https://github.com/" source.git;
        };
    in
    pkgs.runCommand name { } ''
      mkdir -p $out/sources
      # A checkout can have sources of its own, which may be of other commits.
      find ${src} -mindepth 1 -maxdepth 1 ! -name sources -exec ln -s -t $out {} +
      ${lib.concatStrings (
        lib.mapAttrsToList (name: source: "ln -s ${fetch source} $out/sources/${name}\n") sources
      )}
    '';

  # Wraps a package of qlover to find plugins, given by their names.
  withPlugins =
    pkgs: package: plugins:
    pkgs.runCommand "${package.pname}-with-plugins"
      {
        nativeBuildInputs = [ pkgs.makeWrapper ];
        meta = { inherit (package.meta) description mainProgram; };
      }
      ''
        makeWrapper ${lib.getExe package} $out/bin/qlover \
          --set-default QLOVER_PLUGINS ${pkgs.linkFarm "qlover-plugins" plugins}
      '';
}
