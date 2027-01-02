import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Sidebar } from "../components/Sidebar.tsx";
import type { Doc } from "../docs.ts";

interface DocPageProps {
  readonly doc: Doc;
  readonly docs: readonly Doc[];
  readonly content: ReactElement;
}

function pathOf(doc: Doc): string {
  return `/docs/${doc.slug}/`;
}

export function DocPage({ doc, docs, content }: DocPageProps): ReactElement {
  const path = pathOf(doc);
  const pages = docs.map((other) => ({ href: pathOf(other), title: other.title }));
  return (
    <Layout title={doc.title} description={doc.description} path={path}>
      <Sidebar label="Docs" button="All docs" pages={pages} path={path}>
        <h1>{doc.title}</h1>
        {content}
      </Sidebar>
    </Layout>
  );
}
