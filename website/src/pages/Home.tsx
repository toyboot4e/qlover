import type { ReactElement } from "react";
import { Layout } from "../components/Layout.tsx";
import { Platforms } from "../components/Platforms.tsx";
import { LinuxWayland, LinuxX11 } from "../platforms/linux.tsx";
import { MacOs } from "../platforms/macos.tsx";
import { Cargo, Nix } from "../platforms/text.tsx";
import { Windows } from "../platforms/windows.tsx";
import { type PlatformId, platforms, site } from "../site.ts";

const firstSteps: Readonly<Record<PlatformId, ReactElement>> = {
  macos: <MacOs />,
  windows: <Windows />,
  "linux-x11": <LinuxX11 />,
  "linux-wayland": <LinuxWayland />,
  nix: <Nix />,
  cargo: <Cargo />,
};

/** Shows the first steps of one platform, or those of all without scripts. */
const shownPlatform = [
  "@media (scripting: enabled) { [data-platform-steps] { display: none; } }",
  ...platforms.map(
    ({ id }) => `:root[data-platform=${id}] [data-platform-steps=${id}] { display: block; }`,
  ),
].join("\n");

export function Home(): ReactElement {
  return (
    <Layout title={undefined} description={site.tagline} path="/">
      <style>{shownPlatform}</style>
      <Platforms />
      {/* biome-ignore lint/performance/noSyncScripts: a later script shows another platform first */}
      <script src="/platform.js" />
      {platforms.map(({ id, name }) => (
        <section key={id} aria-label={name} data-platform-steps={id}>
          <noscript>
            <h1>{name}</h1>
          </noscript>
          {firstSteps[id]}
        </section>
      ))}
      <script src="/tour.js" defer={true} />
    </Layout>
  );
}
