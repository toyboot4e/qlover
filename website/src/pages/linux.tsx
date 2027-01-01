import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Platforms } from "../components/Platforms.tsx";
import { allowHid, allowTyping, linux, openOnLinux } from "../install.ts";
import { WaylandDesktop, X11Desktop } from "../tour/linux.tsx";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";

const first: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: (
      <>
        <p>Copy the commands below the desktop into a terminal.</p>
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
    text: <p>With the command below the desktop, or later from your applications.</p>,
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
    text: (
      <>
        <p>Such as Lapwing.</p>
        <p>No Plover HID keyboard? Turn on yours at the top.</p>
      </>
    ),
  },
  {
    scene: "hello",
    title: "Say hello",
    text: <p>It takes four strokes.</p>,
  },
];

const hid: Step = {
  scene: "hid",
  title: "Let it read your keyboard",
  text: (
    <>
      <p>Only for Plover HID: run the command that Qlover shows.</p>
      <p>
        <small>Or the one below the desktop, which opens every HID device to your programs.</small>
      </p>
    </>
  ),
  commands: allowHid,
};

const typing: Step = {
  scene: "permission",
  title: "Let it type",
  text: <p>Run the command that Qlover shows, which is below the desktop too.</p>,
  commands: allowTyping,
};

export function LinuxX11(): ReactElement {
  return (
    <Layout title="Linux (X11)" description="Install Qlover on Linux (X11)." path="/linux-x11/">
      <Platforms path="/linux-x11/" />
      <Tour desktop={<X11Desktop />} steps={[...first, hid, ...last]} />
    </Layout>
  );
}

export function LinuxWayland(): ReactElement {
  return (
    <Layout
      title="Linux (Wayland)"
      description="Install Qlover on Linux (Wayland)."
      path="/linux-wayland/"
    >
      <Platforms path="/linux-wayland/" />
      <Tour desktop={<WaylandDesktop />} steps={[...first, typing, hid, ...last]} />
    </Layout>
  );
}
