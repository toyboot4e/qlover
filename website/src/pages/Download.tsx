import type { ReactElement } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import { site } from "../site.ts";

export function Download(): ReactElement {
  return (
    <Layout title="Download" description="Install Qlover." path="/download/">
      <Prose>
        <h1>Download</h1>
        <p>
          There are no prebuilt binaries yet. They will be published on the{" "}
          <a href={`${site.repository}/releases`}>releases page</a>.
        </p>
        <h2>Nix</h2>
        <p>Run the GUI or the terminal frontend without installing:</p>
        <CodeBlock
          lines={["nix run github:toyboot4e/qlover", "nix run github:toyboot4e/qlover#qlover-tui"]}
        />
        <h2>From source</h2>
        <p>
          With <a href="https://rustup.rs">rustup</a>, which installs the toolchain the repository
          asks for:
        </p>
        <CodeBlock
          lines={[
            `git clone ${site.repository}`,
            "cd qlover",
            "cargo build --release -p qlover-app",
          ]}
        />
        <p>
          The binary is written to <code>target/release/qlover</code>. <code>qlover tui</code> runs
          it in the terminal, and <code>--no-default-features</code> builds it without the GUI. On
          Linux, building needs <code>libxkbcommon</code>.
        </p>
        <p>
          Next, see <a href="/docs/getting-started/">Getting started</a>.
        </p>
      </Prose>
    </Layout>
  );
}
