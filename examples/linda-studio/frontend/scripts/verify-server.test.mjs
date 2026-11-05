import { test } from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { createDemoServer } from "./demo-api.mjs";
import { verifyServer } from "./verify-server.mjs";
async function withDemo(fn) {
  const server = createDemoServer();
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  try {
    await fn(`http://127.0.0.1:${server.address().port}`);
  } finally {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
}
test("external contract checker can validate the demo explicitly", () =>
  withDemo(async (baseURL) => {
    const report = await verifyServer({
      baseURL,
      expectedMode: "demo",
      checkAssets: false,
    });
    assert.equal(report.mode, "demo");
  }));
test("external contract checker refuses to pass off demo as Rust", () =>
  withDemo(async (baseURL) => {
    await assert.rejects(
      verifyServer({ baseURL, checkAssets: false }),
      /Unexpected backend/,
    );
  }));
test("external contract checker requires built assets when requested", () =>
  withDemo(async (baseURL) => {
    await assert.rejects(
      verifyServer({ baseURL, expectedMode: "demo" }),
      /Build frontend/,
    );
  }));
