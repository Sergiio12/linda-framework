import type { State, Row } from "../../core/models";
import { $, esc, icon, money } from "../../shared/ui";
import { input, select } from "../../shared/components";
import { modal, closeModal } from "../../shared/dialog";
export interface RecordEditorContext {
  state: State;
  action: (input: Row) => Promise<void>;
  toast: (message: string) => void;
  fillSlots: (form: HTMLFormElement) => Promise<void>;
  defaultDate: string;
}
export function openRecordEditor(
  context: RecordEditorContext,
  kind: string,
  id?: number,
) {
  const { state: s, action, toast, fillSlots, defaultDate } = context;
  const collections: Record<string, Row[]> = {
    customer: s.customers,
    vehicle: s.vehicles,
    order: s.orders,
    inventory: s.inventory,
    service: s.services,
    technician: s.technicians,
  };
  const record = id ? collections[kind]?.find((row) => row.id === id) : null;
  let title = "",
    fields = "",
    actionKind = "";
  switch (kind) {
    case "customer":
      title = "Un nuevo cliente. Una nueva relación.";
      actionKind = "create_customer";
      fields =
        input("name", "Nombre y apellidos") +
        input("phone", "Teléfono", "tel") +
        input("email", "Correo electrónico", "email") +
        input("notes", "Notas", "text", "", false);
      break;
    case "vehicle":
      title = "Añadir vehículo";
      actionKind = "create_vehicle";
      fields =
        select("customer_id", "Propietario", s.customers, (c) => c.name) +
        input("plate", "Matrícula") +
        input("make", "Marca") +
        input("model", "Modelo") +
        input("year", "Año", "number", "2020") +
        input("mileage", "Kilometraje", "number", "0");
      break;
    case "order":
      title = "Una nueva orden de trabajo";
      actionKind = "create_order";
      fields =
        select(
          "vehicle_id",
          "Vehículo",
          s.vehicles,
          (v) => `${v.plate} · ${v.make} ${v.model}`,
        ) +
        select(
          "technician_id",
          "Técnico responsable",
          s.technicians.filter((technician) => technician.active),
          (t) => t.name,
        ) +
        input("title", "Trabajo a realizar") +
        input("estimate", "Presupuesto sin IVA (€)", "number", "0") +
        input("notes", "Notas", "text", "", false);
      break;
    case "inventory":
      title = "Todo empieza por una pieza";
      actionKind = "save_inventory";
      fields =
        input("name", "Nombre del producto") +
        input("sku", "Referencia / SKU") +
        input("quantity", "Existencias", "number", "0") +
        input("min_stock", "Stock mínimo", "number", "0") +
        input("price", "Precio unitario (€)", "number", "0");
      break;
    case "service":
      title = "Un nuevo servicio para tus clientes";
      actionKind = "save_service";
      fields =
        input("name", "Nombre del servicio") +
        input("description", "Descripción") +
        select(
          "duration",
          "Duración",
          [30, 60, 90].map((id) => ({ id })),
          (item) => `${item.id} minutos`,
        ) +
        input("price", "Precio orientativo con IVA (€)", "number", "0") +
        select(
          "icon",
          "Icono",
          [
            { id: "wrench", name: "Mantenimiento" },
            { id: "circle-dot", name: "Neumáticos" },
            { id: "scan-line", name: "Diagnosis" },
            { id: "shield-check", name: "Seguridad" },
          ],
          (item) => item.name,
        ) +
        '<label class="checkbox-field full"><input type="checkbox" name="active" checked><span>Disponible para nuevas reservas</span></label>' +
        '<p class="form-note full">Los cambios no modifican el nombre, duración ni precio orientativo guardados en citas existentes. Desactivar no cancela reservas.</p>';
      break;
    case "technician":
      title = "Un nuevo integrante del equipo";
      actionKind = "save_technician";
      fields =
        input("name", "Nombre y apellidos") +
        input("role", "Especialidad") +
        select(
          "color",
          "Color",
          [
            { id: "orange", name: "Naranja" },
            { id: "purple", name: "Violeta" },
            { id: "blue", name: "Azul" },
            { id: "green", name: "Verde" },
          ],
          (item) => item.name,
        ) +
        '<label class="checkbox-field full"><input type="checkbox" name="active" checked><span>Activo para nuevas órdenes</span></label>' +
        '<p class="form-note full">Antes de desactivar, reasigna o termina las órdenes pendientes y en curso. Esta ficha no crea una cuenta de acceso.</p>';
      break;
    case "invoice": {
      title = "Emitir documento de cobro";
      actionKind = "create_invoice";
      const orders = s.orders.filter(
        (o) =>
          ["listo", "entregado"].includes(o.status) &&
          !s.invoices.some((i) => i.order_id === o.id),
      );
      fields =
        select(
          "order_id",
          "Orden lista o entregada",
          orders,
          (o) =>
            `OT-${o.id} · ${s.vehicles.find((v) => v.id === o.vehicle_id)?.plate ?? "—"} · ${money(o.estimate_cents)} sin IVA`,
        ) +
        `<p class="form-note full">Se calculará el 21 % de IVA. Es un documento de ejemplo, sin validez fiscal.</p>`;
      break;
    }
    case "appointment":
      title = "Vamos a encontrar su hueco";
      actionKind = "create_appointment";
      fields =
        select("customer_id", "Cliente", s.customers, (c) => c.name) +
        select("vehicle_id", "Vehículo", [], (v) => v.plate) +
        select(
          "service_id",
          "Servicio",
          s.services.filter((service) => service.active),
          (x) => x.name,
        ) +
        input("date", "Fecha", "date", defaultDate) +
        `<label>Hora<select name="time" aria-label="Hora" required><option value="">Selecciona servicio y fecha</option></select></label>` +
        input("notes", "Observaciones", "text", "", false);
      break;
  }
  if (record) {
    title = (
      {
        customer: "Editar cliente",
        vehicle: "Editar vehículo",
        order: "Editar orden de trabajo",
        inventory: "Editar referencia",
        service: "Editar servicio",
        technician: "Editar técnico",
      } as Record<string, string>
    )[kind];
    actionKind = ["service", "technician"].includes(kind)
      ? "save_" + kind
      : "update_" + kind;
  }
  modal(
    title,
    `<form id="record-form" class="form-grid">${fields}<p id="record-error" class="form-error full" role="alert"></p><div class="form-actions full"><button type="button" class="button secondary" id="cancel-form">Cancelar</button><button class="button primary" type="submit">${kind === "appointment" ? "Confirmar cita" : "Guardar"} ${icon("check")}</button></div></form>`,
  );
  const form = $<HTMLFormElement>("#record-form");
  if (record) {
    for (const [key, value] of Object.entries(record)) {
      const field = form.elements.namedItem(key);
      if (field instanceof HTMLInputElement && field.type === "checkbox")
        field.checked = value === true;
      else if (
        field instanceof HTMLInputElement ||
        field instanceof HTMLSelectElement
      )
        field.value = String(value ?? "");
    }
    if (kind === "order")
      (form.elements.namedItem("estimate") as HTMLInputElement).value = String(
        record.estimate_cents / 100,
      );
    if (["inventory", "service"].includes(kind))
      (form.elements.namedItem("price") as HTMLInputElement).value = String(
        record.price_cents / 100,
      );
    if (kind === "vehicle")
      (form.elements.namedItem("customer_id") as HTMLSelectElement).disabled =
        true;
  }

  if (kind === "order" && record?.pricing_mode === "detailed") {
    const amount = form.elements.namedItem("estimate") as HTMLInputElement;
    amount.disabled = true;
    const note = document.createElement("p");
    note.className = "form-note full";
    note.textContent =
      "Importe calculado desde el desglose. Abre Ver orden para gestionar materiales y mano de obra.";
    form.prepend(note);
  }
  if (kind === "order" && record?.materials_consumed) {
    (form.elements.namedItem("vehicle_id") as HTMLSelectElement).disabled =
      true;
  }
  $("#cancel-form").addEventListener("click", closeModal);
  form
    .querySelectorAll<HTMLInputElement>(
      "input[name=estimate],input[name=price]",
    )
    .forEach((i) => (i.step = "0.01"));
  if (kind === "appointment") {
    const client = form.elements.namedItem("customer_id") as HTMLSelectElement,
      car = form.elements.namedItem("vehicle_id") as HTMLSelectElement;
    client.addEventListener("change", () => {
      car.innerHTML =
        '<option value="">Seleccionar…</option>' +
        s.vehicles
          .filter((v) => v.customer_id === Number(client.value))
          .map(
            (v) =>
              `<option value="${v.id}">${esc(v.plate + " · " + v.make + " " + v.model)}</option>`,
          )
          .join("");
    });
    ["service_id", "date"].forEach((n) =>
      form
        .querySelector(`[name=${n}]`)
        ?.addEventListener("change", () => void fillSlots(form)),
    );
  }
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = form.querySelector<HTMLButtonElement>("[type=submit]")!,
      error = $("#record-error");
    btn.disabled = true;
    error.textContent = "";
    const values = Object.fromEntries(new FormData(form)) as Row;
    for (const key of [
      "customer_id",
      "vehicle_id",
      "technician_id",
      "service_id",
      "year",
      "mileage",
      "quantity",
      "min_stock",
      "order_id",
      "duration",
    ])
      if (key in values) values[key] = Number(values[key]);
    if (["service", "technician"].includes(kind))
      values.active = values.active === "on";
    if ("estimate" in values) {
      values.estimate_cents = Math.round(Number(values.estimate) * 100);
      delete values.estimate;
    }
    if ("price" in values) {
      values.price_cents = Math.round(Number(values.price) * 100);
      delete values.price;
    }
    if (kind === "order" && record?.pricing_mode === "detailed")
      values.estimate_cents = record.estimate_cents;
    if (kind === "order" && record?.materials_consumed)
      values.vehicle_id = record.vehicle_id;
    try {
      await action({
        kind: actionKind,
        ...values,
        ...(record ? { id: record.id } : {}),
      });
      toast("Cambios guardados");
    } catch (err) {
      error.textContent =
        err instanceof Error ? err.message : "No se ha podido guardar";
      btn.disabled = false;
    }
  });
}
