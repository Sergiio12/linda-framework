import {
  problem,
  today,
  text,
  num,
  find,
  add,
  phone,
  email,
  plate,
  notes,
} from "./domain/shared.mjs";
import { upgradeState } from "./domain/migration.mjs";
import { catalogue } from "./domain/catalogue.mjs";
import { purchasing } from "./domain/purchasing.mjs";
import { recordMovement } from "./domain/stock.mjs";
import { orderMaterials, ensureConsumed } from "./domain/order-materials.mjs";
export { today, problem } from "./domain/shared.mjs";
export { upgradeState } from "./domain/migration.mjs";
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
const template = JSON.parse(
  readFileSync(new URL("../../data/seed.json", import.meta.url), "utf8"),
);
export function seed(now = new Date()) {
  const day = today(now);
  const yesterday = new Date(`${day}T12:00:00Z`);
  yesterday.setUTCDate(yesterday.getUTCDate() - 1);
  const state = JSON.parse(
    JSON.stringify(template)
      .replaceAll("TODAY", day)
      .replaceAll("D-1", yesterday.toISOString().slice(0, 10)),
  );
  upgradeState(state);
  return state;
}
const activeTechnician = (s, id) => {
  const technician = find(s, "technicians", id);
  if (!technician.active) problem(409, "Selecciona un técnico activo");
  return technician;
};
const minutes = (time) => {
  const m = /^(\d{2}):(00|30)$/.exec(time);
  return m && Number(m[1]) < 24 ? Number(m[1]) * 60 + Number(m[2]) : null;
};
export function slots(s, date, serviceId, now = new Date()) {
  const service = find(s, "services", serviceId);
  if (!service.active) problem(422, "Servicio no disponible");
  if (
    !/^\d{4}-\d{2}-\d{2}$/.test(date) ||
    Number.isNaN(Date.parse(`${date}T12:00:00Z`)) ||
    new Date(`${date}T12:00:00Z`).toISOString().slice(0, 10) !== date
  )
    problem(422, "Fecha no válida");
  const day = today(now),
    diff = (Date.parse(date) - Date.parse(day)) / 86400000;
  if (diff < 0 || diff > 90)
    problem(422, "Selecciona una fecha entre hoy y los próximos 90 días");
  if ([0, 6].includes(new Date(`${date}T12:00:00Z`).getUTCDay())) return [];
  const parts = new Intl.DateTimeFormat("en-GB", {
    timeZone: "Europe/Madrid",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  })
    .format(now)
    .split(":")
    .map(Number);
  const current = parts[0] * 60 + parts[1];
  const list = [];
  for (let start = 540; start + service.duration <= 1080; start += 30) {
    if (date === day && start <= current) continue;
    let full = false;
    for (let m = start; m < start + service.duration; m += 30) {
      const occupied = s.appointments.filter((a) => {
        const aStart = minutes(a.time);
        const duration = a.duration;
        return (
          a.date === date &&
          a.status !== "cancelada" &&
          aStart <= m &&
          m < aStart + duration
        );
      }).length;
      if (occupied >= 2) full = true;
    }
    if (!full)
      list.push(
        `${String(Math.floor(start / 60)).padStart(2, "0")}:${String(start % 60).padStart(2, "0")}`,
      );
  }
  return list;
}
function appointment(s, v, customerId, vehicleId, source, now) {
  const serviceId = num(v, "service_id"),
    date = text(v, "date", 10, 10),
    time = text(v, "time", 5, 5),
    memo = notes(v);
  if (!slots(s, date, serviceId, now).includes(time))
    problem(409, "Ese horario ya no está disponible. Elige otro.");
  const car = find(s, "vehicles", vehicleId);
  if (car.customer_id !== customerId)
    problem(422, "El vehículo no pertenece al cliente seleccionado");
  if (
    s.appointments.some(
      (a) =>
        a.vehicle_id === vehicleId &&
        a.date === date &&
        a.status !== "cancelada",
    )
  )
    problem(409, "El vehículo ya tiene una cita ese día");
  const service = find(s, "services", serviceId);
  return add(s, "appointments", {
    duration: service.duration,
    service_name: service.name,
    quoted_price_cents: service.price_cents,
    customer_id: customerId,
    vehicle_id: vehicleId,
    service_id: serviceId,
    date,
    time,
    status: "confirmada",
    notes: memo,
    reference: `NX-${randomUUID().replaceAll("-", "")}`,
    source,
  });
}
export function book(s, v, now = new Date()) {
  if (v.consent !== true)
    problem(422, "Debes aceptar el uso de tus datos para gestionar la cita");
  const name = text(v, "name", 2),
    p = phone(v),
    e = email(v),
    reg = plate(v),
    make = text(v, "make", 1, 60),
    model = text(v, "model", 1, 60);
  let c = s.customers.find((x) => x.phone === p),
    car = s.vehicles.find((x) => x.plate.replaceAll(" ", "") === reg);
  if (car && c?.id !== car.customer_id)
    problem(
      409,
      "No se puede registrar esa matrícula. Contacta con el taller.",
    );
  c ||= add(s, "customers", {
    name,
    phone: p,
    email: e,
    notes: "Reserva online",
  });
  car ||= add(s, "vehicles", {
    customer_id: c.id,
    make,
    model,
    plate: reg,
    year: 0,
    mileage: 0,
  });
  const a = appointment(s, v, c.id, car.id, "online", now);
  return {
    reference: a.reference,
    date: a.date,
    time: a.time,
    status: a.status,
  };
}
export function lookup(s, v) {
  const ref = text(v, "reference", 4, 80),
    p = phone(v);
  const a = s.appointments.find(
    (a) =>
      a.reference === ref &&
      s.customers.some((c) => c.id === a.customer_id && c.phone === p),
  );
  if (!a) problem(404, "No encontramos una cita con esos datos");
  return {
    reference: a.reference,
    date: a.date,
    time: a.time,
    status: a.status,
    service: a.service_name,
  };
}
export function act(s, v, now = new Date()) {
  let result;
  const kind = text(v, "kind", 1, 50);
  const day = today(now);
  const stockAction = [
    "save_inventory",
    "update_inventory",
    "adjust_stock",
  ].includes(kind);
  const previous =
    stockAction && kind !== "save_inventory"
      ? find(s, "inventory", num(v, "id")).quantity
      : 0;
  const source =
    kind === "save_inventory"
      ? "initial"
      : kind === "update_inventory"
        ? "correction"
        : "manual";
  const reason = stockAction
    ? v.reason === undefined
      ? {
          initial: "Stock inicial",
          correction: "Corrección de existencias",
          manual: "Ajuste manual",
        }[source]
      : text(v, "reason", 2, 240)
    : "";
  switch (kind) {
    case "save_service":
    case "save_technician":
      result = catalogue(s, v);
      break;
    case "save_order_breakdown":
    case "consume_order_materials":
      result = orderMaterials(s, v, now);
      break;
    case "save_supplier":
    case "save_purchase_order":
    case "set_purchase_status":
      result = purchasing(s, v, now);
      break;
    case "update_customer": {
      const c = find(s, "customers", num(v, "id")),
        p = phone(v);
      if (s.customers.some((x) => x.id !== c.id && x.phone === p))
        problem(409, "Ya existe un cliente con ese teléfono");
      Object.assign(c, {
        name: text(v, "name", 2),
        phone: p,
        email: email(v),
        notes: notes(v),
      });
      result = c;
      break;
    }
    case "update_vehicle": {
      const c = find(s, "vehicles", num(v, "id")),
        reg = plate(v);
      if (
        s.vehicles.some(
          (x) => x.id !== c.id && x.plate.replaceAll(" ", "") === reg,
        )
      )
        problem(409, "Esa matrícula ya está registrada");
      const year = num(v, "year", 0, 2100);
      if (year !== 0 && year < 1950) problem(422, "Año no válido");
      Object.assign(c, {
        plate: reg,
        make: text(v, "make", 1, 60),
        model: text(v, "model", 1, 60),
        year,
        mileage: num(v, "mileage", 0, 2000000),
      });
      result = c;
      break;
    }
    case "update_order": {
      const o = find(s, "orders", num(v, "id"));
      if (
        !["pendiente", "en_curso"].includes(o.status) ||
        s.invoices.some((i) => i.order_id === o.id)
      )
        problem(
          409,
          "No se puede editar una orden lista, entregada o facturada",
        );
      const vehicle_id = num(v, "vehicle_id"),
        technician_id = num(v, "technician_id");
      find(s, "vehicles", vehicle_id);
      activeTechnician(s, technician_id);
      const estimate_cents = num(v, "estimate_cents", 0, 100000000);
      if (o.pricing_mode === "detailed" && estimate_cents !== o.estimate_cents)
        problem(409, "El importe se calcula desde el desglose de la orden");
      if (o.materials_consumed && vehicle_id !== o.vehicle_id)
        problem(
          409,
          "No se puede cambiar el vehículo después de consumir materiales",
        );
      Object.assign(o, {
        vehicle_id,
        technician_id,
        title: text(v, "title", 2, 120),
        estimate_cents,
        notes: notes(v),
      });
      result = o;
      break;
    }
    case "update_inventory": {
      const i = find(s, "inventory", num(v, "id")),
        sku = text(v, "sku", 1, 40).toUpperCase();
      if (s.inventory.some((x) => x.id !== i.id && x.sku === sku))
        problem(409, "La referencia ya existe");
      Object.assign(i, {
        sku,
        name: text(v, "name", 2, 120),
        quantity: num(v, "quantity", 0, 100000),
        min_stock: num(v, "min_stock", 0, 100000),
        price_cents: num(v, "price_cents", 0, 100000000),
      });
      result = i;
      break;
    }

    case "create_customer": {
      const name = text(v, "name", 2),
        p = phone(v),
        e = email(v);
      if (s.customers.some((c) => c.phone === p))
        problem(409, "Ya existe un cliente con ese teléfono");
      result = add(s, "customers", {
        name,
        phone: p,
        email: e,
        notes: notes(v),
      });
      break;
    }
    case "create_vehicle": {
      const cid = num(v, "customer_id");
      find(s, "customers", cid);
      const reg = plate(v);
      if (s.vehicles.some((c) => c.plate.replaceAll(" ", "") === reg))
        problem(409, "Esa matrícula ya está registrada");
      result = add(s, "vehicles", {
        customer_id: cid,
        make: text(v, "make", 1, 60),
        model: text(v, "model", 1, 60),
        plate: reg,
        year: num(v, "year", 1950, 2100),
        mileage: num(v, "mileage", 0, 2000000),
      });
      break;
    }
    case "create_order": {
      const vid = num(v, "vehicle_id"),
        tech = num(v, "technician_id");
      find(s, "vehicles", vid);
      activeTechnician(s, tech);
      result = add(s, "orders", {
        pricing_mode: "manual",
        labor_cents: 0,
        parts: [],
        materials_consumed: false,
        vehicle_id: vid,
        title: text(v, "title", 2, 120),
        technician_id: tech,
        estimate_cents: num(v, "estimate_cents", 0, 100000000),
        status: "pendiente",
        date: day,
        notes: notes(v),
      });
      break;
    }
    case "create_appointment":
      result = appointment(
        s,
        v,
        num(v, "customer_id"),
        num(v, "vehicle_id"),
        "admin",
        now,
      );
      break;
    case "set_order_status": {
      const o = find(s, "orders", num(v, "id")),
        status = text(v, "status", 1, 30);
      if (
        !(
          { pendiente: "en_curso", en_curso: "listo", listo: "entregado" }[
            o.status
          ] === status
        )
      )
        problem(409, "Transición de estado no permitida");
      if (status === "en_curso") activeTechnician(s, o.technician_id);
      if (status === "listo") ensureConsumed(o);
      o.status = status;
      result = o;
      break;
    }
    case "set_appointment_status": {
      const a = find(s, "appointments", num(v, "id")),
        status = text(v, "status", 1, 30);
      if (
        !(
          { confirmada: ["en_taller", "cancelada"], en_taller: ["completada"] }[
            a.status
          ] || []
        ).includes(status)
      )
        problem(409, "Transición de cita no permitida");
      a.status = status;
      result = a;
      break;
    }
    case "create_invoice": {
      const oid = num(v, "order_id"),
        o = find(s, "orders", oid);
      if (!["listo", "entregado"].includes(o.status))
        problem(409, "La orden aún no está lista");
      if (s.invoices.some((i) => i.order_id === oid))
        problem(409, "Esta orden ya tiene un documento de cobro");
      ensureConsumed(o);
      const car = find(s, "vehicles", o.vehicle_id),
        sub = o.estimate_cents,
        tax = Math.floor((sub * 21 + 50) / 100);
      result = add(s, "invoices", {
        pricing_mode: o.pricing_mode,
        labor_cents: o.labor_cents,
        parts: structuredClone(o.parts),
        order_title: o.title,
        order_id: oid,
        customer_id: car.customer_id,
        number: `NX-${day.slice(0, 4)}-${s.next_id}`,
        subtotal_cents: sub,
        tax_cents: tax,
        total_cents: sub + tax,
        paid: false,
        date: day,
      });
      break;
    }
    case "pay_invoice": {
      const i = find(s, "invoices", num(v, "id"));
      if (i.paid) problem(409, "El cobro ya está registrado");
      i.paid = true;
      i.paid_date = today(now);
      result = i;
      break;
    }
    case "save_inventory": {
      const sku = text(v, "sku", 1, 40).toUpperCase();
      if (s.inventory.some((i) => i.sku === sku))
        problem(409, "La referencia ya existe");
      result = add(s, "inventory", {
        sku,
        name: text(v, "name", 2, 120),
        quantity: num(v, "quantity", 0, 100000),
        min_stock: num(v, "min_stock", 0, 100000),
        price_cents: num(v, "price_cents", 0, 100000000),
      });
      break;
    }
    case "adjust_stock": {
      const i = find(s, "inventory", num(v, "id")),
        quantity = i.quantity + num(v, "delta", -100000, 100000);
      if (quantity < 0 || quantity > 100000)
        problem(409, "El stock resultante no es válido");
      i.quantity = quantity;
      result = i;
      break;
    }
    case "save_settings":
      result = {
        name: text(v, "name", 2),
        phone: phone(v),
        address: text(v, "address", 5, 180),
        email: email(v),
      };
      s.settings = result;
      break;
    default:
      problem(422, "Acción no reconocida");
  }
  if (stockAction && result.quantity !== previous)
    recordMovement(
      s,
      result,
      result.quantity - previous,
      source,
      reason,
      null,
      now,
    );
  s.activity.unshift({
    id: s.next_id,
    date: day,
    message: `${kind} · registro ${result.id ?? ""}`,
    kind,
  });
  s.activity = s.activity.slice(0, 30);
  return result;
}
