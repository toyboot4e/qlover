import type { ReactElement } from "react";
import { macos } from "../install.ts";
import { MacDesktop } from "../tour/macos.tsx";
import type { Step } from "../tour/step.ts";
import { Tour } from "../tour/Tour.tsx";

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Copy the commands below the desktop into Terminal.</p>,
    commands: macos,
  },
  {
    scene: "open",
    title: "Open",
    text: (
      <>
        <p>In Applications, or with the command below the desktop.</p>
        <p>
          <small>Blocked? Allow it in Privacy &amp; Security.</small>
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
    title: "Let it type",
    text: (
      <>
        <p>
          Add Qlover with <b>+</b> and choose Override System Protections.
        </p>
        <p>
          <small>
            Plover HID keyboard not read? Allow Qlover in Input Monitoring too, and open it again.
          </small>
        </p>
      </>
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

export function MacOs(): ReactElement {
  return <Tour desktop={<MacDesktop />} steps={steps} />;
}
