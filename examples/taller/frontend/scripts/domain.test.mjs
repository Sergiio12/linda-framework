import test from "node:test";
import assert from "node:assert/strict";
import { seed, slots, book, lookup, act, today } from "./domain.mjs";
const now = new Date("2026-11-06T08:15:00Z");
const date = "2026-11-09";
const booking = (n = 1, extra = {}) => ({
  name: "Cliente de prueba",
  phone: `69900000${n}`,
  email: "prueba@example.test",
  plate: `800${n}XYZ`,
  make: "Toyota",
  model: "Yaris",
  service_id: 1,
  date,
  time: "09:00",
  consent: true,
  ...extra,
});
const status = (code) => (e) => e.status === code;

test("Madrid dates, strict ISO dates, horizon, weekends, past time and service duration", () => {
  const s = seed(now);
  assert.equal(today(new Date("2026-11-06T23:30Z")), "2026-11-07");
  assert.deepEqual(slots(s, "2026-11-07", 1, now), []);
  for (const bad of [
    "2026-11-05",
    "2027-11-06",
    "2026-02-30",
    "not-a-date",
    "2026-11-9",
  ])
    assert.throws(() => slots(s, bad, 1, now), status(422));
  assert.throws(() => slots(s, date, 999, now), status(404));
  assert.ok(!slots(s, today(now), 1, now).includes("09:00"));
  assert.equal(slots(s, date, 4, now).at(-1), "16:30");
  assert.equal(slots(s, date, 3, now).at(-1), "17:30");
});
test("two bays enforce overlaps over the whole service, cancellation frees capacity", () => {
  const s = seed(now);
  const a = book(s, booking(), now);
  book(s, booking(2, { time: "09:30" }), now);
  assert.ok(!slots(s, date, 3, now).includes("09:30"));
  assert.ok(slots(s, date, 3, now).includes("09:00"));
  assert.throws(() => book(s, booking(3, { time: "09:30" }), now), status(409));
  act(
    s,
    {
      kind: "set_appointment_status",
      id: s.appointments.find((x) => x.reference === a.reference).id,
      status: "cancelada",
    },
    now,
  );
  assert.ok(slots(s, date, 3, now).includes("09:30"));
});
test("booking references are random, public responses omit PII, lookup needs both secrets", () => {
  const s = seed(now),
    b = book(s, booking(), now);
  assert.match(b.reference, /^NX-[0-9a-f]{32}$/);
  assert.deepEqual(Object.keys(b).sort(), [
    "date",
    "reference",
    "status",
    "time",
  ]);
  assert.equal(
    lookup(s, { reference: b.reference, phone: "699 000 001" }).service,
    "Revisión y mantenimiento",
  );
  assert.throws(
    () => lookup(s, { reference: b.reference, phone: "699000002" }),
    status(404),
  );
  assert.throws(
    () => lookup(s, { reference: "NX-unknown", phone: "699000001" }),
    status(404),
  );
});
test("reuse customer without overwriting PII; duplicate vehicle/day and foreign plates rejected", () => {
  const s = seed(now),
    b = book(s, booking(), now),
    count = s.customers.length;
  assert.throws(
    () => book(s, booking(2, { plate: "8001XYZ" }), now),
    status(409),
  );
  assert.throws(() => book(s, booking(1, { time: "11:00" }), now), status(409));
  book(
    s,
    booking(1, { name: "Otro nombre", plate: "8009XYZ", time: "12:00" }),
    now,
  );
  assert.equal(s.customers.length, count);
  assert.equal(s.customers.at(-1).name, "Cliente de prueba");
  assert.ok(b.reference);
});
test("required fields, consent and malformed email/phone/plate are validated", () => {
  for (const patch of [
    { consent: false },
    { name: " " },
    { phone: "abcd123456789" },
    { email: "a@@b.c" },
    { email: "@b.c" },
    { plate: "!!!!" },
    { plate: "----" },
    { plate: "A---" },
    { service_id: "1" },
    { notes: "a".repeat(501) },
  ]) {
    assert.throws(() => book(seed(now), booking(1, patch), now), status(422));
  }
});
test("order transitions, one invoice, integer cents tax and paid date", () => {
  const s = seed(now);
  let o = act(
    s,
    {
      kind: "create_order",
      vehicle_id: 11,
      technician_id: 1,
      title: "Revisión de prueba",
      estimate_cents: 101,
    },
    now,
  );
  assert.throws(
    () => act(s, { kind: "create_invoice", order_id: o.id }, now),
    status(409),
  );
  assert.throws(
    () =>
      act(s, { kind: "set_order_status", id: o.id, status: "entregado" }, now),
    status(409),
  );
  for (const status of ["en_curso", "listo"])
    act(s, { kind: "set_order_status", id: o.id, status }, now);
  const i = act(s, { kind: "create_invoice", order_id: o.id }, now);
  assert.equal(i.tax_cents, 21);
  assert.equal(i.total_cents, 122);
  assert.throws(
    () => act(s, { kind: "create_invoice", order_id: o.id }, now),
    status(409),
  );
  act(s, { kind: "pay_invoice", id: i.id }, now);
  assert.equal(i.paid_date, "2026-11-06");
  assert.throws(
    () => act(s, { kind: "pay_invoice", id: i.id }, now),
    status(409),
  );
});
test("stock never goes negative and unknown actions or records fail", () => {
  const s = seed(now);
  const i = act(
    s,
    {
      kind: "save_inventory",
      sku: "TEST-1",
      name: "Filtro de prueba",
      quantity: 0,
      min_stock: 2,
      price_cents: 900,
    },
    now,
  );
  assert.throws(
    () => act(s, { kind: "adjust_stock", id: i.id, delta: -1 }, now),
    status(409),
  );
  assert.equal(i.quantity, 0);
  assert.throws(
    () => act(s, { kind: "save_inventory", ...i, sku: "test-1" }, now),
    status(409),
  );
  assert.throws(
    () => act(s, { kind: "adjust_stock", id: 999, delta: 1 }, now),
    status(404),
  );
  assert.throws(() => act(s, { kind: "unknown" }, now), status(422));
  act(s, { kind: "adjust_stock", id: i.id, delta: 3 }, now);
  assert.equal(i.quantity, 3);
});

