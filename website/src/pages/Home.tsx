import type { ReactElement, ReactNode } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { macos } from "../install.ts";
import { firstDoc, site } from "../site.ts";
import { Desktop } from "../tour/Desktop.tsx";
import styles from "./Home.module.css";

const platforms = [
  { name: "macOS", isReady: true },
  { name: "Windows", isReady: false },
  { name: "Linux (X11)", isReady: false },
  { name: "Linux (Wayland)", isReady: false },
  { name: "Nix", isReady: false },
  { name: "Cargo", isReady: false },
] as const;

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
    text: (
      <>
        <p>On macOS 11 or later, paste this into a terminal:</p>
        <CodeBlock lines={macos} />
        <p>
          For Windows and Linux, see <a href="/download/">Download</a>. The other steps are the
          same.
        </p>
      </>
    ),
  },
  {
    scene: "open",
    title: "Open Qlover",
    text: <p>It is in the Applications folder.</p>,
  },
  {
    scene: "defaults",
    title: "Install qlover-defaults",
    text: (
      <p>
        Qlover comes without steno systems.{" "}
        <a href="https://github.com/toyboot4e/qlover-defaults">qlover-defaults</a> has Lapwing,
        English Stenotype, Pinchord, Mejiro and more. Installing it needs <code>git</code>.
      </p>
    ),
  },
  {
    scene: "permission",
    title: "Let Qlover type",
    text: (
      <p>
        macOS asks for the Accessibility permission, without which Qlover cannot type into other
        windows. Windows needs none, and on Linux, Qlover tells which ones it lacks.
      </p>
    ),
  },
  {
    scene: "system",
    title: "Choose Lapwing",
    text: (
      <p>
        Pick the system that you write with in Settings → Profiles. Plover HID keyboards work once
        they are plugged in. For a Gemini PR or an ordinary keyboard, turn it on in the list of the
        devices at the top.
      </p>
    ),
  },
  {
    scene: "hello",
    title: "Say hello",
    text: (
      <>
        <p>
          Focus any window and stroke <code>KPA</code>, <code>H-L</code>, <code>KW-BG</code>,{" "}
          <code>WORLD</code> and <code>TP-BG</code>.
        </p>
        <p>
          Next, <a href="/docs/configuration/">add dictionaries of your own</a>.
        </p>
      </>
    ),
  },
];

function Platforms(): ReactElement {
  return (
    <ul className={styles.platforms} aria-label="Platform of the tour">
      {platforms.map(({ name, isReady }) => (
        <li key={name}>
          <button type="button" aria-pressed={isReady} disabled={!isReady}>
            {name}
            {!isReady && <small> soon</small>}
          </button>
        </li>
      ))}
    </ul>
  );
}

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <div className={styles.tour}>
        <div className={styles.stage}>
          <Platforms />
          <Desktop commands={macos} />
        </div>
        <ol className={styles.steps}>
          <li className={styles.step} data-step="welcome">
            <div className={styles.text} data-text="">
              <h1>{site.name}</h1>
              <p className={styles.tagline}>{site.tagline}</p>
              <p className={styles.actions}>
                <a className={`${styles.button} ${styles.primary}`} href="/download/">
                  Download
                </a>
                <a className={styles.button} href={firstDoc}>
                  Read the docs
                </a>
              </p>
              <p className={styles.number}>Scroll to get started ↓</p>
            </div>
          </li>
          {steps.map((step, index) => (
            <li key={step.scene} id={step.scene} className={styles.step} data-step={step.scene}>
              <div className={styles.text} data-text="">
                <span className={styles.number}>
                  {index + 1}/{steps.length}
                </span>
                <h2>{step.title}</h2>
                {step.text}
              </div>
            </li>
          ))}
        </ol>
      </div>
      <script src="/tour.js" defer={true} />
    </Layout>
  );
}
