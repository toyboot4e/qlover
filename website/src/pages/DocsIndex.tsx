import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import type { Doc } from "../docs.ts";

interface DocsIndexProps {
  readonly docs: readonly Doc[];
}

export function DocsIndex({ docs }: DocsIndexProps): ReactElement {
  return (
    <Layout title="Docs" description="How to use qlover." path="/docs/">
      <article className="prose">
        <h1>Docs</h1>
        <ul className="doc-list">
          {docs.map((doc) => (
            <li key={doc.slug}>
              <a href={`/docs/${doc.slug}/`}>{doc.title}</a>
              <p>{doc.description}</p>
            </li>
          ))}
        </ul>
      </article>
    </Layout>
  );
}
