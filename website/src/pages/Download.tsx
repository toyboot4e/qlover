import type { ReactElement } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import { linux, macos, windows } from "../install.ts";
import { site } from "../site.ts";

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
          Next, see the <a href="/#defaults">first steps</a>.
        </p>
      </Prose>
    </Layout>
  );
}
