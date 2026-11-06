import { test, expect } from "@playwright/test";
import { headers, uid, enter } from "./helpers";
test("supplier editor supports edits, deactivation, filters and safe spreadsheet export", async ({
  page,
}) => {
  await enter(page, "/proveedores");
  const name = `=Proveedor ${uid()}`,
    f = page.locator("#purchasing-form");
  await page
    .getByRole("button", { name: "Añadir proveedor", exact: true })
    .click();
  await f.getByLabel("Nombre del proveedor").fill(name);
  await f.getByLabel("Teléfono").fill("927123456");
  await f.getByLabel("Correo electrónico").fill("compras@example.test");
  await f
    .getByLabel("Dirección", { exact: true })
    .fill("Calle del almacén, 12");
  await f.getByLabel("Notas", { exact: true }).fill("Contacto de pruebas");
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByPlaceholder("Buscar proveedor, teléfono o email…").fill(name);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  const downloadPromise = page.waitForEvent("download");
  await page.getByRole("button", { name: "Exportar CSV" }).click();
  const download = await downloadPromise;
  expect(download.suggestedFilename()).toBe("proveedores.csv");
  const stream = await download.createReadStream();
  const chunks: Buffer[] = [];
  for await (const chunk of stream!) chunks.push(Buffer.from(chunk));
  expect(Buffer.concat(chunks).toString("utf8")).toContain("'=Proveedor");
  await page.getByRole("button", { name: "Editar proveedor" }).click();
  await expect(f.getByLabel("Notas", { exact: true })).toHaveValue(
    "Contacto de pruebas",
  );
  await f.getByLabel("Activo para nuevos pedidos").uncheck();
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("tbody tr .badge")).toHaveText("Inactivo");
  await page.getByRole("button", { name: "Activos", exact: true }).click();
  await expect(page.locator("tbody tr")).toHaveCount(0);
  await page.getByRole("button", { name: "Inactivos", exact: true }).click();
  await expect(page.locator("tbody tr")).toHaveCount(1);
});
test("purchase draft editor, supplier protection, full receipt and stock ledger work end to end", async ({
  page,
}) => {
  await enter(page, "/compras");
  const name = `Proveedor compra ${uid()}`;
  const vendorResponse = await page.request.post("/api/admin/actions", {
    headers,
    data: {
      kind: "save_supplier",
      name,
      phone: "927123456",
      email: "compras@example.test",
      address: "Calle de pruebas, 12",
      active: true,
    },
  });
  expect(vendorResponse.ok()).toBe(true);
  const vendor = await vendorResponse.json();
  await page.reload();
  const before = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  await page.getByRole("button", { name: "Nuevo pedido", exact: true }).click();
  const f = page.locator("#purchasing-form");
  await f
    .getByLabel("Proveedor", { exact: true })
    .selectOption(String(vendor.id));
  let line = f.locator(".purchase-line").first();
  await line.getByLabel("Referencia", { exact: true }).selectOption("81");
  await line.getByLabel("Cantidad", { exact: true }).fill("3");
  await line
    .getByLabel("Coste unitario sin IVA (€)", { exact: true })
    .fill("12.34");
  await f.getByRole("button", { name: "Añadir referencia" }).click();
  line = f.locator(".purchase-line").last();
  await line.getByLabel("Referencia", { exact: true }).selectOption("82");
  await line.getByLabel("Cantidad", { exact: true }).fill("2");
  await line
    .getByLabel("Coste unitario sin IVA (€)", { exact: true })
    .fill("25.00");
  await expect(f.locator("#purchase-total")).toContainText("87,02");
  await f.getByLabel("Notas del pedido").fill("Pedido navegador de prueba");
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page
    .getByPlaceholder("Buscar pedido, proveedor o referencia…")
    .fill(name);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody tr")).toContainText("Borrador");
  await page.getByRole("button", { name: "Editar pedido" }).click();
  await expect(f.locator(".purchase-line")).toHaveCount(2);
  await expect(
    f.locator(".purchase-line").first().getByLabel("Cantidad", { exact: true }),
  ).toHaveValue("3");
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Ver pedido", exact: true }).click();
  await page.getByRole("button", { name: "Marcar como pedido" }).click();
  await expect(page.getByRole("dialog")).toContainText(
    "no se envía ninguna notificación",
  );
  await page.getByRole("button", { name: /^Confirmar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("tbody tr .badge")).toHaveText(
    "Pedido al proveedor",
  );
  await expect(page.getByRole("button", { name: "Editar pedido" })).toHaveCount(
    0,
  );
  expect(
    (
      await page.request.post("/api/admin/actions", {
        headers,
        data: { ...vendor, kind: "save_supplier", active: false },
      })
    ).status(),
  ).toBe(409);
  await page.getByRole("button", { name: "Ver pedido", exact: true }).click();
  await page.getByRole("button", { name: "Recibir material" }).click();
  await expect(page.getByRole("dialog")).toContainText("no se puede repetir");
  await page.getByRole("button", { name: /^Confirmar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("tbody tr .badge")).toHaveText("Recibido");
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(state.inventory[0].quantity).toBe(before.inventory[0].quantity + 3);
  expect(state.inventory[1].quantity).toBe(before.inventory[1].quantity + 2);
  const purchase = state.purchase_orders.find(
    (p: { supplier_id: number }) => p.supplier_id === vendor.id,
  );
  await page.locator('.sidebar a[href="#/movimientos"]').click();
  await page
    .getByPlaceholder("Buscar referencia, producto o motivo…")
    .fill(purchase.number);
  await expect(page.locator("tbody tr")).toHaveCount(2);
  await page
    .locator("tbody tr")
    .first()
    .getByRole("button", { name: "Ver pedido" })
    .click();
  await expect(page.getByRole("dialog")).toContainText(
    "Recepción completa registrada",
  );
  await expect(
    page.getByRole("button", { name: "Recibir material" }),
  ).toHaveCount(0);
});
test("duplicate purchase lines show server validation and preserve an editable draft form", async ({
  page,
}) => {
  await enter(page, "/compras");
  const vendor = await (
    await page.request.post("/api/admin/actions", {
      headers,
      data: {
        kind: "save_supplier",
        name: `Proveedor validación ${uid()}`,
        phone: "927123456",
        email: "compras@example.test",
        address: "Calle de pruebas, 12",
        active: true,
      },
    })
  ).json();
  await page.reload();
  await page.getByRole("button", { name: "Nuevo pedido", exact: true }).click();
  const f = page.locator("#purchasing-form");
  await f
    .getByLabel("Proveedor", { exact: true })
    .selectOption(String(vendor.id));
  await f
    .locator(".purchase-line")
    .first()
    .getByLabel("Referencia", { exact: true })
    .selectOption("81");
  await f.getByRole("button", { name: "Añadir referencia" }).click();
  await f
    .locator(".purchase-line")
    .last()
    .getByLabel("Referencia", { exact: true })
    .selectOption("81");
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.locator("#purchasing-error")).toContainText("repetidas");
  await expect(f.getByRole("button", { name: /^Guardar/ })).toBeEnabled();
  await f
    .locator(".purchase-line")
    .last()
    .getByRole("button", { name: "Eliminar referencia" })
    .click();
  await expect(f.locator(".purchase-line")).toHaveCount(1);
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
});
test("cancelling a purchase leaves stock unchanged and unlocks supplier deactivation", async ({
  page,
}) => {
  await enter(page, "/compras");
  const vendor = await (
    await page.request.post("/api/admin/actions", {
      headers,
      data: {
        kind: "save_supplier",
        name: `Proveedor cancelación ${uid()}`,
        phone: "927123456",
        email: "compras@example.test",
        address: "Calle de pruebas, 12",
        active: true,
      },
    })
  ).json();
  const purchase = await (
    await page.request.post("/api/admin/actions", {
      headers,
      data: {
        kind: "save_purchase_order",
        supplier_id: vendor.id,
        lines: [{ inventory_id: 81, quantity: 1, unit_cost_cents: 100 }],
      },
    })
  ).json();
  const before = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  await page.reload();
  await page
    .getByPlaceholder("Buscar pedido, proveedor o referencia…")
    .fill(purchase.number);
  await page.getByRole("button", { name: "Ver pedido", exact: true }).click();
  await page
    .getByRole("button", { name: "Cancelar pedido", exact: true })
    .click();
  await page.getByRole("button", { name: /^Confirmar/ }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.locator("tbody tr .badge")).toHaveText("Cancelado");
  const after = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(after.inventory).toEqual(before.inventory);
  expect(after.stock_movements).toEqual(before.stock_movements);
  expect(
    (
      await page.request.post("/api/admin/actions", {
        headers,
        data: { ...vendor, kind: "save_supplier", active: false },
      })
    ).ok(),
  ).toBe(true);
});
test("purchasing views, multi-line editor and navigation fit a mobile screen", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await enter(page, "/compras");
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  for (const path of ["/proveedores", "/movimientos", "/compras"]) {
    await page.getByRole("button", { name: "Abrir navegación" }).click();
    await page.locator(`.sidebar a[href="#${path}"]`).click();
    await expect(page.locator("#sidebar")).toHaveJSProperty("inert", true);
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
  }
  await page.getByRole("button", { name: "Nuevo pedido", exact: true }).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.getByRole("button", { name: "Añadir referencia" }).click();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await page.keyboard.press("Escape");
  expect(errors).toEqual([]);
});
