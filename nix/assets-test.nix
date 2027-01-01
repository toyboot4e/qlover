# Checks that desktops find the program and its icon, with and without plugins.
{
  pkgs,
  package,
  withPlugins,
  plugin,
}:
let
  inherit (pkgs) lib;
  inherit (pkgs.stdenv.hostPlatform) isDarwin;
  packages = [
    package
    (withPlugins pkgs package { test = plugin; })
  ];
  check =
    if isDarwin then
      package: ''
        contents=${package}/Applications/Qlover.app/Contents
        plutil -lint $contents/Info.plist
        icns2png -l $contents/Resources/qlover.icns | grep 1024x1024
        test "$(readlink -f $contents/MacOS/qlover)" = ${package}/bin/qlover
        test -x $contents/MacOS/qlover
        # A script would get its permissions as the shell.
        test "$(head -c 2 $contents/MacOS/qlover)" != '#!'
      ''
    else
      package: ''
        desktop-file-validate ${package}/share/applications/qlover.desktop
        grep -x Icon=qlover ${package}/share/applications/qlover.desktop
        test -s ${package}/share/icons/hicolor/256x256/apps/qlover.png
        test -s ${package}/share/icons/hicolor/scalable/apps/qlover.svg
        # Without a compositor, it still writes its desktop entry before it fails.
        export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
        WAYLAND_DISPLAY=none XDG_DATA_DIRS=/none timeout 30 ${package}/bin/qlover || true
        grep -xF 'Exec="${package}/bin/qlover"' $HOME/.local/share/applications/qlover.desktop
      '';
in
pkgs.runCommand "assets" {
  nativeBuildInputs =
    if isDarwin then
      [
        pkgs.libicns
        pkgs.xcbuild
      ]
    else
      [ pkgs.desktop-file-utils ];
} (lib.concatMapStrings check packages + "touch $out")
