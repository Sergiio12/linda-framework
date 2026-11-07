import { test, expect, type Page } from "@playwright/test";
import { headers, uid, enter, submit } from "./helpers";
async function materialFixture(page: Page, quantity = 5) {
  const id = uid();
  const send = async (data: Record<string, unknown>) => {
    const response = await page.request.post("/api/admin/actions", {
      headers,
      data,
    });
    expect(response.ok()).toBe(true);
    return response.json();
  };
  const item = await send({
    kind: "save_inventory",
    name: `Pieza OT ${id}`,
    sku: `OTMAT-${id}`,
    quantity,
    min_stock: 0,
    price_cents: 1234,
  });
  const order = await send({
    kind: "create_order",
    vehicle_id: 11,
    technician_id: 1,
    title: `Trabajo piezas ${id}`,
    estimate_cents: 9000,
  });
  return { item, order, send };
}
test("order breakdown, explicit consumption, frozen invoice and ledger navigation work end to end", async ({
  page,
}) => {
  await enter(page, "/ordenes");
  const { item, order } = await materialFixture(page);
  await page.reload();
  await page.getByRole("searchbox").fill(order.title);
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await page.getByRole("button", { name: "Definir desglose" }).click();
  const f = page.locator("#order-breakdown-form");
  await f
    .getByLabel("Mano de obra / servicios sin IVA (€)", { exact: true })
    .fill("50.00");
  await f.getByRole("button", { name: "Añadir material" }).click();
  const line = f.locator(".material-line");
  await line
    .getByLabel("Referencia", { exact: true })
    .selectOption(String(item.id));
  await line.getByLabel("Cantidad", { exact: true }).fill("2");
  await line
    .getByLabel("Precio de venta sin IVA (€)", { exact: true })
    .fill("12.34");
  await expect(f.locator("#order-breakdown-total")).toContainText("74,68");
  await f.getByRole("button", { name: "Guardar desglose" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("tbody tr")).toContainText("74,68");
  let state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(
    state.inventory.find((i: { id: number }) => i.id === item.id).quantity,
  ).toBe(5);
  await page
    .getByRole("button", { name: `Editar orden ${order.id}`, exact: true })
    .click();
  await expect(
    page
      .locator("#record-form")
      .getByLabel("Presupuesto sin IVA (€)", { exact: true }),
  ).toBeDisabled();
  await page
    .locator("#record-form")
    .getByLabel("Trabajo a realizar")
    .fill(order.title + " corregido");
  await submit(page);
  await page.getByRole("button", { name: /Avanzar orden/ }).click();
  await expect(page.locator("tbody tr .badge")).toHaveText("En curso");
  await page.getByRole("button", { name: /Avanzar orden/ }).click();
  await expect(page.locator("#toast")).toContainText("consumo de materiales");
  await expect(page.locator("tbody tr .badge")).toHaveText("En curso");
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await page
    .getByRole("button", { name: "Consumir materiales", exact: true })
    .click();
  await expect(page.getByRole("dialog")).toContainText(
    "Solo se puede confirmar una vez",
  );
  await page
    .getByRole("button", { name: "Confirmar consumo", exact: true })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(
    state.inventory.find((i: { id: number }) => i.id === item.id).quantity,
  ).toBe(3);
  expect(
    state.stock_movements.filter(
      (m: { work_order_id: number }) => m.work_order_id === order.id,
    ),
  ).toHaveLength(1);
  await page
    .getByRole("button", { name: `Editar orden ${order.id}`, exact: true })
    .click();
  await expect(
    page.locator("#record-form").getByLabel("Vehículo", { exact: true }),
  ).toBeDisabled();
  await page
    .locator("#record-form")
    .getByLabel("Notas", { exact: true })
    .fill("Consumo confirmado; revisión terminada");
  await submit(page);
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await expect(page.getByRole("dialog")).toContainText("Materiales consumidos");
  await expect(
    page.getByRole("button", { name: "Editar desglose", exact: true }),
  ).toHaveCount(0);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: /Avanzar orden/ }).click();
  await expect(page.locator("tbody tr .badge")).toHaveText(
    "Listo para entregar",
  );
  await page.locator('.sidebar a[href="#/facturacion"]').click();
  await page
    .getByRole("button", { name: "Emitir documento", exact: true })
    .click();
  const record = page.locator("#record-form");
  const labels = await record
    .getByLabel("Orden lista o entregada")
    .locator("option")
    .allTextContents();
  await record.getByLabel("Orden lista o entregada").selectOption({
    label: labels.find((x) => x.startsWith(`OT-${order.id} ·`))!,
  });
  await submit(page);
  const invoice = page.locator("tbody tr").last();
  await expect(invoice).toContainText("90,36");
  await invoice.getByRole("button", { name: /Ver documento/ }).click();
  await expect(page.locator(".invoice-document")).toContainText(item.sku);
  await expect(page.locator(".invoice-document")).toContainText(
    "Mano de obra / servicios",
  );
  await expect(page.locator(".invoice-document")).toContainText("15,68");
  await page.keyboard.press("Escape");
  await page.locator('.sidebar a[href="#/movimientos"]').click();
  await page
    .getByPlaceholder("Buscar referencia, producto o motivo…")
    .fill(`Consumo OT-${order.id}`);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody tr")).toContainText("-2");
  await page
    .locator("tbody tr")
    .getByRole("button", { name: "Ver orden", exact: true })
    .click();
  await expect(page.getByRole("dialog")).toContainText(`Orden OT-${order.id}`);
});
test("insufficient stock preserves order and lets consumption retry after replenishment", async ({
  page,
}) => {
  await enter(page, "/ordenes");
  const { item, order, send } = await materialFixture(page, 0);
  await send({
    kind: "save_order_breakdown",
    id: order.id,
    labor_cents: 1000,
    parts: [{ inventory_id: item.id, quantity: 2, unit_price_cents: 100 }],
  });
  await send({ kind: "set_order_status", id: order.id, status: "en_curso" });
  await page.reload();
  await page.getByRole("searchbox").fill(order.title);
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await page
    .getByRole("button", { name: "Consumir materiales", exact: true })
    .click();
  const before = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  await page
    .getByRole("button", { name: "Confirmar consumo", exact: true })
    .click();
  await expect(page.locator("#order-consumption-error")).toContainText(
    "Stock insuficiente",
  );
  await expect(
    page.getByRole("button", { name: "Confirmar consumo", exact: true }),
  ).toBeEnabled();
  expect(
    await (await page.request.get("/api/admin/state", { headers })).json(),
  ).toEqual(before);
  await send({
    kind: "adjust_stock",
    id: item.id,
    delta: 2,
    reason: "Entrada para trabajo",
  });
  await page
    .getByRole("button", { name: "Confirmar consumo", exact: true })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(
    state.inventory.find((i: { id: number }) => i.id === item.id).quantity,
  ).toBe(0);
  expect(
    state.orders.find((o: { id: number }) => o.id === order.id)
      .materials_consumed,
  ).toBe(true);
});
test("duplicate materials show validation and keep the breakdown form editable", async ({
  page,
}) => {
  await enter(page, "/ordenes");
  const { item, order } = await materialFixture(page);
  await page.reload();
  await page.getByRole("searchbox").fill(order.title);
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await page.getByRole("button", { name: "Definir desglose" }).click();
  const f = page.locator("#order-breakdown-form");
  for (let n = 0; n < 2; n++) {
    await f.getByRole("button", { name: "Añadir material" }).click();
    await f
      .locator(".material-line")
      .last()
      .getByLabel("Referencia", { exact: true })
      .selectOption(String(item.id));
  }
  await f.getByRole("button", { name: "Guardar desglose" }).click();
  await expect(page.locator("#order-breakdown-error")).toContainText(
    "repetidas",
  );
  await expect(
    f.getByRole("button", { name: "Guardar desglose" }),
  ).toBeEnabled();
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(
    state.orders.find((o: { id: number }) => o.id === order.id).estimate_cents,
  ).toBe(9000);
  await f
    .locator(".material-line")
    .last()
    .getByRole("button", { name: "Eliminar referencia" })
    .click();
  await f.getByRole("button", { name: "Guardar desglose" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});
test("service-only breakdown needs no stock consumption and multi-line editor fits mobile", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await enter(page, "/ordenes");
  const { order } = await materialFixture(page);
  await page.reload();
  await page.getByRole("searchbox").fill(order.title);
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await page.getByRole("button", { name: "Definir desglose" }).click();
  const f = page.locator("#order-breakdown-form");
  await f
    .getByLabel("Mano de obra / servicios sin IVA (€)", { exact: true })
    .fill("101.01");
  for (let n = 0; n < 2; n++)
    await f.getByRole("button", { name: "Añadir material" }).click();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await f
    .locator(".material-line")
    .last()
    .getByRole("button", { name: "Eliminar referencia" })
    .click();
  await f
    .locator(".material-line")
    .last()
    .getByRole("button", { name: "Eliminar referencia" })
    .click();
  await expect(f.locator(".material-line")).toHaveCount(0);
  await f.getByRole("button", { name: "Guardar desglose" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("button", { name: /Avanzar orden/ }).click();
  await expect(page.locator("tbody tr .badge")).toHaveText("En curso");
  await page.getByRole("button", { name: /Avanzar orden/ }).click();
  await expect(page.locator("tbody tr .badge")).toHaveText(
    "Listo para entregar",
  );
  await page
    .getByRole("button", { name: `Ver orden ${order.id}`, exact: true })
    .click();
  await expect(page.getByRole("dialog")).toContainText("101,01");
  await expect(
    page.getByRole("button", { name: "Consumir materiales", exact: true }),
  ).toHaveCount(0);
});
