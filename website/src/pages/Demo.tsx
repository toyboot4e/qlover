import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Prose } from "../components/Prose.tsx";
import { StenoKeyboard } from "../components/StenoKeyboard.tsx";

export function Demo(): ReactElement {
  return (
    <Layout title="Demo" description="Try qlover in the browser." path="/demo/">
      <Prose>
        <h1>Demo</h1>
        <p>
          A browser build of qlover is on its way. It will run the same engine compiled to
          WebAssembly, with your keyboard standing in for a steno machine.
        </p>
      </Prose>
      <StenoKeyboard />
    </Layout>
  );
}
