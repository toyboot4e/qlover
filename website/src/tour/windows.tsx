import type { ReactElement } from "react";
import { windows } from "../install.ts";
import desktop from "./Desktop.module.css";
import { Desktop, Download, Hello, Scene } from "./Desktop.tsx";
import { AppIcon, Cursor, Part, Picture, Qlover, Window } from "./parts.tsx";
import styles from "./windows.module.css";

function Explorer(): ReactElement {
  return (
    <Window className={styles.explorer} title="Qlover" icon="Explorer">
      <div className={styles.menus}>
        <b>File</b>
        <span>Home</span>
        <span>Share</span>
        <span>View</span>
      </div>
      <div className={styles.bar}>
        <span>←</span>
        <span>→</span>
        <span>↑</span>
        <span className={styles.address}>AppData › Local › Programs › Qlover</span>
        <span className={styles.find}>Search Qlover</span>
      </div>
      <div className={styles.content}>
        <div className={styles.places}>
          <span>Home</span>
          <span>Desktop</span>
          <span>Downloads</span>
          <span>Documents</span>
          <span>This PC</span>
        </div>
        <div>
          <div className={styles.file}>
            <span>Name</span>
            <span>Type</span>
          </div>
          <div className={styles.file}>
            <Part from={0.5} className={styles.selected} />
            <span>
              <AppIcon name="Qlover" />
              qlover.exe
            </span>
            <span>Application</span>
          </div>
        </div>
      </div>
    </Window>
  );
}

export function WindowsDesktop(): ReactElement {
  return (
    <Desktop system="windows">
      <div className={styles.shortcut}>
        <AppIcon name="Bin" />
        Recycle Bin
      </div>
      <Download
        title="Windows PowerShell"
        prompt={String.raw`PS C:\Users\me>`}
        commands={windows}
      />
      <Scene name="open" app="Explorer" qloverFrom={0.65}>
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
      <Hello editor="Notepad" title="Untitled - Notepad">
        <div className={styles.menus}>
          <span>File</span>
          <span>Edit</span>
          <span>Format</span>
          <span>View</span>
          <span>Help</span>
        </div>
        <div className={styles.scrollbar}>
          <i>▲</i>
          <i>▼</i>
        </div>
        <div className={styles.status}>
          <span>100%</span>
          <span>Windows (CRLF)</span>
          <span>UTF-8</span>
        </div>
      </Hello>
    </Desktop>
  );
}
