import type { PurchaseStatus } from "../../core/models";
import type { PurchasingContext } from "./types";
import { esc, icon, money, dayLabel } from "../../shared/ui";
import { pageHeading, table, empty } from "../../shared/components";
export const statuses: Record<PurchaseStatus, string> = {
  borrador: "Borrador",
  pedido: "Pedido al proveedor",
  recibido: "Recibido",
  cancelado: "Cancelado",
};
export const sources = {
  initial: "Stock inicial",
  manual: "Ajuste manual",
  correction: "Corrección",
  purchase: "Recepción",
  work_order: "Consumo OT",
};
export const statusBadge = (s: PurchaseStatus) =>
  `<span class="badge ${s === "recibido" ? "completada" : s === "cancelado" ? "cancelada" : "pendiente"}"><b></b>${statuses[s]}</span>`;
const exportButton =
  '<button class="button secondary" id="export-purchasing">' +
  icon("arrow-up-right") +
  "Exportar CSV</button>";
function filters(options: [string, string][], selected: string) {
  return `<div class="filter-tabs">${[["todas", "Todos"], ...options].map(([value, name]) => `<button data-filter="${value}" class="${selected === value ? "active" : ""}">${name}</button>`).join("")}</div>`;
}
export const supplierRows = (c: PurchasingContext) =>
  c.state.suppliers.filter(
    (s) =>
      c.matches(s.name, s.phone, s.email) &&
      (c.filter === "todas" || s.active === (c.filter === "activo")),
  );
export const orderRows = (c: PurchasingContext) =>
  c.state.purchase_orders.filter(
    (p) =>
      c.matches(
        p.number,
        p.supplier_name,
        p.notes,
        ...p.lines.map((l) => l.sku),
      ) &&
      (c.filter === "todas" || p.status === c.filter),
  );
export const movementRows = (c: PurchasingContext) =>
  c.state.stock_movements
    .filter(
      (m) =>
        c.matches(m.sku, m.item_name, m.reason) &&
        (c.filter === "todas" || m.source === c.filter),
    )
    .slice()
    .reverse();
export function renderPurchasing(route: string, c: PurchasingContext): string {
  if (route === "/proveedores") {
    const rows = supplierRows(c);
    return (
      pageHeading(
        "UNA BUENA RED, UN MEJOR TALLER",
        "Proveedores de confianza.",
        "Contactos, disponibilidad y pedidos asociados. Las fichas no se eliminan.",
        `<div class="heading-actions">${exportButton}<button class="button primary" id="new-supplier">${icon("plus")}Añadir proveedor</button></div>`,
      ) +
      filters(
        [
          ["activo", "Activos"],
          ["inactivo", "Inactivos"],
        ],
        c.filter,
      ) +
      `<section class="panel">${c.searchBar("Buscar proveedor, teléfono o email…")}${table(["PROVEEDOR", "CONTACTO", "PEDIDOS ABIERTOS", "ESTADO", "ACCIONES"], rows.map((s) => `<tr><td><strong>${esc(s.name)}</strong><small>${esc(s.address)}</small></td><td>${esc(s.phone)}<small>${esc(s.email)}</small></td><td>${c.state.purchase_orders.filter((p) => p.supplier_id === s.id && ["borrador", "pedido"].includes(p.status)).length}</td><td><span class="badge ${s.active ? "completada" : "cancelada"}">${s.active ? "Activo" : "Inactivo"}</span></td><td><button class="small-button" data-supplier-edit="${s.id}">Editar proveedor</button></td></tr>`).join(""))}${rows.length ? "" : empty("Todavía no hay proveedores para este filtro. Añade tu primer contacto.")}</section>`
    );
  }
  if (route === "/compras") {
    const rows = orderRows(c),
      open = c.state.purchase_orders.filter((p) =>
        ["borrador", "pedido"].includes(p.status),
      );
    return (
      pageHeading(
        "DEL PROVEEDOR A TU ALMACÉN",
        "Cada pedido, bajo control.",
        "Planifica material y confirma la recepción completa. Los costes previstos no son cobros ni facturas fiscales.",
        `<div class="heading-actions">${exportButton}<button class="button primary" id="new-purchase">${icon("plus")}Nuevo pedido</button></div>`,
      ) +
      (!c.state.suppliers.some((s) => s.active) || !c.state.inventory.length
        ? `<div class="notice">${icon("package")}<div><strong>Prepara tu primer pedido.</strong><p>Necesitas un proveedor activo y referencias en el inventario. <a class="text-link" href="#/proveedores">Gestionar proveedores</a> · <a class="text-link" href="#/inventario">Abrir inventario</a></p></div></div>`
        : "") +
      `<div class="invoice-summary"><div><span>Pedidos abiertos</span><strong>${open.length}</strong></div><div><span>Base prevista abierta · sin IVA</span><strong>${money(open.reduce((n, p) => n + p.total_cents, 0))}</strong></div></div>` +
      filters(Object.entries(statuses) as [string, string][], c.filter) +
      `<section class="panel">${c.searchBar("Buscar pedido, proveedor o referencia…")}${table(["PEDIDO", "PROVEEDOR", "FECHA", "BASE SIN IVA", "ESTADO", "ACCIONES"], rows.map((p) => `<tr><td><strong class="mono">${esc(p.number)}</strong><small>${p.lines.length} referencias</small></td><td>${esc(p.supplier_name)}</td><td>${dayLabel(p.date, { day: "numeric", month: "short", year: "numeric" })}</td><td class="amount">${money(p.total_cents)}</td><td>${statusBadge(p.status)}</td><td><div class="row-actions"><button class="small-button" data-purchase-view="${p.id}">Ver pedido</button>${p.status === "borrador" ? `<button class="small-button" data-purchase-edit="${p.id}">Editar pedido</button>` : ""}</div></td></tr>`).join(""))}${rows.length ? "" : empty("No hay pedidos para este filtro. Empieza con un borrador.")}</section>`
    );
  }
  const rows = movementRows(c);
  return (
    pageHeading(
      "TRAZABILIDAD DE EXISTENCIAS",
      "Cada movimiento cuenta.",
      "Entradas y ajustes desde v3, consumos de órdenes desde v4. No se reconstruye el historial anterior.",
      exportButton,
    ) +
    filters(Object.entries(sources), c.filter) +
    `<section class="panel">${c.searchBar("Buscar referencia, producto o motivo…")}${table(["FECHA · MADRID", "REFERENCIA", "MOTIVO", "VARIACIÓN", "SALDO", "ORIGEN"], rows.map((m) => `<tr><td>${esc(new Intl.DateTimeFormat("es-ES", { dateStyle: "short", timeStyle: "short", timeZone: "Europe/Madrid" }).format(new Date(m.created_at)))}</td><td><strong>${esc(m.sku)}</strong><small>${esc(m.item_name)}</small></td><td>${esc(m.reason)}</td><td class="amount ${m.delta > 0 ? "movement-in" : "movement-out"}">${m.delta > 0 ? "+" : ""}${m.delta}</td><td>${m.balance} uds.</td><td>${sources[m.source]}${m.work_order_id ? `<small><button class="text-link" data-order-detail="${m.work_order_id}">Ver orden</button></small>` : ""}${m.purchase_order_id ? `<small><button class="text-link" data-purchase-view="${m.purchase_order_id}">Ver pedido</button></small>` : ""}</td></tr>`).join(""))}${rows.length ? "" : empty("Sin movimientos para este filtro. Los próximos ajustes y recepciones aparecerán aquí.")}</section>`
  );
}
