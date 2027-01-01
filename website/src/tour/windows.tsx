import type { ReactElement } from "react";
import { windows } from "../install.ts";
import desktop from "./Desktop.module.css";
import { Desktop, Download, Hello, Scene } from "./Desktop.tsx";
import { AppIcon, Cursor, Part, Picture, Qlover, Window } from "./parts.tsx";
import styles from "./windows.module.css";

function Explorer(): ReactElement {
  return (
    <Window className={styles.explorer} title="Qlover">
      <div className={styles.address}>AppData › Local › Programs › Qlover</div>
      <div className={styles.files}>
        <span>Name</span>
        <span>Type</span>
      </div>
      <div className={styles.files}>
        <span>LICENSE</span>
        <span>File</span>
      </div>
      <div className={styles.files}>
        <Part from={0.5} className={styles.selected} />
        <span>
          <AppIcon name="Qlover" />
          qlover.exe
        </span>
        <span>Application</span>
      </div>
    </Window>
  );
}

export function WindowsDesktop(): ReactElement {
  return (
    <Desktop system="windows" apps={["Explorer", "Terminal", "Notepad", "Qlover"]}>
      <Download prompt="PS>" commands={windows} />
      <Scene name="open" app="Explorer">
        <Explorer />
        <Part from={0.65} className={desktop.launched}>
          <Qlover>
            <Picture name="welcome" />
          </Qlover>
        </Part>
        <Cursor isDouble={true} />
      </Scene>
      <Scene name="defaults" app="Qlover">
        <Qlover>
          <Picture name="welcome" />
          <Picture name="installed" from={0.65} />
        </Qlover>
        <Cursor />
      </Scene>
      <Scene name="system" app="Qlover">
        <Qlover>
          <Picture name="system" />
          <Picture name="lapwing" from={0.55} />
        </Qlover>
        <Cursor />
      </Scene>
      <Hello editor="Notepad" />
    </Desktop>
  );
}
