import { test, expect } from "@playwright/test";
import { toCsv } from "../src/shared/csv";
import { esc, money, shiftDay, dayLabel } from "../src/shared/ui";
import { createApiClient, ApiError } from "../src/core/api";

test("CSV quotes separators, newlines and double quotes and neutralizes formula cells", () => {
  const csv = toCsv(
    ["Nombre", "Cantidad"],
    [
      ["=SUM(A1)", ' "texto";\nsiguiente'],
      ["  @formula", -2],
      ["+123", 0],
      ["-cmd", null],
    ],
  );
  expect(csv.startsWith("\uFEFF")).toBe(true);
  expect(csv).toContain('"\'=SUM(A1)"');
  expect(csv).toContain('"\'  @formula"');
  expect(csv).toContain('"\'+123"');
  expect(csv).toContain('"\'-cmd"');
  expect(csv).toContain('"-2"');
  expect(csv).toContain('" ""texto"";\nsiguiente"');
});
test("shared HTML escaping and Madrid date/money helpers are stable", () => {
  expect(esc('<img src=x onerror="attack">')).toBe(
    "&lt;img src=x onerror=&quot;attack&quot;&gt;",
  );
  expect(money(12345)).toContain("123,45");
  expect(shiftDay("2026-12-31", 1)).toBe("2027-01-01");
  expect(dayLabel("2026-11-06", { day: "numeric", month: "long" })).toContain(
    "noviembre",
  );
});
test("HTTP client scopes credentials to admin endpoints and preserves request headers", async () => {
  const original = globalThis.fetch;
  const seen: { path: string; headers: Headers }[] = [];
  try {
    globalThis.fetch = async (input, init) => {
      seen.push({ path: String(input), headers: new Headers(init?.headers) });
      return Response.json({ ok: true });
    };
    const request = createApiClient(
      () => "private-key",
      () => {},
    );
    await request("/api/public/meta");
    await request("/api/admin/state", { headers: { "X-Test": "yes" } });
    expect(seen[0].headers.has("Authorization")).toBe(false);
    expect(seen[1].headers.get("Authorization")).toBe("Bearer private-key");
    expect(seen[1].headers.get("X-Test")).toBe("yes");
  } finally {
    globalThis.fetch = original;
  }
});
test("HTTP client clears an expired credential and propagates actual problem status/detail", async () => {
  const original = globalThis.fetch;
  let cleared = false;
  try {
    globalThis.fetch = async () =>
      Response.json({ detail: "Clave caducada" }, { status: 401 });
    const request = createApiClient(
      () => "bad",
      () => {
        cleared = true;
      },
    );
    await expect(request("/api/admin/state")).rejects.toMatchObject({
      status: 401,
      message: "Clave caducada",
    });
    expect(cleared).toBe(true);
  } finally {
    globalThis.fetch = original;
  }
});
test("HTTP client reports malformed responses without pretending a write succeeded", async () => {
  const original = globalThis.fetch;
  try {
    globalThis.fetch = async () => new Response("not-json", { status: 503 });
    const request = createApiClient(
      () => "key",
      () => {},
    );
    await expect(
      request("/api/admin/actions", { method: "POST", body: "{}" }),
    ).rejects.toBeInstanceOf(ApiError);
  } finally {
    globalThis.fetch = original;
  }
});
