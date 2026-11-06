import type { State, WorkOrder } from "../../core/models";
import { $, esc, icon, money } from "../../shared/ui";
import { input } from "../../shared/components";
import { modal } from "../../shared/dialog";
import { mountMaterialLines } from "../../shared/material-lines";
import { orderDetail } from "./views";
export interface WorkOrderContext {
  state: State;
  action: (input: Record<string, unknown>) => Promise<void>;
  toast: (message: string) => void;
}
const message = (error: unknown) =>
  error instanceof Error ? error.message : "No se pudo guardar";
function showOrder(c: WorkOrderContext, id: number) {
  const order = c.state.orders.find((o) => o.id === id);
  if (!order) return;
  modal(`Orden OT-${id}`, orderDetail(c.state, order));
  $(".modal").classList.add("modal-wide");
  document
    .querySelector("#edit-order-breakdown")
    ?.addEventListener("click", () => editBreakdown(c, order));
  document
    .querySelector("#consume-order-materials")
    ?.addEventListener("click", () => confirmConsumption(c, order));
}
function editBreakdown(c: WorkOrderContext, o: WorkOrder) {
  modal(
    `Desglose OT-${o.id}`,
    `<form id="order-breakdown-form" class="form-grid">${input("labor", "Mano de obra / servicios sin IVA (€)", "number", String((o.pricing_mode === "detailed" ? o.labor_cents : 0) / 100))}<p class="form-note">Presupuesto actual: ${money(o.estimate_cents)} sin IVA. Guardar sustituye ese importe por la suma del desglose. No descuenta ni reserva existencias.</p><div class="full" id="order-part-lines"></div><div class="purchase-line-footer full"><button class="button secondary" type="button" id="add-order-part">${icon("plus")}Añadir material</button><strong id="order-breakdown-total" aria-live="polite"></strong></div><p class="form-note full">Hasta 25 referencias distintas. Introduce el precio de venta sin IVA, no el coste de compra. Un desglose sin piezas es válido para trabajos de servicios.</p><p class="form-error full" role="alert" id="order-breakdown-error"></p><div class="form-actions full"><button class="button secondary" type="button" id="back-to-order">Volver</button><button class="button primary" type="submit">Guardar desglose</button></div></form>`,
  );
  $(".modal").classList.add("modal-wide");
  const form = $<HTMLFormElement>("#order-breakdown-form"),
    labor = form.querySelector<HTMLInputElement>("[name=labor]")!;
  labor.step = "0.01";
  let materialsBase = 0;
  const update = () => {
    $("#order-breakdown-total").textContent =
      "Base sin IVA: " +
      money(materialsBase + Math.round(Number(labor.value) * 100));
  };
  const editor = mountMaterialLines({
    container: $("#order-part-lines"),
    items: c.state.inventory,
    minimum: 0,
    initial: o.parts.map((p) => ({
      inventory_id: p.inventory_id,
      quantity: p.quantity,
      unit_cents: p.unit_price_cents,
    })),
    unitLabel: "Precio de venta sin IVA (€)",
    onChange: (base, count) => {
      materialsBase = base;
      $<HTMLButtonElement>("#add-order-part").disabled = count >= 25;
      update();
    },
  });
  $("#add-order-part").onclick = () => editor.add();
  labor.addEventListener("input", update);
  $("#back-to-order").onclick = () => showOrder(c, o.id);
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const button = form.querySelector<HTMLButtonElement>("[type=submit]")!;
    button.disabled = true;
    try {
      await c.action({
        kind: "save_order_breakdown",
        id: o.id,
        labor_cents: Math.round(Number(labor.value) * 100),
        parts: editor.read().map((p) => ({
          inventory_id: p.inventory_id,
          quantity: p.quantity,
          unit_price_cents: p.unit_cents,
        })),
      });
      c.toast("Desglose guardado. El stock no se ha modificado.");
    } catch (error) {
      $("#order-breakdown-error").textContent = message(error);
      button.disabled = false;
    }
  });
}
function confirmConsumption(c: WorkOrderContext, o: WorkOrder) {
  modal(
    `Confirmar consumo OT-${o.id}`,
    `<p>${esc(o.title)}</p><p class="form-note">Se descontarán todas las piezas guardadas en el desglose y se registrará un movimiento por referencia. Solo se puede confirmar una vez. Después no podrás editar el desglose ni cambiar el vehículo. No hay devolución automática: una corrección posterior requiere un ajuste manual registrado.</p><p class="form-error" role="alert" id="order-consumption-error"></p><div class="form-actions"><button class="button secondary" id="cancel-consumption">Volver</button><button class="button primary" id="confirm-order-consumption">Confirmar consumo</button></div>`,
  );
  $("#cancel-consumption").onclick = () => showOrder(c, o.id);
  $("#confirm-order-consumption").onclick = async () => {
    $<HTMLButtonElement>("#confirm-order-consumption").disabled = true;
    try {
      await c.action({ kind: "consume_order_materials", id: o.id });
      c.toast("Consumo registrado e inventario actualizado");
    } catch (error) {
      $("#order-consumption-error").textContent = message(error);
      $<HTMLButtonElement>("#confirm-order-consumption").disabled = false;
    }
  };
}
export function bindWorkOrders(c: WorkOrderContext) {
  document
    .querySelectorAll<HTMLButtonElement>("[data-order-detail]")
    .forEach(
      (button) =>
        (button.onclick = () =>
          showOrder(c, Number(button.dataset.orderDetail))),
    );
}
