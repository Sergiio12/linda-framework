import test from "node:test";
import assert from "node:assert/strict";
import { seed, act, upgradeState } from "./domain.mjs";
const now = new Date("2026-11-06T08:15:00Z");
const run = (s, v) => act(s, v, now),
  error = (code) => (e) => e.status === code;
const part = (inventory_id = 81, quantity = 2, unit_price_cents = 1234) => ({
  inventory_id,
  quantity,
  unit_price_cents,
});
function fixture() {
  const s = seed(now),
    o = run(s, {
      kind: "create_order",
      vehicle_id: 11,
      technician_id: 1,
      title: "Trabajo con materiales",
      estimate_cents: 9000,
    });
  const save = (parts = [part()], labor_cents = 5000) =>
    run(s, { kind: "save_order_breakdown", id: o.id, labor_cents, parts });
  const status = (value) =>
    run(s, { kind: "set_order_status", id: o.id, status: value });
  const consume = () => run(s, { kind: "consume_order_materials", id: o.id });
  return { s, o, save, status, consume };
}

test("v3 migration preserves manual estimates, invoice money and historical stock without inventing parts", () => {
  const s = seed(now);
  s.schema_version = 3;
  for (const o of s.orders)
    for (const k of [
      "pricing_mode",
      "labor_cents",
      "parts",
      "materials_consumed",
    ])
      delete o[k];
  const stock = structuredClone(s.inventory),
    invoices = structuredClone(s.invoices),
    amounts = s.orders.map((o) => o.estimate_cents);
  assert.equal(upgradeState(s), true);
  assert.equal(s.schema_version, 4);
  assert.deepEqual(s.inventory, stock);
  assert.deepEqual(s.invoices, invoices);
  assert.deepEqual(
    s.orders.map((o) => o.estimate_cents),
    amounts,
  );
  assert.ok(
    s.orders.every(
      (o) =>
        o.pricing_mode === "manual" && !o.parts.length && !o.materials_consumed,
    ),
  );
  assert.equal(s.stock_movements.length, 0);
  assert.equal(upgradeState(s), false);
});
test("breakdown stores snapshots and computes net amount without reserving or consuming stock", () => {
  const { s, o, save } = fixture(),
    before = structuredClone(s.inventory),
    original = s.inventory[0].name;
  save();
  assert.equal(o.pricing_mode, "detailed");
  assert.equal(o.estimate_cents, 7468);
  assert.equal(o.parts[0].name, original);
  assert.deepEqual(s.inventory, before);
  assert.equal(s.stock_movements.length, 0);
  run(s, {
    ...s.inventory[0],
    kind: "update_inventory",
    name: "Pieza renombrada",
    price_cents: 99999,
  });
  assert.equal(o.parts[0].name, original);
  assert.equal(o.parts[0].unit_price_cents, 1234);
  assert.equal(o.estimate_cents, 7468);
  assert.equal(upgradeState(s), false);
});
test("invalid prices, duplicate references, line shapes and excessive totals roll back completely", () => {
  const { s, save } = fixture();
  for (const parts of [
    null,
    {},
    [null],
    [{ ...part(), unknown: true }],
    [part(), part()],
    [part(-1)],
    [part(81, 0)],
    [part(81, 1.5)],
    [part(81, 1, -1)],
    [part(81, 1, 1.5)],
    [part(81, 100000, 100000000)],
    Array(26).fill(part()),
  ]) {
    const before = structuredClone(s);
    assert.throws(() => save(parts), error(422));
    assert.deepEqual(s, before);
  }
  assert.throws(() => save([part(99999)]), error(404));
  assert.throws(() => save([], NaN), error(422));
  assert.throws(() => save([], 100000001), error(422));
});
test("service-only breakdown advances and invoices without fabricated stock consumption", () => {
  const { s, o, save, status, consume } = fixture();
  save([], 10101);
  status("en_curso");
  assert.throws(consume, error(409));
  status("listo");
  const i = run(s, { kind: "create_invoice", order_id: o.id });
  assert.equal(i.subtotal_cents, 10101);
  assert.equal(i.tax_cents, 2121);
  assert.equal(i.total_cents, 12222);
  assert.equal(i.pricing_mode, "detailed");
  assert.deepEqual(i.parts, []);
  assert.equal(s.stock_movements.length, 0);
  assert.equal(upgradeState(s), false);
});
test("all material stock is checked first; failed consumption and finishing roll back", () => {
  const { s, save, status, consume } = fixture();
  save([part(81, 2), part(82, 100000, 0)]);
  assert.throws(consume, error(409));
  status("en_curso");
  const before = structuredClone(s);
  assert.throws(consume, error(409));
  assert.deepEqual(s, before);
  assert.throws(() => status("listo"), error(409));
  assert.deepEqual(s, before);
});
test("explicit consumption decrements once, locks breakdown/vehicle, and links signed ledger entries", () => {
  const { s, o, save, status, consume } = fixture();
  save();
  const initial = s.inventory[0].quantity;
  status("en_curso");
  consume();
  assert.equal(s.inventory[0].quantity, initial - 2);
  assert.equal(o.materials_consumed, true);
  assert.equal(o.consumed_date, "2026-11-06");
  assert.equal(s.stock_movements.length, 1);
  assert.equal(s.stock_movements[0].source, "work_order");
  assert.equal(s.stock_movements[0].work_order_id, o.id);
  assert.equal(s.stock_movements[0].delta, -2);
  assert.equal(s.stock_movements[0].balance, initial - 2);
  const before = structuredClone(s);
  assert.throws(consume, error(409));
  assert.throws(() => save([], 1), error(409));
  assert.throws(
    () => run(s, { ...o, kind: "update_order", vehicle_id: 12 }),
    error(409),
  );
  assert.throws(
    () => run(s, { ...o, kind: "update_order", estimate_cents: 1 }),
    error(409),
  );
  assert.deepEqual(s, before);
  run(s, { ...o, kind: "update_order", notes: "Nota corregida" });
  assert.equal(o.notes, "Nota corregida");
  assert.equal(upgradeState(s), false);
});
test("invoice copies original part prices and has correct tax; closed or invoiced records reject changes", () => {
  const { s, o, save, status, consume } = fixture();
  save();
  status("en_curso");
  consume();
  status("listo");
  const i = run(s, { kind: "create_invoice", order_id: o.id });
  assert.equal(i.subtotal_cents, 7468);
  assert.equal(i.tax_cents, 1568);
  assert.equal(i.total_cents, 9036);
  assert.equal(i.labor_cents, 5000);
  assert.equal(i.order_title, o.title);
  assert.deepEqual(i.parts, o.parts);
  assert.notEqual(i.parts, o.parts);
  const snapshot = structuredClone(i);
  run(s, {
    ...s.inventory[0],
    kind: "update_inventory",
    name: "Nombre posterior",
    price_cents: 99999,
  });
  assert.deepEqual(i, snapshot);
  assert.throws(() => save([], 0), error(409));
  assert.throws(consume, error(409));
  status("entregado");
  assert.equal(upgradeState(s), false);
});
test("manual and calculated order edits cannot bypass frozen amount or consumed vehicle guard", () => {
  const { s, o, save } = fixture();
  run(s, { ...o, kind: "update_order", estimate_cents: 1234 });
  assert.equal(o.estimate_cents, 1234);
  save();
  const before = structuredClone(s);
  assert.throws(
    () => run(s, { ...o, kind: "update_order", estimate_cents: 1 }),
    error(409),
  );
  assert.deepEqual(s, before);
  run(s, { ...o, kind: "update_order", title: "Título corregido" });
  assert.equal(o.title, "Título corregido");
});
test("startup rejects inconsistent calculations, fabricated consumption, corrupt dates and ledger links atomically", () => {
  const { s, o, save, status, consume } = fixture();
  save();
  status("en_curso");
  consume();
  assert.equal(upgradeState(s), false);
  for (const corrupt of [
    (s) => s.orders.at(-1).estimate_cents++,
    (s) => s.orders.at(-1).parts.push(s.orders.at(-1).parts[0]),
    (s) => (s.orders.at(-1).materials_consumed = false),
    (s) => (s.orders.at(-1).consumed_date = "2026-02-30"),
    (s) => (s.stock_movements[0].delta = -1),
    (s) => (s.stock_movements[0].work_order_id = 99999),
    (s) => s.stock_movements.push({ ...s.stock_movements[0], id: s.next_id++ }),
    (s) => (s.stock_movements[0].source = "manual"),
  ]) {
    const invalid = structuredClone(s);
    corrupt(invalid);
    const before = structuredClone(invalid);
    assert.throws(() => upgradeState(invalid), error(503));
    assert.deepEqual(invalid, before);
  }
  const invalid = structuredClone(s);
  invalid.orders.at(-1).id = o.id;
  invalid.stock_movements = [];
  const before = structuredClone(invalid);
  assert.throws(() => upgradeState(invalid), error(503));
  assert.deepEqual(invalid, before);
});
