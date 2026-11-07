import { validateOrderMaterials } from "./order-materials.mjs";
import { problem } from "./shared.mjs";
import { validatePurchasingState } from "./purchasing.mjs";
export function upgradeState(state) {
  const s = structuredClone(state),
    version = s.schema_version === undefined ? 1 : s.schema_version;
  if (![1, 2, 3, 4].includes(version))
    problem(503, "Versión de datos no compatible; no se ha modificado la base");
  for (const collection of [
    "customers",
    "vehicles",
    "services",
    "technicians",
    "orders",
    "appointments",
    "invoices",
    "inventory",
    "activity",
  ]) {
    if (
      !Array.isArray(s[collection]) ||
      s[collection].some(
        (item) => !item || typeof item !== "object" || Array.isArray(item),
      )
    )
      problem(503, `Colección no válida: ${collection}`);
  }
  for (const service of s.services) {
    if (
      ![30, 60, 90].includes(service.duration) ||
      !Number.isSafeInteger(service.price_cents) ||
      service.price_cents < 0 ||
      typeof service.name !== "string" ||
      typeof service.active !== "boolean"
    )
      problem(503, "Servicio persistido no válido");
  }
  for (const t of s.technicians) {
    if (version === 1) {
      if (t.active === undefined) t.active = true;
      delete t.initials;
    }
    if (typeof t.active !== "boolean")
      problem(503, "Estado de técnico no válido");
  }
  for (const a of s.appointments) {
    const service = s.services.find((x) => x.id === a.service_id);
    if (!service) problem(503, "La cita referencia un servicio inexistente");
    if (version === 1) {
      for (const [target, source] of [
        ["duration", "duration"],
        ["service_name", "name"],
        ["quoted_price_cents", "price_cents"],
      ])
        if (a[target] === undefined) a[target] = service[source];
    }
    if (
      ![30, 60, 90].includes(a.duration) ||
      typeof a.service_name !== "string" ||
      !Number.isSafeInteger(a.quoted_price_cents) ||
      a.quoted_price_cents < 0
    )
      problem(503, "Condiciones de cita persistidas no válidas");
  }
  for (const name of ["suppliers", "purchase_orders", "stock_movements"]) {
    if (version < 3 && s[name] === undefined) s[name] = [];
    if (
      !Array.isArray(s[name]) ||
      s[name].some((x) => !x || typeof x !== "object" || Array.isArray(x))
    )
      problem(503, `Colección de compras no válida: ${name}`);
  }
  if (version < 4) {
    for (const o of s.orders)
      for (const [k, value] of Object.entries({
        pricing_mode: "manual",
        labor_cents: 0,
        parts: [],
        materials_consumed: false,
      }))
        if (o[k] === undefined) o[k] = structuredClone(value);
    for (const m of s.stock_movements)
      if (m.work_order_id === undefined) m.work_order_id = null;
  }
  validateOrderMaterials(s);
  validatePurchasingState(s);
  s.schema_version = 4;
  const changed = JSON.stringify(s) !== JSON.stringify(state);
  Object.assign(state, s);
  return changed;
}
