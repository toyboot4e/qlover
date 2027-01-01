export const site = {
  name: "Qlover",
  tagline: "A stenography engine in Rust, compatible with Plover dictionaries.",
  repository: "https://github.com/toyboot4e/qlover",
} as const;

export interface NavItem {
  readonly href: string;
  /** Start of the paths of the pages that the link stands for. */
  readonly section: string;
  readonly label: string;
}

/** The page that links to the docs open. The others are in its sidebar. */
export const firstDoc = "/docs/configuration/";

export const nav: readonly NavItem[] = [
  { href: "/download/", section: "/download/", label: "Get started" },
  { href: firstDoc, section: "/docs/", label: "Docs" },
  { href: "/demo/", section: "/demo/", label: "Demo" },
];

/** The `aria-current` value of a link to the current page. */
export function currentPage(isCurrent: boolean): "page" | undefined {
  if (isCurrent) {
    return "page";
  }
  return undefined;
}
