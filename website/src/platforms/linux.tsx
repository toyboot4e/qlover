import type { ReactElement } from "react";
import { allowHid, allowTyping, linux, openOnLinux } from "../install.ts";
import { WaylandDesktop, X11Desktop } from "../tour/linux.tsx";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";
import { WithCommands } from "../tour/WithCommands.tsx";

const first: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: (
      <>
        <p>Run these commands in a terminal to install Qlover.</p>
        <p>
          <small>
            Qlover needs glibc 2.36 or later and <code>libxkbcommon</code>.
          </small>
        </p>
      </>
    ),
    commands: linux,
  },
  {
    scene: "open",
    title: "Open",
    text: <p>Run this command the first time. Later, open Qlover from your applications.</p>,
    commands: [openOnLinux],
  },
  {
    scene: "defaults",
    title: "Add steno systems",
    text: (
      <p>
        Click Install in the Qlover window. Qlover needs <code>git</code> to download the systems.
      </p>
    ),
  },
];

const last: readonly Step[] = [
  {
    scene: "system",
    title: "Select your system",
    text: <p>Choose a steno system, such as Lapwing, in Settings → Profiles → System.</p>,
  },
  {
    scene: "hello",
    title: "Say hello",
    text: (
      <p>
        Qlover is ready to write in any app. You can also{" "}
        <a href="/hardware/steno-keyboards/">find a steno keyboard</a>.
      </p>
    ),
  },
];

const hid: Step = {
  scene: "hid",
  title: "Allow keyboard access",
  text: (
    <>
      <p>If you have a Plover HID keyboard, run the command that Qlover shows.</p>
      <WithCommands>
        <p>
          <small>The command below lets your programs use every HID device instead.</small>
        </p>
      </WithCommands>
    </>
  ),
  commands: allowHid,
};

const typing: Step = {
  scene: "permission",
  title: "Allow typing into apps",
  text: <p>Run the command that Qlover shows, because Wayland needs a permission for typing.</p>,
  commands: allowTyping,
};

export function LinuxX11(): ReactElement {
  return <Tour desktop={<X11Desktop />} steps={[...first, hid, ...last]} />;
}

export function LinuxWayland(): ReactElement {
  return <Tour desktop={<WaylandDesktop />} steps={[...first, typing, hid, ...last]} />;
}
