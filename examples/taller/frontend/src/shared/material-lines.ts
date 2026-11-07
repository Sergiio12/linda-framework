/** A shared stock-reference editor. Saving a plan never mutates inventory. */
import type { InventoryItem } from "../core/models";
import { input, select } from "./components";
import { icon } from "./ui";
import { renderIcons } from "./icons";
export interface MaterialDraft {
  inventory_id: number;
  quantity: number;
  unit_cents: number;
}
export interface MaterialEditorOptions {
  container: HTMLElement;
  items: InventoryItem[];
  initial: MaterialDraft[];
  minimum: number;
  unitLabel: string;
  rowClass?: string;
  onChange: (base: number, count: number) => void;
}
export function mountMaterialLines(options: MaterialEditorOptions) {
  const { container, items, minimum, unitLabel } = options;
  const rows = () => [
    ...container.querySelectorAll<HTMLElement>(".material-line"),
  ];
  const read = (): MaterialDraft[] =>
    rows().map((row) => ({
      inventory_id: Number(
        row.querySelector<HTMLSelectElement>("[name=inventory_id]")!.value,
      ),
      quantity: Number(
        row.querySelector<HTMLInputElement>("[name=quantity]")!.value,
      ),
      unit_cents: Math.round(
        Number(row.querySelector<HTMLInputElement>("[name=cost]")!.value) * 100,
      ),
    }));
  const update = () => {
    const current = rows();
    current.forEach((row, index) => {
      row.setAttribute("aria-label", `Referencia ${index + 1}`);
      row.querySelector<HTMLButtonElement>("[data-remove-line]")!.disabled =
        current.length <= minimum;
    });
    options.onChange(
      read().reduce((n, l) => n + l.quantity * l.unit_cents, 0),
      current.length,
    );
  };
  const add = (line?: MaterialDraft) => {
    if (rows().length >= 25) return;
    const row = document.createElement("div");
    row.className = "material-line " + (options.rowClass ?? "purchase-line");
    row.setAttribute("role", "group");
    row.innerHTML =
      select(
        "inventory_id",
        "Referencia",
        items,
        (i) => `${i.sku} · ${i.name}`,
      ) +
      input("quantity", "Cantidad", "number", String(line?.quantity ?? 1)) +
      input(
        "cost",
        unitLabel,
        "number",
        String((line?.unit_cents ?? 0) / 100),
      ) +
      `<button type="button" class="icon-button" data-remove-line aria-label="Eliminar referencia">${icon("x")}</button>`;
    const quantity = row.querySelector<HTMLInputElement>("[name=quantity]")!;
    quantity.min = "1";
    quantity.max = "100000";
    row.querySelector<HTMLInputElement>("[name=cost]")!.step = "0.01";
    if (line?.inventory_id)
      row.querySelector<HTMLSelectElement>("[name=inventory_id]")!.value =
        String(line.inventory_id);
    row.querySelector("[data-remove-line]")!.addEventListener("click", () => {
      row.remove();
      update();
    });
    row.addEventListener("input", update);
    container.append(row);
    update();
    renderIcons();
  };
  options.initial.forEach(add);
  while (rows().length < minimum) add();
  update();
  return { read, add, update };
}
