import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { StenoKeyboard } from "../components/StenoKeyboard.tsx";
import { site } from "../site.ts";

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
      <section className="hero">
        <h1>{site.name}</h1>
        <p className="tagline">{site.tagline}</p>
        <p className="notice">qlover is a work in progress.</p>
        <p className="actions">
          <a className="button primary" href="/download/">
            Download
          </a>
          <a className="button" href="/docs/">
            Read the docs
          </a>
          <a className="button" href="/demo/">
            Try the demo
          </a>
        </p>
      </section>
      <StenoKeyboard />
      <section className="features">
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
