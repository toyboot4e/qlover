import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";

export function NotFound(): ReactElement {
  return (
    <Layout title="Not found" description="This page does not exist." path="/404.html">
      <Prose>
        <h1>Not found</h1>
        <p>
          This page does not exist. Go back to the <a href="/">home page</a>.
        </p>
      </Prose>
    </Layout>
  );
}
