import type { ReactElement, ReactNode } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import { Layout } from "../components/Layout.tsx";
import { macos } from "../install.ts";
import { site } from "../site.ts";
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
        <CodeBlock lines={macos} />
        <p>
          <a href="/download/">Windows or Linux?</a>
        </p>
      </>
    ),
  },
  { scene: "open", title: "Open", text: <p>In Applications.</p> },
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
    title: "Pick Lapwing",
    text: <p>No Plover HID keyboard? Turn on yours at the top.</p>,
  },
  {
    scene: "hello",
    title: "Say hello",
    text: (
      <>
        <p>
          <code>KPA</code> <code>H-L</code> <code>KW-BG</code> <code>WORLD</code> <code>TP-BG</code>
        </p>
        <p>
          <a href="/docs/configuration/">Add your dictionaries</a>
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
          {steps.map((step, index) => (
            <li key={step.scene} id={step.scene} className={styles.step} data-step={step.scene}>
              <div className={styles.text} data-text="">
                <div className={styles.heading}>
                  <h2>{step.title}</h2>
                  <span className={styles.number}>
                    {index + 1}/{steps.length}
                    {index === 0 && " · scroll ↓"}
                  </span>
                </div>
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
