import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";

export function NotFound(): ReactElement {
  return (
    <Layout title="Not found" description="This page does not exist." path="/404.html">
      <article className="prose">
        <h1>Not found</h1>
        <p>
          This page does not exist. Go back to the <a href="/">home page</a>.
        </p>
      </article>
    </Layout>
  );
}
