import type { ReactElement } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import { site } from "../site.ts";

const latest = `${site.repository}/releases/latest/download`;

const shellVersion = [
  `url=${latest}`,
  `version=$(curl -fsSL "$url/latest.json" | sed -n 's/.*"version": "\\(.*\\)".*/\\1/p')`,
];

const macos = [
  ...shellVersion,
  'curl -fL -o /tmp/qlover.zip "$url/Qlover-$version-macos.zip" &&',
  "  ditto -x -k /tmp/qlover.zip /Applications",
];

const windows = [
  `$url = "${latest}"`,
  '$version = (curl.exe -fsSL "$url/latest.json" | ConvertFrom-Json).version',
  '$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "aarch64" } else { "x86_64" }',
  'curl.exe -fL -o "$env:TEMP\\qlover.zip" "$url/Qlover-$version-windows-$arch.zip"',
  '$folder = Join-Path $env:LOCALAPPDATA "Programs\\Qlover"',
  'Expand-Archive -Force "$env:TEMP\\qlover.zip" $folder',
];

const linux = [
  ...shellVersion,
  "mkdir -p ~/.local/opt ~/.local/bin",
  'curl -fL "$url/Qlover-$version-linux-$(uname -m).tar.gz" | tar -xz -C ~/.local/opt &&',
  "  ln -sf ~/.local/opt/qlover/qlover ~/.local/bin/qlover",
];

export function Download(): ReactElement {
  return (
    <Layout title="Download" description="Install Qlover." path="/download/">
      <Prose>
        <h1>Download</h1>
        <p>
          Install the latest release with the commands for your platform, or get it from the{" "}
          <a href={`${site.repository}/releases/latest`}>releases page</a>. This Qlover tells you of
          new versions, and updates itself once you confirm.
        </p>
        <h2 id="macos">macOS</h2>
        <p>On macOS 11 or later, in a terminal:</p>
        <CodeBlock lines={macos} />
        <p>
          If you download it with a browser instead, move Qlover to the Applications folder and open
          it once. Then click Open Anyway in System Settings → Privacy &amp; Security.
        </p>
        <h2 id="windows">Windows</h2>
        <p>On Windows 10 or later, in PowerShell:</p>
        <CodeBlock lines={windows} />
        <p>
          Then open <code>qlover.exe</code> in <code>%LOCALAPPDATA%\Programs\Qlover</code>.
        </p>
        <h2 id="linux">Linux</h2>
        <p>
          With glibc 2.36 or later and <code>libxkbcommon</code>:
        </p>
        <CodeBlock lines={linux} />
        <p>
          Then run <code>qlover</code>, with <code>~/.local/bin</code> in your <code>PATH</code>.
        </p>
        <h2 id="homebrew">Homebrew</h2>
        <p>On macOS:</p>
        <CodeBlock lines={["brew install --cask toyboot4e/tap/qlover"]} />
        <h2 id="nix">Nix</h2>
        <p>
          Run Qlover without installing it, with the steno systems of{" "}
          <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a>:
        </p>
        <CodeBlock lines={["nix run github:toyboot4e/qlover#with-defaults"]} />
        <p>
          See <a href={`${site.repository}/blob/main/docs/nix.md`}>the Nix guide</a> to install it,
          also with Home Manager.
        </p>
        <h2 id="cargo">Cargo</h2>
        <p>
          Build it from source with <a href="https://rustup.rs">Rust</a>. On Linux, this needs the
          development files of <code>libxkbcommon</code>.
        </p>
        <CodeBlock lines={[`cargo install --locked --git ${site.repository} qlover-app`]} />
        <p>
          Next, see <a href="/docs/getting-started/">Getting started</a>.
        </p>
      </Prose>
    </Layout>
  );
}
