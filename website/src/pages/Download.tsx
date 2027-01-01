import type { ReactElement, ReactNode } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import { site } from "../site.ts";
import { Desktop } from "../tour/Desktop.tsx";
import styles from "./Download.module.css";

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

interface Step {
  /** The name of its scene on the desktop. */
  readonly scene: string;
  readonly title: string;
  readonly text: ReactNode;
}

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: (
      <>
        <p>On macOS 11 or later, paste this into a terminal:</p>
        <CodeBlock lines={macos} />
        <p>
          For Windows and Linux, see <a href="#other-platforms">below</a>. The other steps are the
          same.
        </p>
      </>
    ),
  },
  {
    scene: "open",
    title: "Open Qlover",
    text: <p>It is in the Applications folder.</p>,
  },
  {
    scene: "defaults",
    title: "Install qlover-defaults",
    text: (
      <p>
        Qlover comes without steno systems.{" "}
        <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a> has Lapwing,
        English Stenotype, Pinchord, Mejiro and more. Installing it needs <code>git</code>.
      </p>
    ),
  },
  {
    scene: "permission",
    title: "Let Qlover type",
    text: (
      <p>
        macOS asks for the Accessibility permission, without which Qlover cannot type into other
        windows. Windows needs none, and on Linux, Qlover tells which ones it lacks.
      </p>
    ),
  },
  {
    scene: "system",
    title: "Choose Lapwing",
    text: (
      <p>
        Pick the system that you write with in Settings → Profiles. Plover HID keyboards work once
        they are plugged in. For a Gemini PR or an ordinary keyboard, turn it on in the list of the
        devices at the top.
      </p>
    ),
  },
  {
    scene: "hello",
    title: "Say hello",
    text: (
      <>
        <p>
          Focus any window and stroke <code>KPA</code>, <code>H-L</code>, <code>KW-BG</code>,{" "}
          <code>WORLD</code> and <code>TP-BG</code>.
        </p>
        <p>
          Next, <a href="/docs/configuration/">add dictionaries of your own</a>.
        </p>
      </>
    ),
  },
];

export function Download(): ReactElement {
  return (
    <Layout title="Get started" description="Install Qlover and write with it." path="/download/">
      <div className={styles.tour}>
        <div className={styles.stage}>
          <Desktop commands={macos} />
        </div>
        <div>
          <h1>Get started</h1>
          <ol className={styles.steps}>
            {steps.map((step, index) => (
              <li key={step.scene} className={styles.step} data-step={step.scene}>
                <div className={styles.text}>
                  <span className={styles.number}>
                    {index + 1}/{steps.length}
                  </span>
                  <h2>{step.title}</h2>
                  {step.text}
                </div>
              </li>
            ))}
          </ol>
        </div>
      </div>
      <Prose>
        <h2 id="other-platforms">Other ways to install</h2>
        <p>
          Every version is on the <a href={`${site.repository}/releases/latest`}>releases page</a>.
          Qlover from there or from the commands above and for Windows and Linux tells you of new
          versions, and updates itself once you confirm. If a browser downloaded it on macOS, open
          it once, then click Open Anyway in System Settings → Privacy &amp; Security.
        </p>
        <h3 id="windows">Windows</h3>
        <p>On Windows 10 or later, in PowerShell:</p>
        <CodeBlock lines={windows} />
        <p>
          Then open <code>qlover.exe</code> in <code>%LOCALAPPDATA%\Programs\Qlover</code>.
        </p>
        <h3 id="linux">Linux</h3>
        <p>
          With glibc 2.36 or later and <code>libxkbcommon</code>:
        </p>
        <CodeBlock lines={linux} />
        <p>
          Then run <code>qlover</code>, with <code>~/.local/bin</code> in your <code>PATH</code>.
        </p>
        <h3 id="nix">Nix</h3>
        <p>
          Run Qlover without installing it, with the steno systems of{" "}
          <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a>:
        </p>
        <CodeBlock lines={["nix run github:toyboot4e/qlover#with-defaults"]} />
        <p>
          See <a href={`${site.repository}/blob/main/docs/nix.md`}>the Nix guide</a> to install it,
          also with Home Manager.
        </p>
        <h3 id="cargo">Cargo</h3>
        <p>
          Build it from source with <a href="https://rustup.rs">Rust</a>. On Linux, this needs the
          development files of <code>libxkbcommon</code>.
        </p>
        <CodeBlock lines={[`cargo install --locked --git ${site.repository} qlover-app`]} />
      </Prose>
      <script src="/tour.js" defer={true} />
    </Layout>
  );
}
