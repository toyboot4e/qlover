import type { ReactElement } from "react";
import { CodeBlock } from "../components/CodeBlock.tsx";
import type { Language } from "../highlight.ts";
import { flag } from "./flag.ts";
import type { Step } from "./step.ts";
import styles from "./Tour.module.css";

/** How many lines of commands fit below the desktop, unless it gets smaller. */
const shortCommands = 3;

interface TourProps {
  readonly desktop: ReactElement;
  readonly steps: readonly Step[];
  readonly lang?: Language;
}

/** The first steps on a platform, which scrolling plays on a drawn desktop. */
export function Tour({ desktop, steps, lang = "shellscript" }: TourProps): ReactElement {
  const classes = [styles.tour];
  if (steps.some(({ commands = [] }) => commands.length > shortCommands)) {
    classes.push(styles.tall);
  }
  return (
    <div className={classes.join(" ")}>
      <div className={styles.stage}>
        {desktop}
        <div className={styles.bar}>
          {steps.map(
            ({ scene, commands }, index) =>
              commands !== undefined && (
                <div
                  key={scene}
                  className={styles.commands}
                  data-bar={scene}
                  data-on={flag(index === 0)}
                >
                  <CodeBlock lines={commands} lang={lang} />
                </div>
              ),
          )}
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
                {index === 0 && <span className={styles.keys}> or press →</span>}
              </span>
              <h2>{step.title}</h2>
              {step.text}
            </li>
          ))}
        </ol>
        <div className={styles.track}>
          {steps.map(({ scene }) => (
            <div key={scene} id={scene} className={styles.part} data-step={scene} />
          ))}
        </div>
      </div>
      <script src="/tour.js" defer={true} />
    </div>
  );
}
