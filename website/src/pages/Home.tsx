import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { gettingStarted, site } from "../site.ts";
import { pictures } from "../tour/pictures.ts";
import styles from "./Home.module.css";

/** Qlover after the strokes of "hello, world!", if `just tour` has taken the pictures. */
const screenshots = [
  { file: "tour/macos/hello-4-light.webp", className: styles.light },
  { file: "tour/macos/hello-4-dark.webp", className: styles.dark },
].filter(({ file }) => pictures.has(file));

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
        {screenshots.map(({ file, className }) => (
          <img
            key={file}
            className={className}
            src={`/${file}`}
            alt="The window of Qlover, with a steno keyboard and the last strokes"
            width="1440"
            height="1200"
          />
        ))}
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
