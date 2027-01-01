import type { ReactElement } from "react";
import { linux, openOnLinux } from "../install.ts";
import { Cursor } from "./Cursor.tsx";
import { Desktop, Scene } from "./Desktop.tsx";
import styles from "./linux.module.css";
import { AppIcon, Part, Picture, Qlover, Window } from "./parts.tsx";
import { Defaults, Download, Hello, SelectSystem } from "./scenes.tsx";

interface Session {
  readonly system: "wayland" | "x11";
  /** The picture of the permission that lacks. */
  readonly permission: string;
  /** The command that Qlover suggests for it. */
  readonly grant: string;
}

// X11 lets every application type, so that only the keyboard needs a permission.
const x11: Session = {
  system: "x11",
  permission: "permission-hid",
  grant: `echo 'KERNEL=="hidraw*", ATTRS{idVendor}=="1234", ATTRS{idProduct}=="5678", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-qlover-1234-5678.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw`,
};

const wayland: Session = {
  system: "wayland",
  permission: "permission",
  grant: `sudo modprobe uinput && echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' | sudo tee /etc/udev/rules.d/70-qlover-uinput.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=misc`,
};

const menus = ["File", "Edit", "View", "Terminal", "Tabs", "Help"] as const;

function LinuxDesktop({ system, permission, grant }: Session): ReactElement {
  return (
    <Desktop system={system}>
      {system === "x11" && (
        <div className={styles.shortcuts}>
          <AppIcon name="Explorer" />
          Home
          <AppIcon name="Bin" />
          Trash
        </div>
      )}
      <Download title="Terminal" prompt="$" commands={linux} menus={menus} />
      <Scene name="open" app="Terminal" qloverFrom={0.65}>
        <Window className={styles.shell} title="Terminal" menus={menus}>
          <pre>
            <b>$ </b>
            <span data-typed="0.5">{openOnLinux}</span>
          </pre>
        </Window>
        <Part from={0.65} className={styles.started}>
          <Qlover>
            <Picture name="welcome" />
          </Qlover>
        </Part>
      </Scene>
      <Defaults next={permission} />
      <Scene name="permission" app="Qlover">
        <Qlover>
          <Picture name={permission} />
        </Qlover>
        <Cursor />
        <Part from={0.6} className={styles.raised}>
          <Window className={styles.shell} title="Terminal" menus={menus}>
            <pre>
              <b>$ </b>
              {grant}
              <Part from={0.72}>[sudo] password for me:</Part>
              <Part from={0.9}>
                <b>$ </b>▊
              </Part>
            </pre>
          </Window>
        </Part>
      </Scene>
      <SelectSystem />
      {system === "x11" && (
        <Hello
          editor="Mousepad"
          title="Untitled 1 - Mousepad"
          menus={["File", "Edit", "Search", "View", "Document", "Help"]}
        />
      )}
      {system === "wayland" && <Hello editor="Text Editor" title="New Document" />}
    </Desktop>
  );
}

export function X11Desktop(): ReactElement {
  return <LinuxDesktop {...x11} />;
}

export function WaylandDesktop(): ReactElement {
  return <LinuxDesktop {...wayland} />;
}
