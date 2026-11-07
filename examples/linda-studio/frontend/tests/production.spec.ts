import { test, expect } from "@playwright/test";
import { verifyServer } from "../scripts/verify-server.mjs";

test("real Rust binary serves production assets and satisfies the HTTP contract", async ({
  baseURL,
}) => {
  test.skip(
    process.env.STUDIO_BACKEND !== "rust",
    "This check must never treat the Node preview as Rust",
  );
  const report = await verifyServer({
    baseURL,
    expectedMode: "rust",
    checkAssets: true,
  });
  expect(report.mode).toBe("rust");
  expect(report.assets).toBe(true);
});