test("edits preserve IDs, owners and order state, reject duplicates and lock financial records", () => {
  const s = seed(now),
    count = s.customers.length,
    c = s.customers[0];
  const edited = act(
    s,
    { kind: "update_customer", ...c, name: "Nombre corregido" },
    now,
  );
  assert.equal(edited.id, c.id);
  assert.equal(s.customers.length, count);
  assert.equal(s.customers[0].name, "Nombre corregido");
  assert.throws(
    () =>
      act(
        s,
        {
          ...s.customers[0],
          kind: "update_customer",
          phone: s.customers[1].phone,
        },
        now,
      ),
    status(409),
  );
  const car = act(
    s,
    {
      ...s.vehicles[0],
      kind: "update_vehicle",
      customer_id: 999,
      mileage: 70000,
    },
    now,
  );
  assert.equal(car.customer_id, 1);
  assert.equal(car.mileage, 70000);
  assert.throws(
    () =>
      act(
        s,
        { ...car, kind: "update_vehicle", plate: s.vehicles[1].plate },
        now,
      ),
    status(409),
  );
  const order = act(
    s,
    {
      ...s.orders[0],
      kind: "update_order",
      title: "Trabajo actualizado",
      estimate_cents: 9999,
    },
    now,
  );
  assert.equal(order.status, "en_curso");
  act(s, { kind: "set_order_status", id: order.id, status: "listo" }, now);
  assert.throws(
    () => act(s, { ...order, kind: "update_order" }, now),
    status(409),
  );
  const i = act(
    s,
    {
      ...s.inventory[0],
      kind: "update_inventory",
      min_stock: 99,
      price_cents: 1234,
    },
    now,
  );
  assert.equal(i.min_stock, 99);
  assert.equal(i.price_cents, 1234);
  assert.throws(
    () =>
      act(s, { ...i, kind: "update_inventory", sku: s.inventory[1].sku }, now),
    status(409),
  );
});
