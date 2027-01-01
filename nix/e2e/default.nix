# Runs the end-to-end tests of the output on Linux, as root on a machine with `/dev/uinput`.
{ pkgs, tests }:
let
  inherit (pkgs) lib;
  ibus = pkgs.ibus-with-plugins.override { plugins = [ pkgs.ibus-engines.mozc ]; };
  python = pkgs.python3.withPackages (ps: [ ps.pygobject3 ]);
  typelibs = with pkgs; [
    at-spi2-core
    gdk-pixbuf
    gobject-introspection
    gtk3
    harfbuzz
    pango.out
  ];
  # `dbus-run-session` looks for its configuration where only NixOS has it.
  dbusRunSession = pkgs.writeShellScriptBin "dbus-run-session" ''
    exec ${pkgs.dbus}/bin/dbus-run-session --config-file=${pkgs.dbus}/share/dbus-1/session.conf "$@"
  '';
  immodules = pkgs.runCommand "immodules.cache" { } ''
    GTK_PATH=${ibus}/lib/gtk-3.0 ${lib.getDev pkgs.gtk3}/bin/gtk-query-immodules-3.0 \
      ${ibus}/lib/gtk-3.0/*/immodules/im-ibus.so > $out
  '';
in
pkgs.writeShellApplication {
  name = "qlover-e2e";
  runtimeInputs = with pkgs; [
    bash
    coreutils
    dbusRunSession
    dbus
    findutils
    foot
    gnugrep
    ibus
    python
    setxkbmap
    sway-unwrapped
    systemd
    util-linux
    xkbcomp
    xvfb-run
  ];
  runtimeEnv = {
    FONTCONFIG_FILE = pkgs.makeFontsConf { fontDirectories = [ pkgs.dejavu_fonts ]; };
    GI_TYPELIB_PATH = lib.makeSearchPath "lib/girepository-1.0" typelibs;
    GTK_IM_MODULE_FILE = immodules;
    QLOVER_TESTS = "${tests}/bin/qlover-tests";
    UDEVD = "${pkgs.systemd}/lib/systemd/systemd-udevd";
    WITH_IME = ../../.github/with-ime.sh;
    WITH_WAYLAND = ../../.github/with-wayland.sh;
  };
  text = builtins.readFile ./run.sh;
}
