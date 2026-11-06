import {
  problem,
  today,
  text,
  num,
  find,
  add,
  phone,
  email,
  notes,
} from "./shared.mjs";
const MAX = 100000000;
export function recordMovement(
  s,
  item,
  delta,
  source,
  reason,
  purchase_order_id,
  now,
) {
  return add(s, "stock_movements", {
    inventory_id: item.id,
    sku: item.sku,
    item_name: item.name,
    delta,
    balance: item.quantity,
    source,
    reason,
    purchase_order_id,
    created_at: now.toISOString(),
  });
}
function lines(s, v) {
  if (!Array.isArray(v.lines) || !v.lines.length || v.lines.length > 25)
    problem(422, "El pedido debe tener entre 1 y 25 referencias");
  const ids = new Set();
  let total = 0;
  const result = v.lines.map((line) => {
    if (
      !line ||
      typeof line !== "object" ||
      Array.isArray(line) ||
      Object.keys(line).some(
        (k) => !["inventory_id", "quantity", "unit_cost_cents"].includes(k),
      )
    )
      problem(422, "Líneas de pedido no válidas");
    const inventory_id = num(line, "inventory_id"),
      quantity = num(line, "quantity", 1, 100000),
      unit_cost_cents = num(line, "unit_cost_cents", 0, MAX);
    if (ids.has(inventory_id))
      problem(422, "Referencias repetidas, cantidades o costes no válidos");
    ids.add(inventory_id);
    const item = find(s, "inventory", inventory_id);
    total += quantity * unit_cost_cents;
    if (total > MAX) problem(422, "Importe de pedido demasiado alto");
    return {
      inventory_id,
      sku: item.sku,
      name: item.name,
      quantity,
      unit_cost_cents,
    };
  });
  return { lines: result, total_cents: total };
}
export function purchasing(s, v, now) {
  switch (v.kind) {
    case "save_supplier": {
      const old = "id" in v ? find(s, "suppliers", num(v, "id")) : null;
      if (typeof v.active !== "boolean")
        problem(422, "Estado de proveedor no válido");
      if (
        old &&
        !v.active &&
        s.purchase_orders.some(
          (p) =>
            p.supplier_id === old.id &&
            ["borrador", "pedido"].includes(p.status),
        )
      )
        problem(
          409,
          "Termina o cancela los pedidos abiertos antes de desactivar al proveedor",
        );
      const value = {
        name: text(v, "name", 2),
        phone: phone(v),
        email: email(v),
        address: text(v, "address", 5, 180),
        notes: notes(v),
        active: v.active,
      };
      return old ? Object.assign(old, value) : add(s, "suppliers", value);
    }
    case "save_purchase_order": {
      const old = "id" in v ? find(s, "purchase_orders", num(v, "id")) : null;
      if (old && old.status !== "borrador")
        problem(409, "Solo se pueden editar pedidos en borrador");
      const supplier = find(s, "suppliers", num(v, "supplier_id"));
      if (!supplier.active) problem(409, "Selecciona un proveedor activo");
      const value = {
        supplier_id: supplier.id,
        supplier_name: supplier.name,
        ...lines(s, v),
        notes: notes(v),
        status: "borrador",
        date: old?.date ?? today(now),
      };
      return old
        ? Object.assign(old, value)
        : add(s, "purchase_orders", {
            ...value,
            number: `PC-${today(now).slice(0, 4)}-${s.next_id}`,
          });
    }
    case "set_purchase_status": {
      const order = find(s, "purchase_orders", num(v, "id")),
        target = text(v, "status", 1, 20);
      if (
        !(
          {
            borrador: ["pedido", "cancelado"],
            pedido: ["recibido", "cancelado"],
          }[order.status] || []
        ).includes(target)
      )
        problem(409, "Transición de pedido no permitida");
      if (
        target === "pedido" &&
        !find(s, "suppliers", order.supplier_id).active
      )
        problem(409, "Selecciona un proveedor activo");
      if (target === "recibido") {
        const changes = order.lines.map((line) => {
          const item = find(s, "inventory", line.inventory_id);
          const balance = item.quantity + line.quantity;
          if (balance > 100000)
            problem(
              409,
              "La recepción supera el stock máximo de una referencia",
            );
          return { item, balance, delta: line.quantity };
        });
        for (const { item, balance, delta } of changes) {
          item.quantity = balance;
          recordMovement(
            s,
            item,
            delta,
            "purchase",
            `Recepción ${order.number}`,
            order.id,
            now,
          );
        }
        order.received_date = today(now);
      }
      order.status = target;
      return order;
    }
    default:
      problem(422, "Acción no reconocida");
  }
}
export function validatePurchasingState(s) {
  const invalid = (message) => problem(503, message);
  for (const collection of [
    "suppliers",
    "purchase_orders",
    "stock_movements",
  ]) {
    const ids = new Set();
    for (const row of s[collection]) {
      if (!Number.isSafeInteger(row.id) || row.id < 1 || ids.has(row.id))
        invalid("Identificadores de compras no válidos");
      ids.add(row.id);
    }
  }
  for (const supplier of s.suppliers) {
    try {
      text(supplier, "name", 2);
      phone(supplier);
      email(supplier);
      text(supplier, "address", 5, 180);
      notes(supplier);
    } catch {
      invalid("Proveedor persistido no válido");
    }
    if (typeof supplier.active !== "boolean")
      invalid("Proveedor persistido no válido");
  }
  const validDate = (v) =>
    typeof v === "string" &&
    /^\d{4}-\d{2}-\d{2}$/.test(v) &&
    Number.isFinite(Date.parse(v + "T12:00Z")) &&
    new Date(v + "T12:00Z").toISOString().slice(0, 10) === v;
  for (const order of s.purchase_orders) {
    if (
      !s.suppliers.some((p) => p.id === order.supplier_id) ||
      !["borrador", "pedido", "recibido", "cancelado"].includes(order.status) ||
      typeof order.number !== "string" ||
      typeof order.supplier_name !== "string" ||
      !validDate(order.date) ||
      (order.status === "recibido" && !validDate(order.received_date)) ||
      !Array.isArray(order.lines) ||
      !order.lines.length ||
      order.lines.length > 25
    )
      invalid("Pedido persistido no válido");
    let total = 0;
    const ids = new Set();
    for (const line of order.lines) {
      if (
        !line ||
        typeof line !== "object" ||
        !Number.isSafeInteger(line.inventory_id) ||
        ids.has(line.inventory_id) ||
        !s.inventory.some((i) => i.id === line.inventory_id) ||
        typeof line.sku !== "string" ||
        typeof line.name !== "string" ||
        !Number.isSafeInteger(line.quantity) ||
        line.quantity < 1 ||
        line.quantity > 100000 ||
        !Number.isSafeInteger(line.unit_cost_cents) ||
        line.unit_cost_cents < 0 ||
        line.unit_cost_cents > MAX
      )
        invalid("Referencia de pedido no válida");
      ids.add(line.inventory_id);
      total += line.quantity * line.unit_cost_cents;
    }
    if (total > MAX || total !== order.total_cents)
      invalid("Total de pedido inconsistente");
  }
  for (const m of s.stock_movements) {
    if (
      !s.inventory.some((i) => i.id === m.inventory_id) ||
      !Number.isSafeInteger(m.delta) ||
      !m.delta ||
      Math.abs(m.delta) > 100000 ||
      !Number.isSafeInteger(m.balance) ||
      m.balance < 0 ||
      m.balance > 100000 ||
      !["initial", "manual", "correction", "purchase"].includes(m.source) ||
      typeof m.created_at !== "string" ||
      !/^\d{4}-\d{2}-\d{2}T/.test(m.created_at) ||
      !Number.isFinite(Date.parse(m.created_at)) ||
      typeof m.sku !== "string" ||
      typeof m.item_name !== "string" ||
      typeof m.reason !== "string"
    )
      invalid("Movimiento persistido no válido");
    if (
      m.source === "purchase" &&
      !s.purchase_orders.some(
        (p) => p.id === m.purchase_order_id && p.status === "recibido",
      )
    )
      invalid("Recepción sin pedido recibido");
  }
}
