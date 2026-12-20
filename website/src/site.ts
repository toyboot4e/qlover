export const site = {
  name: "qlover",
  tagline: "A stenography engine in Rust, ported from Plover.",
  repository: "https://github.com/toyboot4e/qlover",
} as const;

export interface NavItem {
  readonly href: string;
  readonly label: string;
}

export const nav: readonly NavItem[] = [
  { href: "/download/", label: "Download" },
  { href: "/docs/", label: "Docs" },
  { href: "/demo/", label: "Demo" },
];

/** The `aria-current` value of a link to the current page. */
export function currentPage(isCurrent: boolean): "page" | undefined {
  if (isCurrent) {
    return "page";
  }
  return undefined;
}
