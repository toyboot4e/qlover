import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import type { Doc } from "../docs.ts";
import { currentPage } from "../site.ts";
import styles from "./DocPage.module.css";

interface DocPageProps {
  readonly doc: Doc;
  readonly docs: readonly Doc[];
  readonly content: ReactElement;
}

export function DocPage({ doc, docs, content }: DocPageProps): ReactElement {
  const path = `/docs/${doc.slug}/`;
  return (
    <Layout title={doc.title} description={doc.description} path={path}>
      <div className={styles.docs}>
        <nav className={styles.nav} aria-label="Docs">
          <ul>
            <li>
              <a href="/">Getting started</a>
            </li>
            {docs.map((other) => (
              <li key={other.slug}>
                <a
                  href={`/docs/${other.slug}/`}
                  aria-current={currentPage(other.slug === doc.slug)}
                >
                  {other.title}
                </a>
              </li>
            ))}
          </ul>
        </nav>
        <Prose>
          <h1>{doc.title}</h1>
          {content}
        </Prose>
      </div>
    </Layout>
  );
}
