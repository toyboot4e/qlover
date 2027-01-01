export const nixInputs: readonly string[] = `{
  inputs.qlover = {
    url = "github:toyboot4e/qlover";
    inputs.nixpkgs.follows = "nixpkgs";
    inputs.qlover-defaults.follows = "qlover-defaults";
  };
  inputs.qlover-defaults = {
    url = "github:toyboot4e/qlover-defaults";
    flake = false;
  };
}`.split("\n");

export const homeManager: readonly string[] = `{ inputs, ... }:
{
  imports = [ inputs.qlover.homeModules.default ];

  programs.qlover = {
    enable = true;
    plugins = { inherit (inputs) qlover-defaults; };
  };
}`.split("\n");

export const nixosUdev: readonly string[] = `{ pkgs, ... }:
{
  boot.kernelModules = [ "uinput" ];

  services.udev.packages = [
    (pkgs.writeTextDir "lib/udev/rules.d/70-qlover.rules" ''
      KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"
      KERNEL=="hidraw*", ATTRS{idVendor}=="<vendor>", ATTRS{idProduct}=="<product>", TAG+="uaccess"
    '')
  ];
}`.split("\n");
