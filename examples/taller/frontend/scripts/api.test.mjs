import test from "node:test";
import assert from "node:assert/strict";
import { createWorkshopServer, DEMO_TOKEN } from "./demo-api.mjs";
const now = new Date("2026-11-06T08:15:00Z");
async function fixture(t) {
  const server = createWorkshopServer({ clock: () => now });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  t.after(() => new Promise((resolve) => server.close(resolve)));
  const base = `http://127.0.0.1:${server.address().port}`;
  return {
    request: (
      path,
      { admin = false, body, rawBody, method, ...options } = {},
    ) =>
      fetch(base + path, {
        method: method || (body === undefined ? "GET" : "POST"),
        headers: {
          ...(admin ? { Authorization: `Bearer ${DEMO_TOKEN}` } : {}),
          ...(body !== undefined ? { "Content-Type": "application/json" } : {}),
        },
        ...(body !== undefined
          ? { body: rawBody ?? JSON.stringify(body) }
          : {}),
        ...options,
      }),
  };
}
const booking = (n = 1, extra = {}) => ({
  name: "Cliente HTTP",
  phone: `68800000${n}`,
  email: "http@example.test",
  plate: `900${n}XYZ`,
  make: "Seat",
  model: "Ibiza",
  service_id: 1,
  date: "2026-11-09",
  time: "09:00",
  consent: true,
  ...extra,
});

test("explicit demo identity, anonymous public data, authenticated admin, no public listing", async (t) => {
  const { request: r } = await fixture(t);
  const hello = await r("/api/hello");
  assert.equal(hello.headers.get("x-nexo-mode"), "demo");
  assert.equal((await hello.json()).mode, "demo");
  for (const path of ["/api/admin/state", "/api/admin/actions"])
    assert.equal((await r(path)).status, 401);
  assert.equal(
    (
      await r("/api/admin/state", {
        headers: { Authorization: "Bearer wrong" },
      })
    ).status,
    401,
  );
  assert.equal(
    (await r("/api/admin/state", { headers: { Authorization: DEMO_TOKEN } }))
      .status,
    401,
  );
  assert.equal((await r("/api/admin/state", { admin: true })).status, 200);
  const meta = await (await r("/api/public/meta")).json();
  assert.deepEqual(Object.keys(meta).sort(), ["services", "settings", "today"]);
  assert.equal((await r("/api/public/bookings")).status, 404);
  assert.equal((await r("/api/public/customers")).status, 404);
});
test("bookings race for two bays; failed writes commit no partial customers or vehicles", async (t) => {
  const { request: r } = await fixture(t);
  const results = await Promise.all(
    [1, 2, 3].map((n) => r("/api/public/bookings", { body: booking(n) })),
  );
  assert.deepEqual(results.map((x) => x.status).sort(), [200, 200, 409]);
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.customers.length, 10);
  assert.equal(state.vehicles.length, 10);
  assert.equal(state.appointments.length, 10);
  const before = structuredClone(state);
  assert.equal(
    (await r("/api/public/bookings", { body: booking(4, { time: "25:00" }) }))
      .status,
    409,
  );
  assert.deepEqual(
    await (await r("/api/admin/state", { admin: true })).json(),
    before,
  );
});
test("public booking is visible to admin and lookup only discloses safe summary", async (t) => {
  const { request: r } = await fixture(t);
  const b = await (await r("/api/public/bookings", { body: booking() })).json();
  const result = await r("/api/public/lookup", {
    body: { reference: b.reference, phone: "688000001" },
  });
  assert.equal(result.status, 200);
  const summary = await result.json();
  assert.equal(summary.time, "09:00");
  assert.equal(summary.phone, undefined);
  assert.equal(summary.plate, undefined);
  assert.equal(
    (
      await r("/api/public/lookup", {
        body: { reference: b.reference, phone: "688000002" },
      })
    ).status,
    404,
  );
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.appointments.at(-1).reference, b.reference);
});
test("malformed JSON, media type, oversized payloads and invalid actions fail safely", async (t) => {
  const { request: r } = await fixture(t);
  const malformed = await r("/api/public/bookings", {
    method: "POST",
    body: {},
    rawBody: "{",
  });
  assert.equal(malformed.status, 400);
  assert.equal(
    malformed.headers.get("content-type"),
    "application/problem+json",
  );
  assert.equal(
    (
      await r("/api/public/bookings", {
        method: "POST",
        body: {},
        headers: { "Content-Type": "text/plain" },
      })
    ).status,
    415,
  );
  assert.equal(
    (await r("/api/public/bookings", { body: { notes: "x".repeat(66000) } }))
      .status,
    413,
  );
  assert.equal(
    (
      await r("/api/admin/actions", {
        admin: true,
        body: { kind: "not-an-action" },
      })
    ).status,
    422,
  );
});
test("all admin operations persist for this demo process but independent instances are isolated", async (t) => {
  const { request: r } = await fixture(t),
    other = await fixture(t);
  const send = (body) => r("/api/admin/actions", { admin: true, body });
  const c = await (
    await send({
      kind: "create_customer",
      name: "Cliente nuevo",
      phone: "677000001",
      email: "nuevo@example.test",
    })
  ).json();
  const v = await (
    await send({
      kind: "create_vehicle",
      customer_id: c.id,
      make: "Seat",
      model: "Leon",
      plate: "7001GGG",
      year: 2020,
      mileage: 12000,
    })
  ).json();
  const o = await (
    await send({
      kind: "create_order",
      vehicle_id: v.id,
      technician_id: 1,
      title: "Aceite",
      estimate_cents: 10000,
    })
  ).json();
  for (const status of ["en_curso", "listo"])
    assert.equal(
      (await send({ kind: "set_order_status", id: o.id, status })).status,
      200,
    );
  const i = await (
    await send({ kind: "create_invoice", order_id: o.id })
  ).json();
  assert.equal(i.total_cents, 12100);
  assert.equal((await send({ kind: "pay_invoice", id: i.id })).status, 200);
  assert.equal((await send({ kind: "pay_invoice", id: i.id })).status, 409);
  assert.equal(
    (
      await send({
        kind: "save_settings",
        name: "Mi taller",
        phone: "927000001",
        address: "Calle de prueba, 1",
        email: "taller@example.test",
      })
    ).status,
    200,
  );
  assert.equal(
    (await (await r("/api/public/meta")).json()).settings.name,
    "Mi taller",
  );
  assert.equal(
    (await (await other.request("/api/admin/state", { admin: true })).json())
      .customers.length,
    8,
  );
});

