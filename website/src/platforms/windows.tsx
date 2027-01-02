import type { ReactElement } from "react";
import { openOnWindows, windows } from "../install.ts";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";
import { WindowsDesktop } from "../tour/windows.tsx";

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Run these commands in PowerShell to install Qlover on Windows 10 or later.</p>,
    commands: windows,
  },
  {
    scene: "open",
    title: "Open",
    text: <p>Open Qlover from its folder in Explorer, or run this command.</p>,
    commands: openOnWindows,
  },
  {
    scene: "defaults",
    title: "Add steno systems",
    text: (
      <p>
        Click Install in the Qlover window. Qlover needs <a href="https://gitforwindows.org">Git</a>{" "}
        to download the systems.
      </p>
    ),
  },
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

export function Windows(): ReactElement {
  return <Tour desktop={<WindowsDesktop />} steps={steps} lang="powershell" />;
}
