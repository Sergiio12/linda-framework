import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
const template = JSON.parse(
  readFileSync(new URL("../../data/seed.json", import.meta.url), "utf8"),
);
export const today = (now = new Date()) =>
  new Intl.DateTimeFormat("en-CA", {
    timeZone: "Europe/Madrid",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(now);
export function seed(now = new Date()) {
  const day = today(now);
  const yesterday = new Date(`${day}T12:00:00Z`);
  yesterday.setUTCDate(yesterday.getUTCDate() - 1);
  return JSON.parse(
    JSON.stringify(template)
      .replaceAll("TODAY", day)
      .replaceAll("D-1", yesterday.toISOString().slice(0, 10)),
  );
}
export function problem(status, detail) {
  throw Object.assign(new Error(detail), { status });
}
const text = (v, k, min = 1, max = 100) => {
  const s = typeof v[k] === "string" ? v[k].trim() : "";
  if ([...s].length < min || [...s].length > max)
    problem(422, `El campo ${k} debe tener entre ${min} y ${max} caracteres`);
  return s;
};
const num = (v, k, min = 1, max = Number.MAX_SAFE_INTEGER) => {
  const n = v[k];
  if (!Number.isSafeInteger(n) || n < min || n > max)
    problem(422, `El campo ${k} no es válido`);
  return n;
};
const find = (s, c, id) =>
  s[c].find((x) => x.id === id) || problem(404, "No se encuentra el registro");
const add = (s, c, v) => {
  const row = { ...v, id: s.next_id++ };
  s[c].push(row);
  return row;
};
const phone = (v) => {
  const p = text(v, "phone", 9, 24);
  if (!/^[\d +()-]+$/.test(p)) problem(422, "Introduce un teléfono válido");
  const digits = p.replace(/\D/g, "");
  if (digits.length < 9 || digits.length > 15)
    problem(422, "Introduce un teléfono válido");
  return digits;
};
const email = (v) => {
  const e = text(v, "email", 3, 120);
  if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e))
    problem(422, "Correo electrónico no válido");
  return e;
};
const plate = (v) => {
  const p = text(v, "plate", 4, 12).replace(/[ -]/g, "").toUpperCase();
  if (!/^[A-Z0-9]{4,12}$/.test(p)) problem(422, "Matrícula no válida");
  return p;
};
const notes = (v) => (v.notes === undefined ? "" : text(v, "notes", 0, 500));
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
        const duration =
          s.services.find((x) => x.id === a.service_id)?.duration || 60;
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
  return add(s, "appointments", {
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
    service: find(s, "services", a.service_id).name,
  };
}
export function act(s, v, now = new Date()) {
  let result;
  const kind = text(v, "kind", 1, 50);
  const day = today(now);
  switch (kind) {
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
      find(s, "technicians", technician_id);
      Object.assign(o, {
        vehicle_id,
        technician_id,
        title: text(v, "title", 2, 120),
        estimate_cents: num(v, "estimate_cents", 0, 100000000),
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
      find(s, "technicians", tech);
      result = add(s, "orders", {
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
      const car = find(s, "vehicles", o.vehicle_id),
        sub = o.estimate_cents,
        tax = Math.floor((sub * 21 + 50) / 100);
      result = add(s, "invoices", {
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
  s.activity.unshift({
    id: s.next_id,
    date: day,
    message: `${kind} · registro ${result.id ?? ""}`,
    kind,
  });
  s.activity = s.activity.slice(0, 30);
  return result;
}
