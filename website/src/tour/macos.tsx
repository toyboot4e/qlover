import type { ReactElement } from "react";
import { macos } from "../install.ts";
import desktop from "./Desktop.module.css";
import { Desktop, Download, Hello, Scene } from "./Desktop.tsx";
import styles from "./macos.module.css";
import { AppIcon, Cursor, Part, Picture, Qlover, Window } from "./parts.tsx";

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
      <Scene name="defaults" app="Qlover" scrolls={0.7}>
        <Qlover>
          <Picture name="welcome" />
          {/* What closing the message scrolls to, which the next step starts with. */}
          <Picture name="permission" from={0.65} />
          <Part from={0.65} className={styles.scrolled}>
            <Picture name="installed" />
          </Part>
        </Qlover>
        <Cursor />
      </Scene>
      <Scene name="permission" app="Qlover">
        <Qlover>
          <Picture name="permission" />
        </Qlover>
        <Cursor />
        <Part from={0.6} className={styles.raised}>
          <Window className={styles.settings} title="Accessibility">
            <p>Allow the applications below to control your computer.</p>
            <div className={styles.permission}>
              <AppIcon name="Qlover" />
              <span>Qlover</span>
              <i className={styles.switch}>
                <Part from={0.8} className={styles.switched} />
              </i>
            </div>
          </Window>
        </Part>
      </Scene>
      <Scene name="system" app="Qlover">
        <Qlover>
          <Picture name="system" />
          <Picture name="lapwing" from={0.55} />
        </Qlover>
        <Cursor />
      </Scene>
      <Hello editor="Notes" title="Notes" />
      <div className={styles.dock}>
        {["Finder", "Terminal", "Notes", "Qlover"].map((name) => (
          <AppIcon key={name} name={name} />
        ))}
      </div>
    </Desktop>
  );
}
