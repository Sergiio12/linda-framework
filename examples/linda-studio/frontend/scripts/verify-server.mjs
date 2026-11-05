// Exercises a running server over HTTP. Unlike the browser preview suite this
// defaults to requiring Rust and checks the compiled assets served by that binary.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";

export async function verifyServer({
  baseURL,
  expectedMode = "rust",
  checkAssets = true,
}) {
  const base = new URL(baseURL);
  assert.ok(
    ["http:", "https:"].includes(base.protocol),
    "HTTP(S) base URL required",
  );
  const request = (path, options = {}) =>
    fetch(new URL(path, base), {
      ...options,
      signal: AbortSignal.timeout(10000),
    });
  const hello = await request("/api/hello");
  assert.equal(hello.status, 200);
  const identity = await hello.json();
  assert.equal(identity.framework, "linda");
  assert.equal(
    identity.mode,
    expectedMode,
    "Unexpected backend: refusing to validate a demo as Rust",
  );

  if (checkAssets) {
    const index = await request("/");
    assert.equal(
      index.status,
      200,
      "Build frontend/dist before starting the Rust binary",
    );
    assert.match(index.headers.get("content-type") || "", /text\/html/);
    const html = await index.text();
    const scriptPath = html.match(/src="(\/assets\/[^"\s]+\.js)"/)?.[1];
    const stylePath = html.match(/href="(\/assets\/[^"\s]+\.css)"/)?.[1];
    assert.ok(
      scriptPath && stylePath,
      "Compiled JS and CSS, not Vite source files, must be served",
    );
    for (const path of [scriptPath, stylePath]) {
      const asset = await request(path);
      assert.equal(asset.status, 200, path);
      assert.match(
        asset.headers.get("content-type") || "",
        path.endsWith(".css") ? /text\/css/ : /javascript/,
      );
      const body = await asset.text();
      assert.ok(body.length > 0);
      if (path.endsWith(".css")) {
        const font = body.match(/url\(["']?(\/assets\/[^)"']+\.woff2)/)?.[1];
        assert.ok(font, "Self-hosted font asset must be present");
        assert.equal((await request(font)).status, 200);
      }
    }
  }

  const health = await request("/actuator/health");
  assert.equal(health.status, 200);
  assert.equal((await health.json()).status, "UP");
  const info = await request("/actuator/info");
  assert.equal(info.status, 200);
  assert.equal((await info.json()).application, "linda-studio");
  for (const path of ["/actuator/metrics", "/actuator/mappings"])
    assert.equal((await request(path)).status, 200, path);
  for (const path of ["/api/unknown", "/actuator/env", "/assets/missing.js"])
    assert.equal(
      (await request(path)).status,
      404,
      `${path} must not fall back to the SPA`,
    );
  assert.equal(
    (await request("/actuator/refresh", { method: "POST" })).status,
    404,
  );

  const doc = await (await request("/openapi.json")).json();
  assert.ok(doc.paths["/api/hello"]?.get);
  assert.ok(doc.paths["/api/projects"]?.get);
  assert.ok(doc.paths["/api/projects"]?.post);
  assert.ok(doc.paths["/api/projects/{id}"]?.delete);
  assert.ok(doc.paths["/api/projects/{id}"]?.put);

  const post = (name) => ({
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ name }),
  });
  for (const name of ["", "   ", "x".repeat(81), 42]) {
    const invalid = await request("/api/projects", post(name));
    assert.equal(invalid.status, 422);
    assert.match(
      invalid.headers.get("content-type") || "",
      /application\/problem\+json/,
    );
  }
  assert.equal(
    (await request("/api/projects", post("x".repeat(17000)))).status,
    413,
  );
  const name = `HTTP check ${randomUUID()}`;
  const created = await request("/api/projects", post(`  ${name}  `));
  assert.equal(created.status, 201);
  const project = await created.json();
  assert.equal(project.name, name);
  assert.ok(Number.isSafeInteger(project.id));
  const path = `/api/projects/${project.id}`;
  try {
    const invalidUpdate = await request(path, { ...post(""), method: "PUT" });
    assert.equal(invalidUpdate.status, 422);
    const updated = await request(path, {
      ...post(`  ${name} edited  `),
      method: "PUT",
    });
    assert.equal(updated.status, 200);
    assert.deepEqual(await updated.json(), {
      id: project.id,
      name: `${name} edited`,
    });
    const list = await (await request("/api/projects")).json();
    assert.ok(
      list.some(
        (item) => item.id === project.id && item.name === `${name} edited`,
      ),
    );
    assert.deepEqual(
      list.map((item) => item.id),
      list.map((item) => item.id).sort((a, b) => a - b),
    );
  } finally {
    assert.equal((await request(path, { method: "DELETE" })).status, 204);
  }
  assert.equal((await request(path, { method: "DELETE" })).status, 404);
  assert.equal(
    (await request(path, { ...post("Must stay deleted"), method: "PUT" }))
      .status,
    404,
  );
  return {
    mode: identity.mode,
    assets: checkAssets,
    result: "HTTP contract verified",
  };
}

if (
  process.argv[1] &&
  import.meta.url === pathToFileURL(process.argv[1]).href
) {
  try {
    console.log(
      await verifyServer({
        baseURL: process.env.STUDIO_BASE_URL || "http://127.0.0.1:8081",
        expectedMode: process.env.STUDIO_EXPECT_MODE || "rust",
        checkAssets: !process.argv.includes("--api-only"),
      }),
    );
  } catch (error) {
    console.error(error);
    process.exitCode = 1;
  }
}
