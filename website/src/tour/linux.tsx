import type { ReactElement } from "react";
import { linux, openOnLinux } from "../install.ts";
import { Cursor } from "./Cursor.tsx";
import { Desktop, Scene } from "./Desktop.tsx";
import styles from "./linux.module.css";
import { AppIcon, Part, Picture, Qlover, Window } from "./parts.tsx";
import { Defaults, Download, Hello, SelectSystem } from "./scenes.tsx";

interface Grant {
  readonly scene: string;
  /** The picture of the permission that lacks. */
  readonly picture: string;
  /** The command that Qlover suggests for it. */
  readonly command: string;
}

interface LinuxDesktopProps {
  readonly system: "wayland" | "x11";
  readonly grants: readonly [Grant, ...Grant[]];
}

const typing: Grant = {
  scene: "permission",
  picture: "permission",
  command: `sudo modprobe uinput && echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' | sudo tee /etc/udev/rules.d/70-qlover-uinput.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=misc`,
};

const hid: Grant = {
  scene: "hid",
  picture: "permission-hid",
  command: `echo 'KERNEL=="hidraw*", ATTRS{idVendor}=="1234", ATTRS{idProduct}=="5678", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/70-qlover-1234-5678.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw`,
};

const menus = ["File", "Edit", "View", "Terminal", "Tabs", "Help"] as const;

function LinuxDesktop({ system, grants }: LinuxDesktopProps): ReactElement {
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
      <Defaults next={grants[0].picture} />
      {grants.map(({ scene, picture, command }) => (
        <Scene key={scene} name={scene} app="Qlover">
          <Qlover>
            <Picture name={picture} />
          </Qlover>
          <Cursor />
          <Part from={0.6} className={styles.raised}>
            <Window className={styles.shell} title="Terminal" menus={menus}>
              <pre>
                <b>$ </b>
                {command}
                <Part from={0.72}>[sudo] password for me:</Part>
                <Part from={0.9}>
                  <b>$ </b>▊
                </Part>
              </pre>
            </Window>
          </Part>
        </Scene>
      ))}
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

/** X11 lets every application type, so that only the keyboard needs a permission. */
export function X11Desktop(): ReactElement {
  return <LinuxDesktop system="x11" grants={[hid]} />;
}

export function WaylandDesktop(): ReactElement {
  return <LinuxDesktop system="wayland" grants={[typing, hid]} />;
}
