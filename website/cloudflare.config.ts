import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "qlover-website",
    compatibilityDate: "2026-12-17",
    domains: ["qlover.app"],
    workersDev: false,
    previewUrls: false,
    assets: { notFoundHandling: "404-page" },
  },
});