test("catalogue actions require auth, update public metadata and roll back invalid mutations", async (t) => {
  const { request: r } = await fixture(t);
  const before = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(before.schema_version, 4);
  const service = {
    kind: "save_service",
    name: "Nuevo servicio HTTP",
    description: "Servicio publicado desde administración.",
    duration: 90,
    price_cents: 12345,
    icon: "wrench",
    active: true,
  };
  assert.equal((await r("/api/admin/actions", { body: service })).status, 401);
  const response = await r("/api/admin/actions", {
    admin: true,
    body: service,
  });
  assert.equal(response.status, 200);
  const item = await response.json();
  const meta = await (await r("/api/public/meta")).json();
  assert.equal(meta.services.at(-1).id, item.id);
  assert.equal(meta.technicians, undefined);
  assert.equal(
    (
      await r("/api/admin/actions", {
        admin: true,
        body: { ...item, kind: "save_service", duration: 45 },
      })
    ).status,
    422,
  );
  assert.equal(
    (await (await r("/api/public/meta")).json()).services.at(-1).duration,
    90,
  );
  assert.equal(
    (
      await r("/api/admin/actions", {
        admin: true,
        body: { ...item, kind: "save_service", active: false },
      })
    ).status,
    200,
  );
  assert.ok(
    !(await (await r("/api/public/meta")).json()).services.some(
      (s) => s.id === item.id,
    ),
  );
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.services.at(-1).id, item.id);
  assert.equal(state.services.at(-1).active, false);
});
test("concurrent technician deactivation and work assignment cannot leave inactive open work", async (t) => {
  const { request: r } = await fixture(t);
  const send = (body) => r("/api/admin/actions", { admin: true, body });
  const tech = await (
    await send({
      kind: "save_technician",
      name: "Técnico concurrente",
      role: "Diagnosis",
      color: "green",
      active: true,
    })
  ).json();
  const results = await Promise.all([
    send({ ...tech, kind: "save_technician", active: false }),
    send({
      kind: "create_order",
      vehicle_id: 11,
      technician_id: tech.id,
      title: "Trabajo concurrente",
      estimate_cents: 1000,
    }),
  ]);
  assert.deepEqual(results.map((r) => r.status).sort(), [200, 409]);
  const state = await (await r("/api/admin/state", { admin: true })).json();
  const saved = state.technicians.find((t) => t.id === tech.id);
  const orders = state.orders.filter((o) => o.technician_id === tech.id);
  assert.ok(saved.active || orders.length === 0);
});

