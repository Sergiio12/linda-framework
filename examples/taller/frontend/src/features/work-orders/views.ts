import type { WorkOrder, Invoice, State } from "../../core/models";
import { esc, money, badge } from "../../shared/ui";
import { table, empty } from "../../shared/components";
export function breakdownTable(
  order: Pick<WorkOrder, "parts" | "labor_cents">,
) {
  return table(
    ["CONCEPTO", "CANTIDAD", "PRECIO UNITARIO · SIN IVA", "BASE SIN IVA"],
    `<tr><td>Mano de obra / servicios</td><td>1</td><td>${money(order.labor_cents)}</td><td>${money(order.labor_cents)}</td></tr>` +
      order.parts
        .map(
          (p) =>
            `<tr><td><strong>${esc(p.sku)}</strong><small>${esc(p.name)}</small></td><td>${p.quantity}</td><td>${money(p.unit_price_cents)}</td><td>${money(p.quantity * p.unit_price_cents)}</td></tr>`,
        )
        .join(""),
  );
}
export function invoiceBreakdown(invoice: Invoice): string {
  if (
    invoice.pricing_mode !== "detailed" ||
    !invoice.parts ||
    invoice.labor_cents === undefined
  )
    return "";
  return `<p><strong>${esc(invoice.order_title)}</strong></p>${breakdownTable({ parts: invoice.parts, labor_cents: invoice.labor_cents })}`;
}
export function orderDetail(s: State, o: WorkOrder): string {
  const editable =
    ["pendiente", "en_curso"].includes(o.status) &&
    !s.invoices.some((i) => i.order_id === o.id);
  return `<p class="form-note">${esc(o.title)}</p>${badge(o.status)}<p class="form-note">${o.pricing_mode === "manual" ? "Presupuesto manual sin desglose. Las órdenes anteriores conservan sus importes; no se inventan consumos históricos." : "Desglose guardado con nombres y precios de venta congelados, sin IVA."}</p>${o.pricing_mode === "detailed" ? breakdownTable(o) : empty("Puedes sustituir el presupuesto manual por un desglose de servicios y piezas.")}<p class="purchase-detail-total">Base sin IVA: <strong>${money(o.estimate_cents)}</strong></p>${o.parts.length ? `<div class="notice"><div><strong>${o.materials_consumed ? "Materiales consumidos el " + esc(o.consumed_date) : "Materiales pendientes de consumo"}</strong><p>${o.materials_consumed ? "El consumo está registrado en movimientos y el desglose ya no se puede editar." : "Guardar un presupuesto no reserva ni descuenta stock. Inicia el trabajo y confirma el consumo antes de marcar la orden como lista."}</p>${!o.materials_consumed ? `<p>${o.parts.map((p) => `${esc(p.sku)}: ${s.inventory.find((i) => i.id === p.inventory_id)?.quantity ?? 0} uds. disponibles ahora`).join(" · ")}</p>` : ""}</div></div>` : ""}<div class="form-actions">${editable && !o.materials_consumed ? `<button class="button secondary" id="edit-order-breakdown">${o.pricing_mode === "manual" ? "Definir desglose" : "Editar desglose"}</button>` : ""}${editable && o.status === "en_curso" && !o.materials_consumed && o.parts.length ? '<button class="button primary" id="consume-order-materials">Consumir materiales</button>' : ""}</div>`;
}
