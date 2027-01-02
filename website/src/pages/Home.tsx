import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { PaperTape } from "../components/PaperTape.tsx";
import { gettingStarted, site } from "../site.ts";
import { Picture, Window } from "../tour/parts.tsx";
import { pictures } from "../tour/pictures.ts";
import { SystemContext } from "../tour/system.ts";
import styles from "./Home.module.css";

/** Qlover on macOS after the strokes of "hello, world", if `just tour` has taken the picture. */
function Screenshot(): ReactElement | null {
  if (!pictures.has("tour/macos/hello-3-light.webp")) {
    return null;
  }
  return (
    <div
      className={styles.screenshot}
      role="img"
      aria-label="The window of Qlover, with a steno keyboard and the last strokes"
    >
      <div className={styles.frame}>
        <SystemContext value="macos">
          <Window className={styles.window}>
            <Picture name="hello-3" />
          </Window>
        </SystemContext>
      </div>
    </div>
  );
}

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <canvas className={styles.ripples} data-ripples="" />
      <div className={styles.page}>
        <div className={styles.intro}>
          <h1>
            Type as you think{" "}
            <span aria-hidden="true" data-think="">
              🧠
            </span>
          </h1>
          <p>
            Qlover is a stenography engine for macOS, Windows and Linux. It types into any app, and
            reads the dictionaries of Plover.
          </p>
          <p className={styles.next}>
            <a href="/demo/">Try it in your browser</a>
            <a href={gettingStarted}>Install Qlover</a>
          </p>
        </div>
        <div className={styles.more}>
          <Screenshot />
        </div>
        <div className={styles.tape}>
          <PaperTape />
        </div>
      </div>
      <script src="/ripple.js" type="module" />
      <script src="/tape.js" defer={true} />
    </Layout>
  );
}
