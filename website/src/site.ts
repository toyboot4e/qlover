export const site = {
  name: "Qlover",
  tagline: "A stenography engine in Rust, compatible with Plover dictionaries.",
  repository: "https://github.com/toyboot4e/qlover",
} as const;

/** The pages of the first steps on each platform. */
export const platforms = [
  // `public/platform.js` opens another platform without the fragment.
  { path: "/", href: "/#macos", name: "macOS" },
  { path: "/windows/", href: "/windows/", name: "Windows" },
  { path: "/linux-x11/", href: "/linux-x11/", name: "Linux (X11)" },
  { path: "/linux-wayland/", href: "/linux-wayland/", name: "Linux (Wayland)" },
  { path: "/nix/", href: "/nix/", name: "Nix" },
  { path: "/cargo/", href: "/cargo/", name: "Cargo" },
] as const;

export interface NavItem {
  readonly href: string;
  /** Whether the link stands for the page at a path. */
  readonly includes: (path: string) => boolean;
  readonly label: string;
}

/** The page that links to the docs open. The others are in its sidebar. */
export const firstDoc = "/docs/config/";

export const nav: readonly NavItem[] = [
  {
    href: "/",
    includes: (path) => platforms.some((platform) => platform.path === path),
    label: "Getting started",
  },
  { href: firstDoc, includes: (path) => path.startsWith("/docs/"), label: "Docs" },
  { href: "/demo/", includes: (path) => path === "/demo/", label: "Demo" },
];

/** The `aria-current` value of a link to the current page. */
export function currentPage(isCurrent: boolean): "page" | undefined {
  if (isCurrent) {
    return "page";
  }
  return undefined;
}
