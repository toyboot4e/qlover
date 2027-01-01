import type { ReactElement, ReactNode } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { Platforms } from "../components/Platforms.tsx";
import { macos } from "../install.ts";
import { site } from "../site.ts";
import { Desktop } from "../tour/Desktop.tsx";
import { flag } from "../tour/flag.ts";
import styles from "./Home.module.css";

interface Step {
  /** The name of its scene on the desktop. */
  readonly scene: string;
  readonly title: string;
  readonly text: ReactNode;
}

const steps: readonly Step[] = [
  {
    scene: "download",
    title: "Download",
    text: <p>Copy the commands below the desktop into Terminal.</p>,
  },
  {
    scene: "open",
    title: "Open",
    text: (
      <>
        <p>In Applications, or with the command below the desktop.</p>
        <p>
          <small>
            Downloaded with a browser? Click Open Anyway in System Settings → Privacy &amp;
            Security.
          </small>
        </p>
      </>
    ),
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
  { scene: "permission", title: "Let it type", text: <p>Allow Qlover in Accessibility.</p> },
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
    text: (
      <p>
        <a href="/docs/configuration/">Add your dictionaries</a>
      </p>
    ),
  },
];

/** Tells of the step that replaces the text once scrolled further. */
function Next({ step }: { readonly step: Step | undefined }): ReactElement | undefined {
  if (step === undefined) {
    return undefined;
  }
  return (
    <p className={styles.next} aria-hidden="true">
      Next: {step.title} ↓
    </p>
  );
}

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <Platforms path="/" />
      <div className={styles.tour}>
        <div className={styles.stage}>
          <Desktop commands={macos} />
          <div className={styles.bar}>
            <div className={styles.commands} data-bar="download" data-on="">
              <CodeBlock lines={macos} />
            </div>
            <div className={styles.commands} data-bar="open">
              <CodeBlock lines={["open /Applications/Qlover.app"]} />
            </div>
          </div>
        </div>
        <div className={styles.story}>
          <ol className={styles.texts} data-texts="">
            {steps.map((step, index) => (
              <li
                key={step.scene}
                className={styles.text}
                data-text={step.scene}
                data-active={flag(index === 0)}
              >
                <span className={styles.number}>
                  {index + 1}/{steps.length}
                  {index === 0 && " · scroll ↓"}
                </span>
                <h2>{step.title}</h2>
                {step.text}
                <Next step={steps[index + 1]} />
              </li>
            ))}
          </ol>
          <div className={styles.track}>
            {steps.map(({ scene }) => (
              <div key={scene} id={scene} className={styles.part} data-step={scene} />
            ))}
          </div>
        </div>
      </div>
      <script src="/tour.js" defer={true} />
    </Layout>
  );
}