test("purchasing is admin-only, validates suppliers and never leaks through public metadata", async (t) => {
  const { request: r } = await fixture(t);
  const vendor = {
    kind: "save_supplier",
    name: "Proveedor HTTP",
    phone: "927123456",
    email: "compras@example.test",
    address: "Calle de pruebas, 12",
    active: true,
  };
  assert.equal((await r("/api/admin/actions", { body: vendor })).status, 401);
  assert.equal(
    (
      await r("/api/admin/actions", {
        admin: true,
        body: { ...vendor, active: "true" },
      })
    ).status,
    422,
  );
  assert.equal(
    (await r("/api/admin/actions", { admin: true, body: vendor })).status,
    200,
  );
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.schema_version, 4);
  assert.equal(state.suppliers.length, 1);
  const meta = await (await r("/api/public/meta")).json();
  for (const key of ["suppliers", "purchase_orders", "stock_movements"])
    assert.equal(meta[key], undefined);
});
test("concurrent purchase receipts commit exactly once with one ledger entry per line", async (t) => {
  const { request: r } = await fixture(t);
  const send = (body) => r("/api/admin/actions", { admin: true, body });
  const vendor = await (
    await send({
      kind: "save_supplier",
      name: "Recambios HTTP",
      phone: "927123456",
      email: "compras@example.test",
      address: "Calle de pruebas, 12",
      active: true,
    })
  ).json();
  const before = await (await r("/api/admin/state", { admin: true })).json();
  const order = await (
    await send({
      kind: "save_purchase_order",
      supplier_id: vendor.id,
      lines: [
        { inventory_id: 81, quantity: 3, unit_cost_cents: 1234 },
        { inventory_id: 82, quantity: 2, unit_cost_cents: 2000 },
      ],
    })
  ).json();
  assert.equal(
    (
      await send({
        kind: "set_purchase_status",
        id: order.id,
        status: "pedido",
      })
    ).status,
    200,
  );
  const result = await Promise.all([
    send({ kind: "set_purchase_status", id: order.id, status: "recibido" }),
    send({ kind: "set_purchase_status", id: order.id, status: "recibido" }),
  ]);
  assert.deepEqual(result.map((r) => r.status).sort(), [200, 409]);
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.inventory[0].quantity, before.inventory[0].quantity + 3);
  assert.equal(state.inventory[1].quantity, before.inventory[1].quantity + 2);
  assert.equal(state.stock_movements.length, 2);
  assert.ok(
    state.stock_movements.every((m) => m.purchase_order_id === order.id),
  );
  assert.equal(state.purchase_orders[0].status, "recibido");
});
test("failed receipt rolls back the entire aggregate including stock, status and movement IDs", async (t) => {
  const { request: r } = await fixture(t);
  const send = (body) => r("/api/admin/actions", { admin: true, body });
  const vendor = await (
    await send({
      kind: "save_supplier",
      name: "Proveedor rollback",
      phone: "927123456",
      email: "compras@example.test",
      address: "Calle de pruebas, 12",
      active: true,
    })
  ).json();
  const state = await (await r("/api/admin/state", { admin: true })).json();
  const order = await (
    await send({
      kind: "save_purchase_order",
      supplier_id: vendor.id,
      lines: [
        { inventory_id: 81, quantity: 3, unit_cost_cents: 100 },
        { inventory_id: 82, quantity: 100000, unit_cost_cents: 0 },
      ],
    })
  ).json();
  await send({ kind: "set_purchase_status", id: order.id, status: "pedido" });
  await send({ ...state.inventory[1], kind: "update_inventory", quantity: 5 });
  const before = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(
    (
      await send({
        kind: "set_purchase_status",
        id: order.id,
        status: "recibido",
      })
    ).status,
    409,
  );
  assert.deepEqual(
    await (await r("/api/admin/state", { admin: true })).json(),
    before,
  );
});

