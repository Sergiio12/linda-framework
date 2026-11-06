import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { seed, upgradeState, act, slots, book, lookup } from "./domain.mjs";
const now = new Date("2026-11-06T08:15:00Z");
const day = "2026-11-09";
const status = (code) => (error) => error.status === code;
const booking = (n) => ({
  name: "Cliente catálogo",
  phone: `68800000${n}`,
  email: "catalogo@example.test",
  plate: `600${n}XYZ`,
  make: "Seat",
  model: "Leon",
  service_id: 1,
  date: day,
  time: "09:00",
  consent: true,
});
const raw = () =>
  JSON.parse(
    readFileSync(new URL("../../data/seed.json", import.meta.url), "utf8"),
  );
const technician = {
  kind: "save_technician",
  name: "Técnica de prueba",
  role: "Diagnosis",
  color: "purple",
  active: true,
};
const service = {
  kind: "save_service",
  name: "Servicio de prueba",
  description: "Descripción del servicio de prueba.",
  duration: 60,
  price_cents: 8900,
  icon: "wrench",
  active: true,
};

test("v1 migration freezes conditions, activates legacy staff and is idempotent", () => {
  const s = raw();
  assert.equal(s.schema_version, 1);
  const ids = s.appointments.map((x) => x.id);
  assert.equal(upgradeState(s), true);
  assert.equal(s.schema_version, 2);
  assert.ok(s.technicians.every((x) => x.active));
  assert.deepEqual(
    s.appointments.map((x) => x.id),
    ids,
  );
  for (const a of s.appointments) {
    const catalogue = s.services.find((x) => x.id === a.service_id);
    assert.equal(a.duration, catalogue.duration);
    assert.equal(a.service_name, catalogue.name);
    assert.equal(a.quoted_price_cents, catalogue.price_cents);
  }
  const before = structuredClone(s);
  assert.equal(upgradeState(s), false);
  assert.deepEqual(s, before);
});
test("migration preserves optional legacy snapshots and refuses unsupported or corrupt state atomically", () => {
  const s = raw();
  s.technicians[0].active = false;
  Object.assign(s.appointments[0], {
    duration: 30,
    service_name: "Nombre conservado",
    quoted_price_cents: 100,
  });
  upgradeState(s);
  assert.equal(s.technicians[0].active, false);
  assert.equal(s.appointments[0].service_name, "Nombre conservado");
  for (const patch of [
    { schema_version: 99 },
    { schema_version: null },
    { appointments: [{ service_id: 999 }] },
    { services: [{ duration: 45 }] },
    { technicians: [null] },
  ]) {
    const candidate = { ...raw(), ...patch },
      before = structuredClone(candidate);
    assert.throws(() => upgradeState(candidate), status(503));
    assert.deepEqual(candidate, before);
  }
  const v2 = seed(now);
  v2.appointments[0].duration = null;
  const before = structuredClone(v2);
  assert.throws(() => upgradeState(v2), status(503));
  assert.deepEqual(v2, before);
});
test("edited service duration and price never change existing bookings, lookup or occupied bays", () => {
  const s = seed(now),
    first = book(s, booking(1), now);
  book(s, booking(2), now);
  const original = s.services[0].name;
  act(
    s,
    {
      ...s.services[0],
      kind: "save_service",
      name: "Servicio renombrado",
      duration: 30,
      price_cents: 19900,
    },
    now,
  );
  assert.ok(!slots(s, day, 1, now).includes("09:30"));
  assert.ok(slots(s, day, 1, now).includes("10:00"));
  assert.equal(
    lookup(s, { reference: first.reference, phone: "688000001" }).service,
    original,
  );
  assert.equal(s.appointments.at(-1).duration, 60);
  assert.equal(s.appointments.at(-1).quoted_price_cents, 8900);
  book(s, { ...booking(3), time: "10:00" }, now);
  assert.equal(s.appointments.at(-1).duration, 30);
  assert.equal(s.appointments.at(-1).quoted_price_cents, 19900);
  assert.equal(s.appointments.at(-1).service_name, "Servicio renombrado");
});
test("inactive services reject new reservations without cancelling existing appointments", () => {
  const s = seed(now),
    b = book(s, booking(1), now);
  const count = s.appointments.length;
  act(s, { ...s.services[0], kind: "save_service", active: false }, now);
  assert.throws(() => slots(s, day, 1, now), status(422));
  assert.equal(s.appointments.length, count);
  assert.equal(
    lookup(s, { reference: b.reference, phone: "688000001" }).status,
    "confirmada",
  );
  act(s, { ...s.services[0], kind: "save_service", active: true }, now);
  assert.ok(slots(s, day, 1, now).length);
});
test("catalogue validation rejects bad IDs, flags, duration, icons and money without changing state", () => {
  const s = seed(now);
  for (const patch of [
    { duration: 45 },
    { duration: "60" },
    { price_cents: -1 },
    { price_cents: 10.5 },
    { active: "true" },
    { icon: "<script>" },
    { description: "a" },
  ]) {
    const before = structuredClone(s);
    assert.throws(() => act(s, { ...service, ...patch }, now), status(422));
    assert.deepEqual(s, before);
  }
  assert.throws(() => act(s, { ...service, id: 999 }, now), status(404));
  assert.throws(
    () => act(s, { ...technician, color: "unknown" }, now),
    status(422),
  );
  const item = act(s, service, now);
  const id = item.id;
  const count = s.services.length;
  act(s, { ...item, kind: "save_service", name: "Nombre actualizado" }, now);
  assert.equal(s.services.length, count);
  assert.equal(item.id, id);
  assert.equal(item.name, "Nombre actualizado");
});
test("inactive technicians cannot receive work and cannot be deactivated with open orders", () => {
  const s = seed(now);
  let t = act(s, technician, now);
  const order = {
    kind: "create_order",
    vehicle_id: 11,
    technician_id: t.id,
    title: "Trabajo de prueba",
    estimate_cents: 5000,
  };
  act(s, { ...t, kind: "save_technician", active: false }, now);
  assert.throws(() => act(s, order, now), status(409));
  act(s, { ...t, kind: "save_technician", active: true }, now);
  const o = act(s, order, now);
  const before = structuredClone(s);
  assert.throws(
    () => act(s, { ...t, kind: "save_technician", active: false }, now),
    status(409),
  );
  assert.deepEqual(s, before);
  for (const state of ["en_curso", "listo"])
    act(s, { kind: "set_order_status", id: o.id, status: state }, now);
  act(s, { ...t, kind: "save_technician", active: false }, now);
  assert.equal(s.technicians.at(-1).active, false);
  assert.equal(s.orders.at(-1).technician_id, t.id);
  assert.throws(
    () =>
      act(
        s,
        { ...s.orders[0], kind: "update_order", technician_id: t.id },
        now,
      ),
    status(409),
  );
});
