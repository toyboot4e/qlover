import type { ReactElement } from "react";
import { macos } from "../install.ts";
import { Cursor } from "./Cursor.tsx";
import desktop from "./Desktop.module.css";
import { Desktop, Scene } from "./Desktop.tsx";
import styles from "./macos.module.css";
import { AppIcon, Part, Picture, Qlover, Window } from "./parts.tsx";
import { Defaults, Download, Hello, SelectSystem } from "./scenes.tsx";

const apps = ["Calendar", "Mail", "Maps", "Music", "Notes", "Photos", "Qlover"] as const;

function Finder(): ReactElement {
  return (
    <Window className={styles.finder} title="Applications">
      <div className={styles.sidebar}>
        <span>Recents</span>
        <b>Applications</b>
        <span>Desktop</span>
        <span>Documents</span>
        <span>Downloads</span>
      </div>
      <div className={styles.apps}>
        {apps.map((name) => (
          <div key={name} className={styles.app}>
            {name === "Qlover" && <Part from={0.5} className={styles.selected} />}
            <AppIcon name={name} />
            <span>{name}</span>
          </div>
        ))}
      </div>
    </Window>
  );
}

export function MacDesktop(): ReactElement {
  return (
    <Desktop system="macos">
      <Download title="Terminal" prompt="$" commands={macos} />
      <Scene name="open" app="Finder">
        <Finder />
        <Part from={0.65} className={desktop.launched}>
          <Qlover>
            <Picture name="welcome" />
          </Qlover>
        </Part>
        <Cursor isDouble={true} />
      </Scene>
      <Defaults next="permission" />
      <Scene name="permission" app="Qlover">
        <Qlover>
          <Picture name="permission" />
        </Qlover>
        <Cursor />
        <Part from={0.6} className={styles.raised}>
          <Window className={styles.settings} title="System &amp; App Protection Override">
            <p>Allow the applications below to control your computer.</p>
            <div className={styles.list}>
              <Part from={0.85} className={styles.permission}>
                <AppIcon name="Qlover" />
                <span>Qlover</span>
              </Part>
              <div className={styles.edit}>
                <i>+</i>
                <i>−</i>
              </div>
            </div>
            <Part from={0.7} className={styles.override}>
              Override System Protections
            </Part>
          </Window>
        </Part>
      </Scene>
      <SelectSystem />
      <Hello editor="Notes" title="Notes" />
      <div className={styles.dock}>
        {["Finder", "Terminal", "Notes", "Qlover"].map((name) => (
          <AppIcon key={name} name={name} />
        ))}
      </div>
    </Desktop>
  );
}
