import type { ReactElement } from "react";
import { macos } from "../install.ts";
import { MacDesktop } from "../tour/macos.tsx";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";

/** Opens the page of System Settings that has the button to open a blocked application. */
const privacySettings = "x-apple.systempreferences:com.apple.preference.security?Security";

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Run these commands in Terminal to install Qlover.</p>,
    commands: macos,
  },
  {
    scene: "open",
    title: "Open",
    text: (
      <>
        <p>Open Qlover from the Applications folder.</p>
        <p>
          <small>
            If macOS blocks Qlover, allow it in <a href={privacySettings}>Privacy &amp; Security</a>
            .
          </small>
        </p>
      </>
    ),
    commands: ["open /Applications/Qlover.app"],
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
  {
    scene: "permission",
    title: "Allow typing into apps",
    text: (
      <>
        <p>
          In System Settings, add Qlover with <b>+</b> and choose Override System Protections.
        </p>
      </>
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

export function MacOs(): ReactElement {
  return <Tour desktop={<MacDesktop />} steps={steps} />;
}
