import { site } from "./site.ts";

const latest = `${site.repository}/releases/latest/download`;

// biome-ignore lint/security/noSecrets: it is a path
const windowsFolder = "$env:LOCALAPPDATA\\Programs\\Qlover";

export const macos: readonly string[] = [
  "curl -fL -o /tmp/qlover.zip \\",
  `  ${latest}/Qlover-macos.zip &&`,
  "  ditto -x -k /tmp/qlover.zip /Applications",
];

export const windows: readonly string[] = [
  '$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") {',
  '  "aarch64" } else { "x86_64" }',
  'curl.exe -fL -o "$env:TEMP\\qlover.zip" `',
  `  "${latest}/Qlover-windows-$arch.zip"`,
  `Expand-Archive -Force "$env:TEMP\\qlover.zip" "${windowsFolder}"`,
];

export const openOnWindows: readonly string[] = [`start "${windowsFolder}\\qlover.exe"`];

export const linux: readonly string[] = [
  "mkdir -p ~/.local/opt ~/.local/bin && curl -fL \\",
  `  ${latest}/Qlover-linux-$(uname -m).tar.gz |`,
  "  tar -xz -C ~/.local/opt &&",
  "  ln -sf ~/.local/opt/qlover/qlover ~/.local/bin/qlover",
];

export const openOnLinux = "~/.local/bin/qlover";

/** Lets Qlover type on Wayland. */
export const allowTyping: readonly string[] = [
  "sudo modprobe uinput &&",
  `  echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' |`,
  "  sudo tee /etc/udev/rules.d/70-qlover-uinput.rules &&",
  "  sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=misc",
];

/** Lets Qlover read Plover HID keyboards, as every other HID device. */
export const allowHid: readonly string[] = [
  `echo 'KERNEL=="hidraw*", SUBSYSTEM=="hidraw", TAG+="uaccess"' |`,
  "  sudo tee /etc/udev/rules.d/70-qlover-hidraw.rules &&",
  "  sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw",
];
