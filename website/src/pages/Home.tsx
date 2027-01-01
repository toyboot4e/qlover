import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { StenoKeyboard, type Stroke } from "../components/StenoKeyboard.tsx";
import { firstDoc, site } from "../site.ts";
import styles from "./Home.module.css";

/** In the dictionaries of both Plover and qlover-defaults. */
const greeting: Stroke = {
  steno: "WELG",
  keys: ["W-", "-E", "-L", "-G"],
  translation: "welcome",
};

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <section className={styles.hero}>
        <img src="/favicon.svg" alt="" width="88" height="88" />
        <h1>{site.name}</h1>
        <p className={styles.tagline}>{site.tagline}</p>
        <p className={styles.actions}>
          <a className={`${styles.button} ${styles.primary}`} href="/download/">
            Get started
          </a>
          <a className={styles.button} href={firstDoc}>
            Read the docs
          </a>
        </p>
      </section>
      <StenoKeyboard stroke={greeting} />
    </Layout>
  );
}
