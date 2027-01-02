import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { gettingStarted, site } from "../site.ts";
import { Picture, Window } from "../tour/parts.tsx";
import { pictures } from "../tour/pictures.ts";
import { SystemContext } from "../tour/system.ts";
import styles from "./Home.module.css";

/** Qlover on macOS after the strokes of "hello, world!", if `just tour` has taken the picture. */
function Screenshot(): ReactElement | null {
  if (!pictures.has("tour/macos/hello-4-light.webp")) {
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
            <Picture name="hello-4" />
          </Window>
        </SystemContext>
      </div>
    </div>
  );
}

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <div className={styles.hero}>
        <div>
          <h1>Write whole words at once</h1>
          <p>
            Qlover turns your keyboard into a steno machine: press several keys together, and it
            types the word into any application.
          </p>
          <p className={styles.actions}>
            <a className={styles.primary} href="/demo/">
              Try the demo
            </a>
            <a href={gettingStarted}>Get started</a>
          </p>
        </div>
        <Screenshot />
      </div>
      <ul className={styles.facts}>
        <li>
          <h2>Use the keyboard you have</h2>
          <p>
            Start on an ordinary one, or{" "}
            <a href="/hardware/steno-keyboards/">get a steno keyboard</a>.
          </p>
        </li>
        <li>
          <h2>Bring your dictionaries</h2>
          <p>
            Qlover reads those of Plover. See <a href="/docs/plover-compat/">what it keeps</a>.
          </p>
        </li>
        <li>
          <h2>macOS, Windows and Linux</h2>
          <p>
            Free and open source. See <a href="/docs/platforms/">what works where</a>.
          </p>
        </li>
      </ul>
    </Layout>
  );
}
