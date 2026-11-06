import { problem, num, find, today } from "./shared.mjs";
import { recordMovement } from "./stock.mjs";
const MAX = 100000000;
const editable = (s, o) => {
  if (
    !["pendiente", "en_curso"].includes(o.status) ||
    s.invoices.some((i) => i.order_id === o.id)
  )
    problem(409, "La orden está cerrada o facturada");
};
export function ensureConsumed(o) {
  if (o.parts.length && !o.materials_consumed)
    problem(
      409,
      "Registra el consumo de materiales antes de terminar la orden",
    );
}
export function orderMaterials(s, v, now) {
  const o = find(s, "orders", num(v, "id"));
  editable(s, o);
  if (v.kind === "save_order_breakdown") {
    if (o.materials_consumed)
      problem(409, "El desglose está bloqueado después del consumo");
    const labor_cents = num(v, "labor_cents", 0, MAX);
    if (!Array.isArray(v.parts) || v.parts.length > 25)
      problem(422, "El desglose admite hasta 25 referencias");
    let total = labor_cents;
    const ids = new Set();
    const parts = v.parts.map((line) => {
      if (
        !line ||
        typeof line !== "object" ||
        Array.isArray(line) ||
        Object.keys(line).some(
          (k) => !["inventory_id", "quantity", "unit_price_cents"].includes(k),
        )
      )
        problem(422, "Materiales no válidos");
      const inventory_id = num(line, "inventory_id"),
        quantity = num(line, "quantity", 1, 100000),
        unit_price_cents = num(line, "unit_price_cents", 0, MAX);
      if (ids.has(inventory_id))
        problem(422, "Referencias repetidas, cantidades o precios no válidos");
      ids.add(inventory_id);
      const item = find(s, "inventory", inventory_id);
      total += quantity * unit_price_cents;
      if (total > MAX)
        problem(422, "El importe del desglose es demasiado alto");
      return {
        inventory_id,
        sku: item.sku,
        name: item.name,
        quantity,
        unit_price_cents,
      };
    });
    Object.assign(o, {
      pricing_mode: "detailed",
      labor_cents,
      parts,
      estimate_cents: total,
    });
    return o;
  }
  if (v.kind === "consume_order_materials") {
    if (o.status !== "en_curso" || o.materials_consumed || !o.parts.length)
      problem(
        409,
        "Solo se pueden consumir una vez los materiales de una orden en curso",
      );
    if (!find(s, "technicians", o.technician_id).active)
      problem(409, "Selecciona un técnico activo");
    const changes = o.parts.map((line) => {
      const item = find(s, "inventory", line.inventory_id);
      if (item.quantity < line.quantity)
        problem(409, `Stock insuficiente para ${line.sku}`);
      return { item, quantity: line.quantity };
    });
    for (const { item, quantity } of changes) {
      item.quantity -= quantity;
      recordMovement(
        s,
        item,
        -quantity,
        "work_order",
        `Consumo OT-${o.id}`,
        null,
        now,
        o.id,
      );
    }
    o.materials_consumed = true;
    o.consumed_date = today(now);
    return o;
  }
  problem(422, "Acción no reconocida");
}
export function validateOrderMaterials(s) {
  const invalid = (message) => problem(503, message);
  for (const o of s.orders) {
    if (
      !Array.isArray(o.parts) ||
      o.parts.length > 25 ||
      typeof o.materials_consumed !== "boolean" ||
      !Number.isSafeInteger(o.labor_cents) ||
      o.labor_cents < 0 ||
      o.labor_cents > MAX ||
      !Number.isSafeInteger(o.estimate_cents) ||
      o.estimate_cents < 0 ||
      o.estimate_cents > MAX
    )
      invalid("Desglose de orden no válido");
    let total = o.labor_cents;
    const ids = new Set();
    for (const p of o.parts) {
      if (
        !p ||
        !Number.isSafeInteger(p.inventory_id) ||
        p.inventory_id < 1 ||
        ids.has(p.inventory_id) ||
        !s.inventory.some((i) => i.id === p.inventory_id) ||
        typeof p.sku !== "string" ||
        typeof p.name !== "string" ||
        !Number.isSafeInteger(p.quantity) ||
        p.quantity < 1 ||
        p.quantity > 100000 ||
        !Number.isSafeInteger(p.unit_price_cents) ||
        p.unit_price_cents < 0 ||
        p.unit_price_cents > MAX
      )
        invalid("Referencia de orden no válida");
      ids.add(p.inventory_id);
      total += p.quantity * p.unit_price_cents;
    }
    if (
      total > MAX ||
      !(
        (o.pricing_mode === "manual" &&
          !o.parts.length &&
          !o.labor_cents &&
          !o.materials_consumed) ||
        (o.pricing_mode === "detailed" && o.estimate_cents === total)
      )
    )
      invalid("Desglose de orden inconsistente");
    const movements = s.stock_movements.filter(
      (m) => m.source === "work_order" && m.work_order_id === o.id,
    );
    if (o.materials_consumed) {
      if (
        !o.parts.length ||
        movements.length !== o.parts.length ||
        !["en_curso", "listo", "entregado"].includes(o.status) ||
        typeof o.consumed_date !== "string" ||
        !/^\d{4}-\d{2}-\d{2}$/.test(o.consumed_date) ||
        !Number.isFinite(Date.parse(o.consumed_date + "T12:00Z")) ||
        new Date(o.consumed_date + "T12:00Z").toISOString().slice(0, 10) !==
          o.consumed_date
      )
        invalid("Consumo de orden inconsistente");
      for (const p of o.parts)
        if (
          movements.filter(
            (m) => m.inventory_id === p.inventory_id && m.delta === -p.quantity,
          ).length !== 1
        )
          invalid("Movimiento de consumo inconsistente");
    } else if (
      movements.length ||
      (o.parts.length && ["listo", "entregado"].includes(o.status))
    )
      invalid("Hay materiales sin confirmar en una orden");
  }
  for (const m of s.stock_movements) {
    if (m.source === "work_order") {
      if (
        !s.orders.some(
          (o) => o.id === m.work_order_id && o.materials_consumed,
        ) ||
        !Number.isSafeInteger(m.delta) ||
        m.delta >= 0 ||
        m.purchase_order_id !== null
      )
        invalid("Movimiento sin orden de consumo");
    } else if (m.work_order_id != null)
      invalid("Enlace de orden en un movimiento incompatible");
  }
}
