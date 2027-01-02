import type { ReactElement } from "react";
import { openOnWindows, windows } from "../install.ts";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";
import { WindowsDesktop } from "../tour/windows.tsx";

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Run these commands in PowerShell, on Windows 10 or later.</p>,
    commands: windows,
  },
  {
    scene: "open",
    title: "Open",
    text: <p>Open Qlover in Explorer.</p>,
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

export function Windows(): ReactElement {
  return <Tour desktop={<WindowsDesktop />} steps={steps} lang="powershell" />;
}
