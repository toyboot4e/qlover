export const site = {
  name: "Qlover",
  tagline: "A stenography engine in Rust, compatible with Plover dictionaries.",
  repository: "https://github.com/toyboot4e/qlover",
} as const;

/** The platforms that there are first steps for. */
export const platforms = [
  { id: "macos", name: "macOS" },
  { id: "windows", name: "Windows" },
  { id: "linux-x11", name: "Linux (X11)" },
  { id: "linux-wayland", name: "Linux (Wayland)" },
  { id: "nix", name: "Nix" },
  { id: "cargo", name: "Cargo" },
] as const;

export type PlatformId = (typeof platforms)[number]["id"];

export interface NavItem {
  readonly href: string;
  /** Whether the link stands for the page at a path. */
  readonly includes: (path: string) => boolean;
  readonly label: string;
}

export const gettingStarted = "/getting-started/";

/** The page that links to the docs open. The others are in its sidebar. */
export const firstDoc = "/docs/config/";

export const nav: readonly NavItem[] = [
  { href: "/demo/", includes: (path) => path === "/demo/", label: "Demo" },
  { href: gettingStarted, includes: (path) => path === gettingStarted, label: "Getting started" },
  { href: firstDoc, includes: (path) => path.startsWith("/docs/"), label: "Docs" },
  { href: "/hardware/", includes: (path) => path.startsWith("/hardware/"), label: "Hardware" },
];

/** The `aria-current` value of a link to the current page. */
export function currentPage(isCurrent: boolean): "page" | undefined {
  if (isCurrent) {
    return "page";
  }
  return undefined;
}
