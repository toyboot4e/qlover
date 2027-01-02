import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Sidebar } from "../components/Sidebar.tsx";
import { type Topic, topics } from "../hardware.tsx";

export function Hardware({ topic }: { readonly topic: Topic }): ReactElement {
  const { href, title, description, content } = topic;
  return (
    <Layout title={title} description={description} path={href}>
      <Sidebar label="Hardware" button="All hardware" pages={topics} path={href}>
        <h1>{title}</h1>
        {content}
      </Sidebar>
    </Layout>
  );
}
