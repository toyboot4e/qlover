{ lib }:
let
  # Builds the folder of a plugin with the sources that its `plugin.toml` pins, as `qlover plugin fetch` gets them. Of
  # the optional ones, it has those that are `chosen`.
  withSources =
    pkgs: name: src: chosen:
    let
      all = (fromTOML (builtins.readFile (src + "/plugin.toml"))).sources or { };
      unknown = lib.subtractLists (lib.attrNames all) chosen;
      sources =
        lib.throwIf (unknown != [ ]) "plugin ${name} has no source ${lib.concatStringsSep ", " unknown}"
          (
            lib.filterAttrs (
              source:
              {
                optional ? false,
                ...
              }:
              !optional || lib.elem source chosen
            ) all
          );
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
in
{
  # Wraps a package of qlover to find plugins, given by their names: folders, packages that have the sources already, or
  # `{ src, sources }` with a folder and the names of its optional sources to have.
  withPlugins =
    pkgs: package: plugins:
    let
      folders = lib.mapAttrs (
        name: plugin:
        if lib.isDerivation plugin then
          plugin
        # A flake input is a set with an `outPath`.
        else if lib.isAttrs plugin && !(plugin ? outPath) then
          withSources pkgs name plugin.src (plugin.sources or [ ])
        else
          withSources pkgs name plugin [ ]
      ) plugins;
    in
    pkgs.runCommand "${package.pname}-with-plugins"
      {
        # macOS asks for permissions in the name of the program that the application started as, which is the shell if the
        # wrapper is a script.
        nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
        meta = { inherit (package.meta) description mainProgram; };
      }
      ''
        # Entries that start Qlover later have to start the wrapper, which it knows only by this name.
        makeWrapper ${lib.getExe package} $out/bin/qlover \
          --inherit-argv0 \
          --set-default QLOVER_PLUGINS ${pkgs.linkFarm "qlover-plugins" folders}
        if [ -d ${package}/share ]; then
          ln -s ${package}/share $out/share
        fi
        # The application has to start the wrapper, or it would not find the plugins.
        if [ -d ${package}/Applications ]; then
          contents=$out/Applications/Qlover.app/Contents
          mkdir -p $contents/MacOS
          cp -r ${package}/Applications/Qlover.app/Contents/{Info.plist,Resources} $contents
          ln -s $out/bin/qlover $contents/MacOS/qlover
        fi
      '';
}
