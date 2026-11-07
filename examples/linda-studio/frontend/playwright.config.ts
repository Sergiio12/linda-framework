import { defineConfig } from "@playwright/test";
const realBackend = process.env.STUDIO_BACKEND === "rust";
const baseURL = realBackend ? "http://127.0.0.1:8081" : "http://127.0.0.1:5173";

export default defineConfig({
  testDir: "./tests",
  fullyParallel: false,
  workers: 1,
  reporter: "list",
  use: {
    baseURL,
    viewport: { width: 1440, height: 1000 },
    launchOptions: process.env.CHROMIUM_EXECUTABLE_PATH
      ? {
          executablePath: process.env.CHROMIUM_EXECUTABLE_PATH,
          args: ["--no-sandbox", "--disable-dev-shm-usage"],
        }
      : {},
    trace: "retain-on-failure",
  },
  webServer: realBackend
    ? [
        {
          command: "cargo run --manifest-path ../Cargo.toml",
          url: `${baseURL}/api/hello`,
          timeout: 120000,
          reuseExistingServer: false,
        },
      ]
    : [
        {
          command: "npm run demo:api",
          url: "http://127.0.0.1:8081/api/hello",
          reuseExistingServer: !process.env.CI,
        },
        {
          command: "npm run dev -- --port 5173",
          url: "http://127.0.0.1:5173",
          reuseExistingServer: !process.env.CI,
        },
      ],
});
