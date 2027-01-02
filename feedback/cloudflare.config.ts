import { bindings, defineConfig, triggers } from "cf/config";
import * as entrypoint from "./src/index.ts" with { type: "cf-worker" };

export default defineConfig({
  worker: {
    name: "qlover-feedback",
    compatibilityDate: "2026-12-17",
    entrypoint,
    workersDev: true,
    previewUrls: false,
    // Logs would keep the IP addresses of the senders.
    observability: { enabled: false },
    triggers: [triggers.scheduled({ schedule: "17 3 * * *" })],
    env: {
      DB: bindings.d1({ id: "8c146887-a468-491e-b09c-bf9c7cd26405", name: "qlover-feedback" }),
      SENDER_LIMIT: bindings.rateLimit({
        namespace: "1001",
        simple: { limit: 3, period: 60 },
      }),
    },
  },
});
