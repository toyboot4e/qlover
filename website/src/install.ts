import { site } from "./site.ts";

const latest = `${site.repository}/releases/latest/download`;

export const macos: readonly string[] = [
  "curl -fL -o /tmp/qlover.zip \\",
  `  ${latest}/Qlover-macos.zip &&`,
  "  ditto -x -k /tmp/qlover.zip /Applications",
];

export const windows: readonly string[] = [
  '$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "aarch64" } else { "x86_64" }',
  'curl.exe -fL -o "$env:TEMP\\qlover.zip" `',
  `  "${latest}/Qlover-windows-$arch.zip"`,
  '$folder = Join-Path $env:LOCALAPPDATA "Programs\\Qlover"',
  'Expand-Archive -Force "$env:TEMP\\qlover.zip" $folder',
];

export const linux: readonly string[] = [
  "mkdir -p ~/.local/opt ~/.local/bin",
  `curl -fL "${latest}/Qlover-linux-$(uname -m).tar.gz" |`,
  "  tar -xz -C ~/.local/opt &&",
  "  ln -sf ~/.local/opt/qlover/qlover ~/.local/bin/qlover",
];
