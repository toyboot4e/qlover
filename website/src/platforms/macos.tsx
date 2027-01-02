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
    text: <p>Run these commands in Terminal.</p>,
    commands: macos,
  },
  {
    scene: "open",
    title: "Open",
    text: (
      <>
        <p>Open Qlover in Applications.</p>
        <p>
          <small>
            Blocked? Allow it in <a href={privacySettings}>Privacy &amp; Security</a>.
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
        Needs <code>git</code>.
      </p>
    ),
  },
  {
    scene: "permission",
    title: "Allow typing into apps",
    text: (
      <>
        <p>
          Add Qlover with <b>+</b> and choose Override System Protections.
        </p>
      </>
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

export function MacOs(): ReactElement {
  return <Tour desktop={<MacDesktop />} steps={steps} />;
}