test("material consumption requires admin and racing retries decrement stock exactly once", async (t) => {
  const { request: r } = await fixture(t),
    send = (body) => r("/api/admin/actions", { admin: true, body });
  const before = await (await r("/api/admin/state", { admin: true })).json();
  const o = await (
    await send({
      kind: "create_order",
      vehicle_id: 11,
      technician_id: 1,
      title: "Materiales HTTP",
      estimate_cents: 0,
    })
  ).json();
  const breakdown = {
    kind: "save_order_breakdown",
    id: o.id,
    labor_cents: 1000,
    parts: [{ inventory_id: 81, quantity: 2, unit_price_cents: 1234 }],
  };
  assert.equal(
    (await r("/api/admin/actions", { body: breakdown })).status,
    401,
  );
  assert.equal((await send(breakdown)).status, 200);
  await send({ kind: "set_order_status", id: o.id, status: "en_curso" });
  const body = { kind: "consume_order_materials", id: o.id };
  const results = await Promise.all([send(body), send(body)]);
  assert.deepEqual(results.map((r) => r.status).sort(), [200, 409]);
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.inventory[0].quantity, before.inventory[0].quantity - 2);
  assert.equal(state.stock_movements.length, 1);
  assert.equal(state.stock_movements[0].work_order_id, o.id);
  await send({ kind: "set_order_status", id: o.id, status: "listo" });
  const invoice = await (
    await send({ kind: "create_invoice", order_id: o.id })
  ).json();
  assert.equal(invoice.subtotal_cents, 3468);
  assert.equal(invoice.parts[0].unit_price_cents, 1234);
});
test("different orders compete for the same physical stock without negative balance", async (t) => {
  const { request: r } = await fixture(t),
    send = (body) => r("/api/admin/actions", { admin: true, body });
  const before = await (await r("/api/admin/state", { admin: true })).json(),
    quantity = before.inventory[0].quantity;
  assert.ok(quantity > 0);
  const orders = [];
  for (let n = 0; n < 2; n++) {
    const o = await (
      await send({
        kind: "create_order",
        vehicle_id: 11,
        technician_id: 1,
        title: "Orden competidora " + n,
        estimate_cents: 0,
      })
    ).json();
    await send({
      kind: "save_order_breakdown",
      id: o.id,
      labor_cents: 0,
      parts: [{ inventory_id: 81, quantity, unit_price_cents: 100 }],
    });
    await send({ kind: "set_order_status", id: o.id, status: "en_curso" });
    orders.push(o);
  }
  const results = await Promise.all(
    orders.map((o) => send({ kind: "consume_order_materials", id: o.id })),
  );
  assert.deepEqual(results.map((r) => r.status).sort(), [200, 409]);
  const state = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(state.inventory[0].quantity, 0);
  assert.equal(state.stock_movements.length, 1);
  assert.equal(
    state.orders.filter(
      (o) => orders.some((x) => x.id === o.id) && o.materials_consumed,
    ).length,
    1,
  );
});
test("failed multiline consumption preserves order, stock, ledger and IDs atomically", async (t) => {
  const { request: r } = await fixture(t),
    send = (body) => r("/api/admin/actions", { admin: true, body });
  const o = await (
    await send({
      kind: "create_order",
      vehicle_id: 11,
      technician_id: 1,
      title: "Orden rollback materiales",
      estimate_cents: 0,
    })
  ).json();
  await send({
    kind: "save_order_breakdown",
    id: o.id,
    labor_cents: 1000,
    parts: [
      { inventory_id: 81, quantity: 1, unit_price_cents: 100 },
      { inventory_id: 82, quantity: 100000, unit_price_cents: 0 },
    ],
  });
  await send({ kind: "set_order_status", id: o.id, status: "en_curso" });
  const before = await (await r("/api/admin/state", { admin: true })).json();
  assert.equal(
    (await send({ kind: "consume_order_materials", id: o.id })).status,
    409,
  );
  assert.equal(
    (await send({ kind: "set_order_status", id: o.id, status: "listo" }))
      .status,
    409,
  );
  assert.deepEqual(
    await (await r("/api/admin/state", { admin: true })).json(),
    before,
  );
});
