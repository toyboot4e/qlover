import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Platforms } from "../components/Platforms.tsx";
import { openOnWindows, windows } from "../install.ts";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";
import { WindowsDesktop } from "../tour/windows.tsx";

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Copy the commands below the desktop into PowerShell, on Windows 10 or later.</p>,
    commands: windows,
  },
  {
    scene: "open",
    title: "Open",
    text: <p>In Explorer, or with the command below the desktop.</p>,
    commands: openOnWindows,
  },
  {
    scene: "defaults",
    title: "Add steno systems",
    text: (
      <p>
        Needs <a href="https://gitforwindows.org">Git</a>.
      </p>
    ),
  },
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

export function Windows(): ReactElement {
  return (
    <Layout title="Windows" description="Install Qlover on Windows." path="/windows/">
      <Platforms path="/windows/" />
      <Tour desktop={<WindowsDesktop />} steps={steps} lang="powershell" />
    </Layout>
  );
}
