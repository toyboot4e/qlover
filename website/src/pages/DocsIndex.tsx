import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import type { Doc } from "../docs.ts";
import styles from "./DocsIndex.module.css";

interface DocsIndexProps {
  readonly docs: readonly Doc[];
}

export function DocsIndex({ docs }: DocsIndexProps): ReactElement {
  return (
    <Layout title="Docs" description="How to use qlover." path="/docs/">
      <Prose>
        <h1>Docs</h1>
        <ul className={styles.list}>
          {docs.map((doc) => (
            <li key={doc.slug}>
              <a href={`/docs/${doc.slug}/`}>{doc.title}</a>
              <p>{doc.description}</p>
            </li>
          ))}
        </ul>
      </Prose>
    </Layout>
  );
}
