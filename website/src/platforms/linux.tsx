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
        <p>Run these commands in a terminal.</p>
        <p>
          <small>
            Needs glibc 2.36 or later and <code>libxkbcommon</code>.
          </small>
        </p>
      </>
    ),
    commands: linux,
  },
  {
    scene: "open",
    title: "Open",
    text: <p>Run this command. Later, open Qlover from your applications.</p>,
    commands: [openOnLinux],
  },
  {
    scene: "defaults",
    title: "Add steno systems",
    text: (
      <p>
        Needs <code>git</code>.
      </p>
    ),
  },
];

const last: readonly Step[] = [
  {
    scene: "system",
    title: "Select your system",
    text: <p>Such as Lapwing.</p>,
  },
  {
    scene: "hello",
    title: "Say hello",
    text: (
      <p>
        Qlover is ready. <a href="/hardware/steno-keyboards/">Find a steno keyboard</a> for you.
      </p>
    ),
  },
];

const hid: Step = {
  scene: "hid",
  title: "Allow Qlover to read your keyboard",
  text: (
    <>
      <p>Only for Plover HID: run the command that Qlover shows.</p>
      <WithCommands>
        <p>
          <small>Or this one, which opens every HID device to your programs.</small>
        </p>
      </WithCommands>
    </>
  ),
  commands: allowHid,
};

const typing: Step = {
  scene: "permission",
  title: "Allow Qlover to type",
  text: <p>Run the command that Qlover shows.</p>,
  commands: allowTyping,
};

export function LinuxX11(): ReactElement {
  return <Tour desktop={<X11Desktop />} steps={[...first, hid, ...last]} />;
}

export function LinuxWayland(): ReactElement {
  return <Tour desktop={<WaylandDesktop />} steps={[...first, typing, hid, ...last]} />;
}
