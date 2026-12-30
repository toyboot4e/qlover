import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { StenoKeyboard } from "../components/StenoKeyboard.tsx";
import { firstDoc, site } from "../site.ts";
import styles from "./Home.module.css";

const features: readonly { readonly title: string; readonly text: string }[] = [
  {
    title: "Plover dictionaries",
    text: "Reads Plover JSON dictionaries as they are, with Plover's translation, undo and formatting rules.",
  },
  {
    title: "Native output",
    text: "Types into any window through Quartz on macOS, SendInput on Windows, and XTEST or uinput on Linux.",
  },
  {
    title: "Terminal and GUI",
    text: "Comes with a terminal frontend and a GUI, sharing one engine and one configuration file.",
  },
];

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <section className={styles.hero}>
        <img src="/favicon.svg" alt="" width="144" height="144" />
        <h1>{site.name}</h1>
        <p className={styles.tagline}>{site.tagline}</p>
        <p className={styles.notice}>qlover is a work in progress.</p>
        <p className={styles.actions}>
          <a className={`${styles.button} ${styles.primary}`} href="/download/">
            Download
          </a>
          <a className={styles.button} href={firstDoc}>
            Read the docs
          </a>
          <a className={styles.button} href="/demo/">
            Try the demo
          </a>
        </p>
      </section>
      <StenoKeyboard />
      <section className={styles.features}>
        {features.map((feature) => (
          <article key={feature.title}>
            <h2>{feature.title}</h2>
            <p>{feature.text}</p>
          </article>
        ))}
      </section>
    </Layout>
  );
}
