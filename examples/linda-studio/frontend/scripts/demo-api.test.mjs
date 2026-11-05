import { test } from "node:test";
import assert from "node:assert/strict";
import { once } from "node:events";
import { createDemoServer } from "./demo-api.mjs";

async function withServer(fn) {
  const server = createDemoServer();
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  const base = `http://127.0.0.1:${server.address().port}`;
  try {
    await fn((path, options) => fetch(base + path, options));
  } finally {
    server.closeAllConnections();
    await new Promise((resolve) => server.close(resolve));
  }
}
const post = (name) => ({
  method: "POST",
  headers: { "Content-Type": "application/json" },
  body: JSON.stringify({ name }),
});
test("identifies the demo honestly", () =>
  withServer(async (request) => {
    const r = await request("/api/hello");
    assert.equal(r.status, 200);
    assert.equal((await r.json()).mode, "demo");
    assert.equal(r.headers.get("x-linda-mode"), "demo");
  }));
test("CRUD persists, trims, sorts and returns 404 after delete", () =>
  withServer(async (request) => {
    const r = await request("/api/projects", post("  Nueva idea  "));
    assert.equal(r.status, 201);
    const p = await r.json();
    assert.equal(p.name, "Nueva idea");
    const list = await (await request("/api/projects")).json();
    assert.equal(list.length, 3);
    assert.equal(list.at(-1).id, p.id);
    assert.equal(
      (await request(`/api/projects/${p.id}`, { method: "DELETE" })).status,
      204,
    );
    const missing = await request(`/api/projects/${p.id}`, {
      method: "DELETE",
    });
    assert.equal(missing.status, 404);
    assert.equal(
      missing.headers.get("content-type"),
      "application/problem+json",
    );
  }));
test("validates strings and rejects invalid types and missing fields", () =>
  withServer(async (request) => {
    for (const value of ["", "   ", "x".repeat(81), 42, null])
      assert.equal((await request("/api/projects", post(value))).status, 422);
    assert.equal(
      (await request("/api/projects", { ...post("x"), body: "{}" })).status,
      422,
    );
    assert.equal(
      (await request("/api/projects", post("🚀".repeat(80)))).status,
      201,
    );
  }));
test("rejects malformed JSON, wrong content type and oversized bodies", () =>
  withServer(async (request) => {
    assert.equal(
      (await request("/api/projects", { ...post("x"), body: "{" })).status,
      400,
    );
    assert.equal(
      (
        await request("/api/projects", {
          ...post("x"),
          headers: { "Content-Type": "text/plain" },
        })
      ).status,
      415,
    );
    assert.equal(
      (await request("/api/projects", post("x".repeat(17000)))).status,
      413,
    );
  }));
test("rejects invalid project identifiers", () =>
  withServer(async (request) => {
    for (const id of ["foo", "-1", "1.2"])
      assert.equal(
        (await request(`/api/projects/${id}`, { method: "DELETE" })).status,
        400,
      );
  }));
test("keeps instances isolated", () =>
  withServer(async (first) =>
    withServer(async (second) => {
      await first("/api/projects", post("Only here"));
      assert.equal((await (await second("/api/projects")).json()).length, 2);
    }),
  ));
test("health labels the demo; management controls are not exposed", () =>
  withServer(async (request) => {
    assert.equal(
      (await (await request("/actuator/health")).json()).mode,
      "demo",
    );
    assert.equal((await request("/actuator/env")).status, 404);
    assert.equal(
      (await request("/actuator/refresh", { method: "POST" })).status,
      404,
    );
  }));
test("OpenAPI advertises only implemented application methods", () =>
  withServer(async (request) => {
    const doc = await (await request("/openapi.json")).json();
    assert.equal(doc.openapi, "3.0.3");
    assert.ok(doc.paths["/api/projects"].post);
    assert.ok(doc.paths["/api/projects/{id}"].delete);
    assert.equal((await request("/unknown")).status, 404);
  }));

test("PUT validates and replaces existing projects without changing identity", () =>
  withServer(async (request) => {
    const created = await (
      await request("/api/projects", post("Original"))
    ).json();
    const path = `/api/projects/${created.id}`;
    const update = (name) => ({ ...post(name), method: "PUT" });
    for (const name of ["", "   ", "x".repeat(81), 12])
      assert.equal((await request(path, update(name))).status, 422);
    assert.equal(
      (await (await request("/api/projects")).json()).find(
        (p) => p.id === created.id,
      ).name,
      "Original",
    );
    const response = await request(path, update("  Nuevo nombre  "));
    assert.equal(response.status, 200);
    assert.deepEqual(await response.json(), {
      id: created.id,
      name: "Nuevo nombre",
    });
    assert.equal(
      (await request("/api/projects/missing", update("Valid"))).status,
      400,
    );
    await request(path, { method: "DELETE" });
    assert.equal((await request(path, update("Never resurrect"))).status, 404);
    assert.equal(
      (await (await request("/api/projects")).json()).some(
        (p) => p.id === created.id,
      ),
      false,
    );
  }));

test("PUT enforces JSON and body limits and is described in OpenAPI", () =>
  withServer(async (request) => {
    const path = "/api/projects/1";
    const options = { ...post("Name"), method: "PUT" };
    assert.equal((await request(path, { ...options, body: "{" })).status, 400);
    assert.equal(
      (
        await request(path, {
          ...options,
          headers: { "Content-Type": "text/plain" },
        })
      ).status,
      415,
    );
    assert.equal(
      (
        await request(path, {
          ...options,
          body: JSON.stringify({ name: "x".repeat(17000) }),
        })
      ).status,
      413,
    );
    const doc = await (await request("/openapi.json")).json();
    assert.ok(doc.paths["/api/projects/{id}"].put);
  }));
