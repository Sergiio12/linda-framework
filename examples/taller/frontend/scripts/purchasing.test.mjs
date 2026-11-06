import test from "node:test";
import assert from "node:assert/strict";
import { seed, act, upgradeState } from "./domain.mjs";
const now = new Date("2026-11-06T08:15:00Z");
const error = (code) => (e) => e.status === code;
const run = (s, input) => act(s, input, now);
const supplier = {
  kind: "save_supplier",
  name: "Recambios de prueba",
  phone: "927123456",
  email: "compras@example.test",
  address: "Calle de pruebas, 12",
  notes: "Contacto de almacén",
  active: true,
};
function fixture() {
  const s = seed(now),
    vendor = run(s, supplier);
  return {
    s,
    vendor,
    order: () =>
      run(s, {
        kind: "save_purchase_order",
        supplier_id: vendor.id,
        notes: "Entrega completa",
        lines: [
          { inventory_id: 81, quantity: 3, unit_cost_cents: 1234 },
          { inventory_id: 82, quantity: 2, unit_cost_cents: 2500 },
        ],
      }),
  };
}
const status = (s, p, state) =>
  run(s, { kind: "set_purchase_status", id: p.id, status: state });

test("legacy migration adds no fabricated suppliers, orders or stock history; current schema is idempotent", () => {
  const s = seed(now);
  s.schema_version = 2;
  for (const k of ["suppliers", "purchase_orders", "stock_movements"])
    delete s[k];
  const stock = structuredClone(s.inventory),
    appointments = structuredClone(s.appointments);
  assert.equal(upgradeState(s), true);
  assert.equal(s.schema_version, 4);
  assert.deepEqual(s.inventory, stock);
  assert.deepEqual(s.appointments, appointments);
  assert.deepEqual(s.suppliers, []);
  assert.deepEqual(s.stock_movements, []);
  assert.equal(upgradeState(s), false);
});
test("supplier create/edit preserves ID; active and contact fields are strict", () => {
  const { s, vendor } = fixture();
  const count = s.suppliers.length;
  run(s, {
    ...vendor,
    kind: "save_supplier",
    name: "Nombre corregido",
    active: false,
  });
  assert.equal(s.suppliers.length, count);
  assert.equal(s.suppliers[0].id, vendor.id);
  for (const patch of [
    { active: "false" },
    { phone: "invalid" },
    { email: "invalid" },
    { address: "a" },
    { name: "x" },
  ]) {
    const before = structuredClone(s);
    assert.throws(() => run(s, { ...supplier, ...patch }), error(422));
    assert.deepEqual(s, before);
  }
  assert.throws(() => run(s, { ...supplier, id: 99999 }), error(404));
});
test("draft edit freezes supplier/items/costs, calculates integer base and only receipt changes stock", () => {
  const { s, vendor, order } = fixture(),
    before = structuredClone(s.inventory),
    p = order();
  assert.equal(p.total_cents, 8702);
  assert.equal(p.status, "borrador");
  assert.deepEqual(s.inventory, before);
  const oldName = p.supplier_name,
    sku = p.lines[0].sku;
  run(s, { ...vendor, kind: "save_supplier", name: "Proveedor renombrado" });
  run(s, {
    ...s.inventory[0],
    kind: "update_inventory",
    sku: "NUEVA-REF",
    name: "Recambio renombrado",
  });
  assert.equal(p.supplier_name, oldName);
  assert.equal(p.lines[0].sku, sku);
  status(s, p, "pedido");
  assert.deepEqual(
    s.inventory.map((i) => i.quantity),
    before.map((i) => i.quantity),
  );
  status(s, p, "recibido");
  assert.equal(s.inventory[0].quantity, before[0].quantity + 3);
  assert.equal(s.inventory[1].quantity, before[1].quantity + 2);
  assert.equal(s.inventory[0].price_cents, before[0].price_cents);
  assert.equal(s.stock_movements.length, 2);
  assert.ok(s.stock_movements.every((m) => m.purchase_order_id === p.id));
  assert.equal(p.received_date, "2026-11-06");
  assert.equal(upgradeState(s), false);
});
test("draft editing retains identifier, number and date; supplier cannot deactivate with open orders", () => {
  const { s, vendor, order } = fixture(),
    p = order(),
    id = p.id,
    number = p.number,
    date = p.date;
  run(s, {
    kind: "save_purchase_order",
    id,
    supplier_id: vendor.id,
    lines: [{ inventory_id: 81, quantity: 4, unit_cost_cents: 101 }],
  });
  assert.equal(s.purchase_orders.length, 1);
  assert.equal(p.id, id);
  assert.equal(p.number, number);
  assert.equal(p.date, date);
  assert.equal(p.total_cents, 404);
  assert.throws(
    () => run(s, { ...vendor, kind: "save_supplier", active: false }),
    error(409),
  );
  status(s, p, "pedido");
  assert.throws(
    () => run(s, { ...vendor, kind: "save_supplier", active: false }),
    error(409),
  );
  const before = structuredClone(s);
  assert.throws(
    () =>
      run(s, {
        kind: "save_purchase_order",
        id,
        supplier_id: vendor.id,
        lines: [{ inventory_id: 81, quantity: 1, unit_cost_cents: 1 }],
      }),
    error(409),
  );
  assert.deepEqual(s, before);
  status(s, p, "cancelado");
  run(s, { ...vendor, kind: "save_supplier", active: false });
  assert.throws(order, error(409));
  assert.equal(s.stock_movements.length, 0);
});
test("all invalid lines, duplicate items, unknown references and excessive totals roll back before changes", () => {
  const { s, vendor } = fixture();
  const valid = { inventory_id: 81, quantity: 1, unit_cost_cents: 100 };
  for (const lines of [
    [],
    null,
    Array(26).fill(valid),
    [valid, valid],
    [{ ...valid, quantity: 0 }],
    [{ ...valid, inventory_id: -1 }],
    [{ ...valid, quantity: 1.5 }],
    [{ ...valid, quantity: "1" }],
    [{ ...valid, unit_cost_cents: -1 }],
    [{ ...valid, unit_cost_cents: 0.5 }],
    [{ ...valid, unexpected: true }],
    [{ ...valid, quantity: 100000, unit_cost_cents: 100000000 }],
    [null],
  ]) {
    const before = structuredClone(s);
    assert.throws(
      () =>
        run(s, { kind: "save_purchase_order", supplier_id: vendor.id, lines }),
      error(422),
    );
    assert.deepEqual(s, before);
  }
  assert.throws(
    () =>
      run(s, {
        kind: "save_purchase_order",
        supplier_id: vendor.id,
        lines: [{ ...valid, inventory_id: 99999 }],
      }),
    error(404),
  );
});
test("receiving checks every line first, and retries never double-increment stock", () => {
  const { s, order } = fixture(),
    p = order();
  status(s, p, "pedido");
  run(s, { ...s.inventory[1], kind: "update_inventory", quantity: 100000 });
  const before = structuredClone(s);
  assert.throws(() => status(s, p, "recibido"), error(409));
  assert.deepEqual(s, before);
  run(s, { ...s.inventory[1], kind: "update_inventory", quantity: 99998 });
  status(s, p, "recibido");
  const received = structuredClone(s);
  for (const target of ["recibido", "pedido", "cancelado", "borrador"]) {
    assert.throws(() => status(s, p, target), error(409));
    assert.deepEqual(s, received);
  }
});
test("draft cannot receive directly; cancelled orders never change inventory", () => {
  const { s, order } = fixture(),
    p = order(),
    stock = structuredClone(s.inventory);
  assert.throws(() => status(s, p, "recibido"), error(409));
  status(s, p, "cancelado");
  assert.deepEqual(s.inventory, stock);
  assert.throws(() => status(s, p, "pedido"), error(409));
  assert.equal(s.stock_movements.length, 0);
});
test("manual stock edits produce signed balances and immutable snapshots; failed/zero adjustments produce none", () => {
  const s = seed(now),
    i = s.inventory[0],
    initial = i.quantity;
  run(s, {
    kind: "adjust_stock",
    id: i.id,
    delta: 2,
    reason: "Recuento de almacén",
  });
  assert.equal(s.stock_movements[0].delta, 2);
  assert.equal(s.stock_movements[0].balance, initial + 2);
  const snapshot = structuredClone(s.stock_movements[0]);
  run(s, { ...i, kind: "update_inventory", quantity: 1, name: "Nombre nuevo" });
  assert.equal(s.stock_movements.at(-1).source, "correction");
  assert.deepEqual(s.stock_movements[0], snapshot);
  const before = structuredClone(s);
  assert.throws(
    () => run(s, { kind: "adjust_stock", id: i.id, delta: -2 }),
    error(409),
  );
  assert.deepEqual(s, before);
  run(s, { kind: "adjust_stock", id: i.id, delta: 0 });
  assert.equal(s.stock_movements.length, 2);
  const added = run(s, {
    kind: "save_inventory",
    name: "Pieza nueva",
    sku: "NUEVA",
    quantity: 5,
    min_stock: 1,
    price_cents: 100,
  });
  assert.equal(s.stock_movements.at(-1).source, "initial");
  assert.equal(s.stock_movements.at(-1).inventory_id, added.id);
  assert.equal(upgradeState(s), false);
});
test("startup refuses corrupted purchase totals, duplicate IDs and invalid movement references atomically", () => {
  const { s, order } = fixture(),
    p = order();
  status(s, p, "pedido");
  status(s, p, "recibido");
  for (const mutate of [
    (s) => s.purchase_orders[0].total_cents++,
    (s) => s.purchase_orders[0].lines.push(s.purchase_orders[0].lines[0]),
    (s) => s.suppliers.push(s.suppliers[0]),
    (s) => (s.stock_movements[0].balance = -1),
    (s) => (s.stock_movements[0].purchase_order_id = 99999),
    (s) => (s.purchase_orders[0].status = "invalid"),
    (s) => (s.stock_movements = null),
    (s) => (s.stock_movements[0].created_at = "not-a-date"),
    (s) => (s.purchase_orders[0].date = "2026-02-30"),
    (s) => (s.purchase_orders[0].received_date = null),
  ]) {
    const invalid = structuredClone(s);
    mutate(invalid);
    const before = structuredClone(invalid);
    assert.throws(() => upgradeState(invalid), error(503));
    assert.deepEqual(invalid, before);
  }
});
