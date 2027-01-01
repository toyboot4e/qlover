import { site } from "./site.ts";

const latest = `${site.repository}/releases/latest/download`;

const shellVersion = [
  `url=${latest}`,
  `version=$(curl -fsSL "$url/latest.json" | sed -n 's/.*"version": "\\(.*\\)".*/\\1/p')`,
];

export const macos: readonly string[] = [
  ...shellVersion,
  'curl -fL -o /tmp/qlover.zip "$url/Qlover-$version-macos.zip" &&',
  "  ditto -x -k /tmp/qlover.zip /Applications",
];

export const windows: readonly string[] = [
  `$url = "${latest}"`,
  '$version = (curl.exe -fsSL "$url/latest.json" | ConvertFrom-Json).version',
  '$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "aarch64" } else { "x86_64" }',
  'curl.exe -fL -o "$env:TEMP\\qlover.zip" "$url/Qlover-$version-windows-$arch.zip"',
  '$folder = Join-Path $env:LOCALAPPDATA "Programs\\Qlover"',
  'Expand-Archive -Force "$env:TEMP\\qlover.zip" $folder',
];

export const linux: readonly string[] = [
  ...shellVersion,
  "mkdir -p ~/.local/opt ~/.local/bin",
  'curl -fL "$url/Qlover-$version-linux-$(uname -m).tar.gz" | tar -xz -C ~/.local/opt &&',
  "  ln -sf ~/.local/opt/qlover/qlover ~/.local/bin/qlover",
];
