import { defineConfig } from "@playwright/test";
const real = process.env.TALLER_BACKEND === "rust";
const baseURL = real ? "http://127.0.0.1:8082" : "http://127.0.0.1:5174";
export default defineConfig({
  testDir: "./tests",
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  use: {
    baseURL,
    viewport: { width: 1440, height: 1000 },
    trace: "retain-on-failure",
    launchOptions: process.env.CHROMIUM_EXECUTABLE_PATH
      ? {
          executablePath: process.env.CHROMIUM_EXECUTABLE_PATH,
          args: ["--no-sandbox", "--disable-dev-shm-usage"],
        }
      : {},
  },
  webServer: real
    ? [
        {
          command: "cargo run --manifest-path ../Cargo.toml",
          url: baseURL + "/api/hello",
          timeout: 180000,
          reuseExistingServer: false,
          env: {
            LINDA_WORKSHOP__ADMIN_TOKEN:
              "nexo-ci-only-0123456789abcdef0123456789abcdef",
            LINDA_DATABASE__URL: "sqlite::memory:",
          },
        },
      ]
    : [
        {
          command: "npm run demo:api",
          url: "http://127.0.0.1:8082/api/hello",
          reuseExistingServer: !process.env.CI,
        },
        {
          command: "npm run dev",
          url: baseURL,
          reuseExistingServer: !process.env.CI,
        },
      ],
});
