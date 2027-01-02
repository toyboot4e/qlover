import type { ReactElement } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Prose } from "../components/Prose.tsx";
import { homeManager, nixInputs, nixosUdev } from "../nix.ts";

function AddSystems(): ReactElement {
  return (
    <>
      <h2>Add steno systems</h2>
      <p>
        Click Install in the Qlover window. Qlover needs <code>git</code> to download the systems.
      </p>
    </>
  );
}

function PickSystem(): ReactElement {
  return (
    <>
      <h2>Select your system</h2>
      <p>Choose a steno system, such as Lapwing, in Settings → Profiles → System.</p>
    </>
  );
}

export function Nix(): ReactElement {
  return (
    <Prose>
      <h2>Try</h2>
      <p>
        If you have <a href="https://nixos.org/">Nix</a>, you can run Qlover without installing it.
        This command includes the steno systems of{" "}
        <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a>:
      </p>
      <CodeBlock lines={["nix run github:toyboot4e/qlover#with-defaults"]} />
      <h2>Install with Home Manager</h2>
      <p>Add these inputs to your flake:</p>
      <CodeBlock lines={nixInputs} lang="nix" />
      <p>
        Then import the Home Manager module of Qlover. It needs <code>inputs</code> in{" "}
        <code>extraSpecialArgs</code>:
      </p>
      <CodeBlock lines={homeManager} lang="nix" />
      <p>
        <a href="/docs/nix/">The Nix guide</a> tells how to add other plugins, and how to install
        Qlover without Home Manager.
      </p>
      <h2>Allow typing into apps</h2>
      <h3>On NixOS</h3>
      <p>
        Add these udev rules to your NixOS configuration. The <code>uinput</code> rule lets Qlover
        type into apps on Wayland, and the <code>hidraw</code> rule lets it read Plover HID
        keyboards.
      </p>
      <CodeBlock lines={nixosUdev} lang="nix" />
      <p>
        Run <code>nixos-rebuild switch</code>, then plug the keyboard in again.
      </p>
      <p>
        The <code>hidraw</code> rule lets all your programs use every HID device.{" "}
        <a href="/docs/trouble_shooting/#permissions-on-nixos">The permissions on NixOS</a> tell how
        to allow only one device, and how to allow other kinds of devices.
      </p>
      <h3>On macOS, with or without nix-darwin</h3>
      <p>
        You have to allow Qlover by hand, because Nix cannot do it for you. In System Settings →
        Privacy &amp; Security → System &amp; App Protection Override, add Qlover with the plus
        button and choose Override System Protections.
      </p>
      <p>
        The name of this setting differs on older versions of macOS, as{" "}
        <a href="/docs/trouble_shooting/#permissions-on-macos">the permissions on macOS</a> explain.
      </p>
      <PickSystem />
    </Prose>
  );
}

export function Cargo(): ReactElement {
  return (
    <Prose>
      <h2>Build</h2>
      <p>
        You need <a href="https://rustup.rs">Rust</a> to build Qlover. On Linux, you also need the
        development files of <code>libxkbcommon</code>.
      </p>
      <CodeBlock lines={["cargo install --locked qlover-app"]} />
      <h2>Open</h2>
      <p>
        Run <code>qlover</code> to open the window.
      </p>
      <AddSystems />
      <PickSystem />
    </Prose>
  );
}
