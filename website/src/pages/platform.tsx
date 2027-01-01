import type { ReactElement, ReactNode } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Platforms } from "../components/Platforms.tsx";
import { Prose } from "../components/Prose.tsx";
import { linux, windows } from "../install.ts";
import { site } from "../site.ts";

interface PlatformPageProps {
  readonly name: string;
  readonly path: string;
  readonly children: ReactNode;
}

function PlatformPage({ name, path, children }: PlatformPageProps): ReactElement {
  return (
    <Layout title={name} description={`Install Qlover on ${name}.`} path={path}>
      <Platforms path={path} />
      <Prose>{children}</Prose>
    </Layout>
  );
}

function AddSystems(): ReactElement {
  return (
    <>
      <h2>Add steno systems</h2>
      <p>
        Click Install in the window of Qlover. This needs <code>git</code>.
      </p>
    </>
  );
}

function PickSystem(): ReactElement {
  return (
    <>
      <h2>Select your system</h2>
      <p>
        In Settings → Profiles → System, such as Lapwing. No Plover HID keyboard? Turn on yours at
        the top of the window.
      </p>
      <p>
        Then <a href="/docs/configuration/">add your dictionaries</a>.
      </p>
    </>
  );
}

function InstallOnLinux(): ReactElement {
  return (
    <>
      <h2>Download</h2>
      <p>
        With glibc 2.36 or later and <code>libxkbcommon</code>:
      </p>
      <CodeBlock lines={linux} />
      <h2>Open</h2>
      <p>
        Run <code>qlover</code>, with <code>~/.local/bin</code> in your <code>PATH</code>.
      </p>
      <AddSystems />
    </>
  );
}

export function Windows(): ReactElement {
  return (
    <PlatformPage name="Windows" path="/windows/">
      <h2>Download</h2>
      <p>On Windows 10 or later, in PowerShell:</p>
      <CodeBlock lines={windows} />
      <h2>Open</h2>
      <p>
        Open <code>qlover.exe</code> in <code>%LOCALAPPDATA%\Programs\Qlover</code>.
      </p>
      <AddSystems />
      <PickSystem />
    </PlatformPage>
  );
}

export function LinuxX11(): ReactElement {
  return (
    <PlatformPage name="Linux (X11)" path="/linux-x11/">
      <InstallOnLinux />
      <PickSystem />
    </PlatformPage>
  );
}

export function LinuxWayland(): ReactElement {
  return (
    <PlatformPage name="Linux (Wayland)" path="/linux-wayland/">
      <InstallOnLinux />
      <h2>Let it type</h2>
      <p>
        Qlover needs write access to <code>/dev/uinput</code>. It shows a command that grants it.
      </p>
      <PickSystem />
    </PlatformPage>
  );
}

export function Nix(): ReactElement {
  return (
    <PlatformPage name="Nix" path="/nix/">
      <h2>Run</h2>
      <p>
        Without installing it, and with the steno systems of{" "}
        <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a>:
      </p>
      <CodeBlock lines={["nix run github:toyboot4e/qlover#with-defaults"]} />
      <p>
        See <a href={`${site.repository}/blob/main/docs/nix.md`}>the Nix guide</a> to install it,
        also with Home Manager.
      </p>
      <PickSystem />
    </PlatformPage>
  );
}

export function Cargo(): ReactElement {
  return (
    <PlatformPage name="Cargo" path="/cargo/">
      <h2>Build</h2>
      <p>
        With <a href="https://rustup.rs">Rust</a>, and on Linux the development files of{" "}
        <code>libxkbcommon</code>:
      </p>
      <CodeBlock lines={[`cargo install --locked --git ${site.repository} qlover-app`]} />
      <h2>Open</h2>
      <p>
        Run <code>qlover</code>.
      </p>
      <AddSystems />
      <PickSystem />
    </PlatformPage>
  );
}
