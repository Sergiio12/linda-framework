import type { Supplier, PurchaseOrder, PurchaseLine } from "../../core/models";
import type { PurchasingContext } from "./types";
import { $, esc, icon, money } from "../../shared/ui";
import { table, input, select } from "../../shared/components";
import { modal, closeModal } from "../../shared/dialog";
import { renderIcons } from "../../shared/icons";
import { downloadCsv } from "../../shared/csv";
import {
  statusBadge,
  statuses,
  sources,
  supplierRows,
  orderRows,
  movementRows,
} from "./views";
const errorText = (error: unknown) =>
  error instanceof Error ? error.message : "No se pudo guardar";
function formShell(body: string) {
  return `<form id="purchasing-form" class="form-grid">${body}<p id="purchasing-error" class="form-error full" role="alert"></p><div class="form-actions full"><button class="button secondary" type="button" id="purchasing-cancel">Cancelar</button><button class="button primary" type="submit">Guardar ${icon("check")}</button></div></form>`;
}
function bindForm(c: PurchasingContext, read: () => Record<string, unknown>) {
  $("#purchasing-cancel").addEventListener("click", closeModal);
  const form = $<HTMLFormElement>("#purchasing-form");
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const button = form.querySelector<HTMLButtonElement>("[type=submit]")!;
    button.disabled = true;
    try {
      await c.action(read());
      c.toast("Cambios guardados");
    } catch (error) {
      $("#purchasing-error").textContent = errorText(error);
      button.disabled = false;
    }
  });
  return form;
}
function editSupplier(c: PurchasingContext, s?: Supplier) {
  modal(
    s ? "Editar proveedor" : "Un nuevo proveedor para tu taller",
    formShell(
      input("name", "Nombre del proveedor", "text", s?.name ?? "") +
        input("phone", "Teléfono", "tel", s?.phone ?? "") +
        input("email", "Correo electrónico", "email", s?.email ?? "") +
        input("address", "Dirección", "text", s?.address ?? "") +
        `<label class="full">Notas<textarea name="notes" aria-label="Notas" maxlength="500">${esc(s?.notes)}</textarea></label><label class="checkbox-field full"><input name="active" type="checkbox" ${!s || s.active ? "checked" : ""}><span>Activo para nuevos pedidos</span></label><p class="form-note full">Termina o cancela sus pedidos abiertos antes de desactivarlo.</p>`,
    ),
  );
  const form = bindForm(c, () => ({
    ...Object.fromEntries(new FormData(form)),
    kind: "save_supplier",
    ...(s ? { id: s.id } : {}),
    active: form.querySelector<HTMLInputElement>("[name=active]")!.checked,
  }));
}
function editOrder(c: PurchasingContext, p?: PurchaseOrder) {
  if (!c.state.suppliers.some((s) => s.active) || !c.state.inventory.length) {
    c.toast(
      "Añade un proveedor activo y una referencia de inventario antes de crear un pedido.",
    );
    return;
  }
  modal(
    p ? "Editar borrador de compra" : "Prepara tu próximo pedido",
    formShell(
      select(
        "supplier_id",
        "Proveedor",
        c.state.suppliers.filter((s) => s.active),
        (s) => s.name,
      ) +
        `<p class="form-note">Costes unitarios previstos sin IVA. No modifican el precio de venta del inventario.</p><div id="purchase-lines" class="full"></div><div class="purchase-line-footer full"><button class="button secondary" type="button" id="add-purchase-line">${icon("plus")}Añadir referencia</button><strong id="purchase-total" aria-live="polite"></strong></div><label class="full">Notas del pedido<textarea name="notes" aria-label="Notas del pedido" maxlength="500">${esc(p?.notes)}</textarea></label>`,
    ),
  );
  $(".modal").classList.add("modal-wide");
  let counter = 0;
  const total = () => {
    const rows = [...document.querySelectorAll<HTMLElement>(".purchase-line")];
    $("#purchase-total").textContent =
      "Base sin IVA: " +
      money(
        rows.reduce(
          (n, row) =>
            n +
            Number(
              row.querySelector<HTMLInputElement>("[name=quantity]")!.value,
            ) *
              Math.round(
                Number(
                  row.querySelector<HTMLInputElement>("[name=cost]")!.value,
                ) * 100,
              ),
          0,
        ),
      );
    $<HTMLButtonElement>("#add-purchase-line").disabled = rows.length >= 25;
    rows.forEach(
      (row) =>
        (row.querySelector<HTMLButtonElement>("[data-remove-line]")!.disabled =
          rows.length === 1),
    );
  };
  const addLine = (line?: PurchaseLine) => {
    const row = document.createElement("div");
    row.className = "purchase-line";
    row.dataset.line = String(++counter);
    row.innerHTML =
      select(
        "inventory_id",
        "Referencia",
        c.state.inventory,
        (i) => `${i.sku} · ${i.name}`,
      ) +
      input("quantity", "Cantidad", "number", String(line?.quantity ?? 1)) +
      input(
        "cost",
        "Coste unitario sin IVA (€)",
        "number",
        String((line?.unit_cost_cents ?? 0) / 100),
      ) +
      `<button type="button" class="icon-button" data-remove-line aria-label="Eliminar referencia">${icon("x")}</button>`;
    row.querySelector<HTMLInputElement>("[name=quantity]")!.min = "1";
    row.querySelector<HTMLInputElement>("[name=quantity]")!.max = "100000";
    row.querySelector<HTMLInputElement>("[name=cost]")!.step = "0.01";
    if (line)
      row.querySelector<HTMLSelectElement>("[name=inventory_id]")!.value =
        String(line.inventory_id);
    row.querySelector("[data-remove-line]")!.addEventListener("click", () => {
      row.remove();
      total();
    });
    row.addEventListener("input", total);
    $("#purchase-lines").append(row);
    renderIcons();
    total();
  };
  const form = bindForm(c, () => ({
    kind: "save_purchase_order",
    ...(p ? { id: p.id } : {}),
    supplier_id: Number(new FormData(form).get("supplier_id")),
    notes: new FormData(form).get("notes") ?? "",
    lines: [...form.querySelectorAll(".purchase-line")].map((row) => ({
      inventory_id: Number(
        row.querySelector<HTMLSelectElement>("[name=inventory_id]")!.value,
      ),
      quantity: Number(
        row.querySelector<HTMLInputElement>("[name=quantity]")!.value,
      ),
      unit_cost_cents: Math.round(
        Number(row.querySelector<HTMLInputElement>("[name=cost]")!.value) * 100,
      ),
    })),
  }));
  if (p)
    form.querySelector<HTMLSelectElement>("[name=supplier_id]")!.value = String(
      p.supplier_id,
    );
  (p?.lines ?? [undefined]).forEach(addLine);
  $("#add-purchase-line").addEventListener("click", () => {
    if (form.querySelectorAll(".purchase-line").length < 25) addLine();
  });
}
function showOrder(c: PurchasingContext, id: number) {
  const p = c.state.purchase_orders.find((p) => p.id === id);
  if (!p) return;
  const controls =
    p.status === "borrador"
      ? [
          ["pedido", "Marcar como pedido"],
          ["cancelado", "Cancelar pedido"],
        ]
      : p.status === "pedido"
        ? [
            ["recibido", "Recibir material"],
            ["cancelado", "Cancelar pedido"],
          ]
        : [];
  modal(
    `Pedido ${esc(p.number)}`,
    `<p>${esc(p.supplier_name)} · ${esc(p.date)}</p>${statusBadge(p.status)}${table(["REFERENCIA", "CANTIDAD", "COSTE UNITARIO", "BASE SIN IVA"], p.lines.map((l) => `<tr><td>${esc(l.sku)}<small>${esc(l.name)}</small></td><td>${l.quantity}</td><td>${money(l.unit_cost_cents)}</td><td>${money(l.quantity * l.unit_cost_cents)}</td></tr>`).join(""))}<p class="purchase-detail-total">Base prevista sin IVA: <strong>${money(p.total_cents)}</strong></p>${p.notes ? `<p class="form-note">${esc(p.notes)}</p>` : ""}${p.received_date ? `<p class="form-note">Recepción completa registrada: ${esc(p.received_date)}</p>` : ""}<p class="form-note">Documento interno de compras, sin validez fiscal. Marcar como pedido no envía ningún correo al proveedor.</p><div class="form-actions">${controls.map(([status, name]) => `<button class="button ${status === "cancelado" ? "secondary" : "primary"}" data-purchase-status="${status}" data-id="${p.id}">${name}</button>`).join("")}</div>`,
  );
  $(".modal").classList.add("modal-wide");
  bindStatus(c);
}
function bindStatus(c: PurchasingContext) {
  document
    .querySelectorAll<HTMLButtonElement>("[data-purchase-status]")
    .forEach((button) => {
      button.onclick = () => {
        const id = Number(button.dataset.id),
          status = button.dataset.purchaseStatus!;
        const p = c.state.purchase_orders.find((p) => p.id === id)!;
        modal(
          status === "recibido"
            ? "Confirmar recepción completa"
            : "Confirmar cambio de pedido",
          `<p>${esc(p.number)} · ${esc(p.supplier_name)}</p><p class="form-note">${status === "recibido" ? "Se sumarán todas las cantidades del pedido al inventario. Esta recepción no se puede repetir ni deshacer desde la interfaz. Comprueba el material antes de confirmar." : status === "cancelado" ? "El pedido quedará cancelado. No se modificará el inventario." : "El borrador quedará bloqueado para edición. Contacta con el proveedor por tus propios medios; no se envía ninguna notificación."}</p><p id="purchasing-error" class="form-error" role="alert"></p><div class="form-actions"><button class="button secondary" id="purchasing-cancel">Volver</button><button class="button primary" id="confirm-purchase">Confirmar ${icon("check")}</button></div>`,
        );
        $("#purchasing-cancel").onclick = () => showOrder(c, id);
        $("#confirm-purchase").onclick = async () => {
          $<HTMLButtonElement>("#confirm-purchase").disabled = true;
          try {
            await c.action({ kind: "set_purchase_status", id, status });
            c.toast(
              status === "recibido"
                ? "Material recibido e inventario actualizado"
                : "Pedido actualizado",
            );
          } catch (error) {
            $("#purchasing-error").textContent = errorText(error);
            $<HTMLButtonElement>("#confirm-purchase").disabled = false;
          }
        };
      };
    });
}
export function bindPurchasing(route: string, c: PurchasingContext) {
  document
    .querySelector("#new-supplier")
    ?.addEventListener("click", () => editSupplier(c));
  document
    .querySelector("#new-purchase")
    ?.addEventListener("click", () => editOrder(c));
  document.querySelectorAll<HTMLButtonElement>("[data-supplier-edit]").forEach(
    (b) =>
      (b.onclick = () =>
        editSupplier(
          c,
          c.state.suppliers.find(
            (s) => s.id === Number(b.dataset.supplierEdit),
          ),
        )),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-purchase-edit]").forEach(
    (b) =>
      (b.onclick = () =>
        editOrder(
          c,
          c.state.purchase_orders.find(
            (p) => p.id === Number(b.dataset.purchaseEdit),
          ),
        )),
  );
  document
    .querySelectorAll<HTMLButtonElement>("[data-purchase-view]")
    .forEach(
      (b) => (b.onclick = () => showOrder(c, Number(b.dataset.purchaseView))),
    );
  document
    .querySelector("#export-purchasing")
    ?.addEventListener("click", () => {
      if (route === "/proveedores")
        downloadCsv(
          "proveedores.csv",
          ["Nombre", "Teléfono", "Email", "Dirección", "Activo"],
          supplierRows(c).map((s) => [
            s.name,
            s.phone,
            s.email,
            s.address,
            s.active ? "Sí" : "No",
          ]),
        );
      else if (route === "/compras")
        downloadCsv(
          "pedidos-compra.csv",
          ["Número", "Proveedor", "Fecha", "Estado", "Base sin IVA (céntimos)"],
          orderRows(c).map((p) => [
            p.number,
            p.supplier_name,
            p.date,
            statuses[p.status],
            p.total_cents,
          ]),
        );
      else
        downloadCsv(
          "movimientos-stock.csv",
          [
            "Fecha ISO",
            "Referencia",
            "Producto",
            "Motivo",
            "Variación",
            "Saldo",
            "Origen",
            "Pedido ID",
          ],
          movementRows(c).map((m) => [
            m.created_at,
            m.sku,
            m.item_name,
            m.reason,
            m.delta,
            m.balance,
            sources[m.source],
            m.purchase_order_id,
          ]),
        );
    });
}
