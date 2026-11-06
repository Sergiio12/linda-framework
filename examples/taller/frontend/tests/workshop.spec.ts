import { test, expect, Page } from "@playwright/test";
const real = process.env.TALLER_BACKEND === "rust";
const secret = real
  ? "nexo-ci-only-0123456789abcdef0123456789abcdef"
  : "demo-workshop-only-not-production";
const headers = { Authorization: `Bearer ${secret}` };
const uid = () =>
  `${Date.now().toString().slice(-7)}${Math.floor(Math.random() * 90 + 10)}`;
async function enter(page: Page, path = "/") {
  await page.goto("/#" + path);
  if (real && path !== "/reservar") {
    await expect(page.locator("#main h1, #login-form")).toBeVisible();
    if (await page.locator("#login-form").isVisible()) {
      await page.getByLabel("Clave de administración").fill(secret);
      await page.getByRole("button", { name: "Entrar al taller" }).click();
    }
  }
  await expect(
    page.locator(path === "/reservar" ? "#booking-form" : "#main h1"),
  ).toBeVisible();
}
async function nextDay(page: Page) {
  const { today } = await (await page.request.get("/api/hello")).json();
  const d = new Date(today + "T12:00Z");
  d.setUTCDate(d.getUTCDate() + 7);
  while (d.getUTCDay() !== 1) d.setUTCDate(d.getUTCDate() + 1);
  return d.toISOString().slice(0, 10);
}
async function submit(page: Page) {
  await page
    .getByRole("dialog")
    .getByRole("button", { name: /^Guardar/ })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
}

test("all fourteen admin sections navigate, render API data and show explicit backend mode", async ({
  page,
}) => {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await enter(page);
  await expect(page.locator(".connection")).toContainText(
    real ? "Linda · Rust" : "Demo",
  );
  for (const path of [
    "/citas",
    "/ordenes",
    "/clientes",
    "/vehiculos",
    "/inventario",
    "/proveedores",
    "/compras",
    "/movimientos",
    "/servicios",
    "/equipo",
    "/facturacion",
    "/informes",
    "/ajustes",
    "/",
  ]) {
    await page.locator(`.sidebar a[href="#${path}"]`).first().click();
    await expect(page.locator("#main h1")).toBeVisible();
    await expect(page.locator(".sidebar .active")).toHaveCount(1);
  }
  await expect(page.locator(".stats-grid .stat-card")).toHaveCount(4);
  expect(errors).toEqual([]);
});
test("create and search a customer, add a vehicle and open its history", async ({
  page,
}) => {
  await enter(page, "/clientes");
  const id = uid(),
    name = `Cliente ${id}`;
  await page
    .getByRole("button", { name: "Nuevo cliente", exact: true })
    .click();
  const form = page.locator("#record-form");
  await form.getByLabel("Nombre y apellidos").fill(name);
  await form.getByLabel("Teléfono").fill(id);
  await form.getByLabel("Correo electrónico").fill("cliente@example.test");
  await submit(page);
  await page.getByRole("searchbox").fill(name);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await page.getByRole("button", { name: "Ver ficha" }).click();
  await expect(page.getByRole("dialog")).toContainText(name);
  await page.keyboard.press("Escape");
  await page.locator('.sidebar a[href="#/vehiculos"]').click();
  await page.getByRole("button", { name: "Nuevo vehículo" }).click();
  await form.getByLabel("Propietario").selectOption({ label: name });
  await form.getByLabel("Matrícula").fill(id.slice(-7));
  await form.getByLabel("Marca", { exact: true }).fill("Toyota");
  await form.getByLabel("Modelo", { exact: true }).fill("Yaris");
  await submit(page);
  await page.getByRole("searchbox").fill(id.slice(-7));
  await page.getByRole("button", { name: "Ver historial" }).click();
  await expect(page.getByRole("dialog")).toContainText("Toyota Yaris");
});
test("new order advances sequentially, produces a printable document and records payment", async ({
  page,
}) => {
  await enter(page, "/ordenes");
  const title = `Cambio de aceite ${uid()}`;
  await page.getByRole("button", { name: "Nueva orden" }).click();
  const f = page.locator("#record-form");
  await f.getByLabel("Vehículo").selectOption("11");
  await f.getByLabel("Técnico responsable").selectOption("1");
  await f.getByLabel("Trabajo a realizar").fill(title);
  await f.getByLabel("Presupuesto").fill("101.01");
  await submit(page);
  await page.getByRole("searchbox").fill(title);
  const row = page.locator("tbody tr");
  await expect(row).toHaveCount(1);
  const id = (await row.locator(".order-id").innerText()).replace("OT-", "");
  await row.getByRole("button", { name: /Avanzar/ }).click();
  await expect(row.locator(".badge")).toHaveText("En curso");
  await row.getByRole("button", { name: /Avanzar/ }).click();
  await expect(row.locator(".badge")).toHaveText("Listo para entregar");
  await page.locator('.sidebar a[href="#/facturacion"]').click();
  await page
    .getByRole("button", { name: "Emitir documento", exact: true })
    .click();
  const orderOptions = await f
    .getByLabel("Orden lista o entregada")
    .locator("option")
    .allTextContents();
  const label = orderOptions.find((x) =>
    x.startsWith("OT-" + Number(id) + " ·"),
  )!;
  await f.getByLabel("Orden lista o entregada").selectOption({ label });
  await submit(page);
  const invoice = page.locator("tbody tr").last();
  await expect(invoice).toContainText("122,22");
  await invoice.getByRole("button", { name: /Ver documento/ }).click();
  await expect(page.getByRole("dialog")).toContainText("sin validez fiscal");
  await expect(page.getByRole("button", { name: /Imprimir/ })).toBeVisible();
  await page.keyboard.press("Escape");
  await invoice.getByRole("button", { name: "Registrar cobro" }).click();
  await expect(invoice.locator(".badge")).toHaveText("Completada");
  await page.reload();
  if (real) {
    /* sessionStorage retains the valid key */
  }
  await expect(page.locator("tbody tr").last().locator(".badge")).toHaveText(
    "Completada",
  );
});
test("inventory creates a reference, enforces zero floor and adjusts stock", async ({
  page,
}) => {
  await enter(page, "/inventario");
  const sku = `TEST-${uid()}`;
  await page
    .getByRole("button", { name: "Añadir referencia", exact: true })
    .click();
  const f = page.locator("#record-form");
  await f.getByLabel("Nombre del producto").fill(sku);
  await f.getByLabel("Referencia / SKU").fill(sku);
  await f.getByLabel("Stock mínimo").fill("2");
  await f.getByLabel("Precio unitario").fill("5.25");
  await submit(page);
  await page.getByRole("searchbox").fill(sku);
  await page.getByRole("button", { name: /Restar una unidad/ }).click();
  await expect(page.locator("#toast")).toContainText("stock resultante");
  await expect(page.locator(".stock")).toContainText("0 unidades");
  await page.getByRole("button", { name: /Añadir una unidad/ }).click();
  await expect(page.locator(".stock")).toContainText("1 unidades");
});
test("public booking, private lookup and admin agenda share the same saved appointment", async ({
  page,
}) => {
  await enter(page, "/reservar");
  const id = uid(),
    date = await nextDay(page),
    f = page.locator("#booking-form");
  await f.getByLabel("Fecha", { exact: true }).fill(date);
  await expect(f.locator("[name=time] option")).not.toHaveCount(1);
  await f.getByLabel("Hora", { exact: true }).selectOption({ index: 1 });
  await f.getByLabel("Nombre y apellidos").fill(`Reserva ${id}`);
  await f.getByLabel("Teléfono").fill(id);
  await f.getByLabel("Correo electrónico").fill("reserva@example.test");
  await f.getByLabel("Matrícula").fill(id.slice(-7));
  await f.getByLabel("Marca del vehículo").fill("Seat");
  await f.getByLabel("Modelo", { exact: true }).fill("Leon");
  await f.locator("[name=consent]").check();
  await f.getByRole("button", { name: "Confirmar mi cita" }).click();
  await expect(
    page.getByRole("heading", { name: "Nos vemos en el taller." }),
  ).toBeVisible();
  const reference = await page.locator(".reference strong").innerText();
  expect(reference).toMatch(/^NX-[a-f0-9]{32}$/);
  const lookup = page.locator("#lookup-form");
  await lookup.getByLabel("Referencia de reserva").fill(reference);
  await lookup.getByLabel("Teléfono").fill("600000000");
  await lookup.getByRole("button").click();
  await expect(page.locator("#lookup-result")).toContainText("No encontramos");
  await lookup.getByLabel("Teléfono").fill(id);
  await lookup.getByRole("button").click();
  await expect(page.locator("#lookup-result")).toContainText("Confirmada");
  await enter(page, "/citas");
  await page.getByLabel("Fecha de la agenda").fill(date);
  await page.getByRole("searchbox").fill(`Reserva ${id}`);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody tr")).toContainText("Online");
});
test("admin booking filters vehicles by owner and supports receive/complete transitions", async ({
  page,
}) => {
  await enter(page, "/citas");
  const id = uid(),
    name = `Cita taller ${id}`;
  const person = await (
    await page.request.post("/api/admin/actions", {
      headers,
      data: {
        kind: "create_customer",
        name,
        phone: id,
        email: "agenda@example.test",
      },
    })
  ).json();
  const car = await (
    await page.request.post("/api/admin/actions", {
      headers,
      data: {
        kind: "create_vehicle",
        customer_id: person.id,
        make: "Seat",
        model: "Ibiza",
        plate: id.slice(-7),
        year: 2020,
        mileage: 1000,
      },
    })
  ).json();
  await page.getByRole("button", { name: "Actualizar datos" }).click();
  const date = await nextDay(page);
  const d = new Date(date + "T12:00Z");
  d.setUTCDate(d.getUTCDate() + 1);
  await page.getByRole("button", { name: "Nueva cita", exact: true }).click();
  const f = page.locator("#record-form");
  await f
    .getByLabel("Cliente", { exact: true })
    .selectOption(String(person.id));
  await expect(f.getByLabel("Vehículo").locator("option")).toHaveCount(2);
  await f.getByLabel("Vehículo").selectOption(String(car.id));
  await f
    .getByLabel("Fecha", { exact: true })
    .fill(d.toISOString().slice(0, 10));
  await f.getByLabel("Servicio").selectOption("3");
  await expect(f.locator("[name=time] option")).not.toHaveCount(1);
  await f.getByLabel("Hora", { exact: true }).selectOption({ index: 1 });
  await f.getByRole("button", { name: "Confirmar cita" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page
    .getByLabel("Fecha de la agenda")
    .fill(d.toISOString().slice(0, 10));
  await page.getByRole("searchbox").fill(name);
  const row = page.locator("tbody tr");
  await row.getByRole("button", { name: "Recibir" }).click();
  await expect(row.locator(".badge")).toHaveText("En taller");
  await row.getByRole("button", { name: "Completar" }).click();
  await expect(row.locator(".badge")).toHaveText("Completada");
});
test("weekends offer no slots and changing date recovers availability", async ({
  page,
}) => {
  await enter(page, "/reservar");
  const date = await nextDay(page),
    saturday = new Date(date + "T12:00Z");
  while (saturday.getUTCDay() !== 6)
    saturday.setUTCDate(saturday.getUTCDate() + 1);
  const f = page.locator("#booking-form");
  await f
    .getByLabel("Fecha", { exact: true })
    .fill(saturday.toISOString().slice(0, 10));
  await expect(f.getByLabel("Hora")).toContainText("Sin disponibilidad");
  await f.getByLabel("Fecha", { exact: true }).fill(date);
  await expect(f.getByLabel("Hora")).toContainText("Selecciona una hora");
});
test("server validation errors keep the form editable and show the actual problem", async ({
  page,
}) => {
  await enter(page, "/clientes");
  await page
    .getByRole("button", { name: "Nuevo cliente", exact: true })
    .click();
  const f = page.locator("#record-form");
  await f.getByLabel("Nombre y apellidos").fill("Nombre válido");
  await f.getByLabel("Teléfono").fill("bad-phone");
  await f.getByLabel("Correo electrónico").fill("valid@example.test");
  await f.getByRole("button", { name: "Guardar", exact: false }).click();
  await expect(page.locator("#record-error")).toContainText("teléfono");
  await expect(
    f.getByRole("button", { name: "Guardar", exact: false }),
  ).toBeEnabled();
  await expect(f.getByLabel("Nombre y apellidos")).toHaveValue("Nombre válido");
});
test("dialog traps keyboard focus and Escape restores focus", async ({
  page,
}) => {
  await enter(page, "/clientes");
  const button = page.getByRole("button", {
    name: "Nuevo cliente",
    exact: true,
  });
  await button.click();
  await expect(page.getByLabel("Cerrar ventana")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(
    page.getByRole("dialog").getByRole("button", { name: /Guardar/ }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Cerrar ventana")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(button).toBeFocused();
});
test("mobile navigation, forms and both views fit 375px without page overflow", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await enter(page);
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await expect(page.locator("#sidebar")).toHaveJSProperty("inert", true);
  await page.getByRole("button", { name: "Abrir navegación" }).click();
  await page.locator('.sidebar a[href="#/clientes"]').click();
  await expect(page.locator("#sidebar")).toHaveJSProperty("inert", true);
  await page
    .getByRole("button", { name: "Nuevo cliente", exact: true })
    .click();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await page.keyboard.press("Escape");
  await enter(page, "/reservar");
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await expect(
    page.getByRole("button", { name: "Confirmar mi cita" }),
  ).toBeVisible();
});
test("failed initial API load is visible and retry recovers", async ({
  page,
}) => {
  await page.route(
    "**/api/hello",
    (route) =>
      route.fulfill({
        status: 503,
        contentType: "application/problem+json",
        body: JSON.stringify({
          detail: "Servidor temporalmente no disponible",
        }),
      }),
    { times: 1 },
  );
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: "No hemos podido cargar el taller" }),
  ).toBeVisible();
  await page.getByRole("button", { name: "Volver a intentar" }).click();
  if (real) {
    await expect(page.locator("#main h1, #login-form")).toBeVisible();
    if (await page.locator("#login-form").isVisible()) {
      await page.getByLabel("Clave de administración").fill(secret);
      await page.getByRole("button", { name: "Entrar al taller" }).click();
    }
  }
  await expect(page.locator(".stats-grid")).toBeVisible();
});
test("real-only identity and private API reject an absent or incorrect key", async ({
  page,
}) => {
  test.skip(!real, "requires the real Linda server");
  const hello = await (await page.request.get("/api/hello")).json();
  expect(hello.mode).toBe("rust");
  expect((await page.request.get("/api/admin/state")).status()).toBe(401);
  expect(
    (
      await page.request.get("/api/admin/state", {
        headers: { Authorization: "Bearer incorrect" },
      })
    ).status(),
  ).toBe(401);
  expect(
    (await page.request.get("/api/admin/state", { headers })).status(),
  ).toBe(200);
  expect((await page.request.get("/actuator/env")).status()).toBe(404);
});

test("skip link focuses main content without changing SPA route", async ({
  page,
}) => {
  await enter(page);
  await page.keyboard.press("Tab");
  await expect(
    page.getByRole("link", { name: "Saltar al contenido" }),
  ).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
  await expect(page.locator(".stats-grid")).toBeVisible();
  expect(new URL(page.url()).hash).toBe("#/");
});
test("settings save updates public contact data through the API", async ({
  page,
}) => {
  await enter(page, "/ajustes");
  const before = await (await page.request.get("/api/public/meta")).json();
  const name = "Taller de prueba " + uid();
  const f = page.locator("#settings-form");
  await f.getByLabel("Nombre del taller").fill(name);
  await f.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.locator("#toast")).toContainText("actualizados");
  await page.locator(".public-link").click();
  await expect(page.locator(".public-header .brand")).toContainText(name);
  await page.request.post("/api/admin/actions", {
    headers,
    data: { kind: "save_settings", ...before.settings },
  });
});

test("editing customer, vehicle, work order and inventory saves without creating duplicates", async ({
  page,
}) => {
  await enter(page, "/clientes");
  let first = page.locator("tbody tr").first();
  await first.getByRole("button", { name: "Editar", exact: true }).click();
  let f = page.locator("#record-form");
  const name = await f.getByLabel("Nombre y apellidos").inputValue();
  await f.getByLabel("Notas", { exact: true }).fill("Contacto revisado");
  await submit(page);
  await expect(first).toContainText(name);
  await page.locator('.sidebar a[href="#/vehiculos"]').click();
  first = page.locator("tbody tr").first();
  await first.getByRole("button", { name: "Editar", exact: true }).click();
  await expect(f.getByLabel("Propietario")).toBeDisabled();
  await f.getByLabel("Kilometraje").fill("77777");
  await submit(page);
  await expect(first).toContainText("77.777");
  await page.locator('.sidebar a[href="#/ordenes"]').click();
  const order = page
    .locator("tbody tr")
    .filter({ has: page.getByRole("button", { name: /Editar orden/ }) })
    .first();
  await order.getByRole("button", { name: /Editar orden/ }).click();
  await f.getByLabel("Notas", { exact: true }).fill("Presupuesto revisado");
  await f.getByLabel("Presupuesto").fill("222.22");
  await submit(page);
  await expect(order).toContainText("222,22");
  await page.locator('.sidebar a[href="#/inventario"]').click();
  first = page.locator("tbody tr").first();
  await first.getByRole("button", { name: /Editar referencia/ }).click();
  await f.getByLabel("Precio unitario").fill("12.34");
  await submit(page);
  await expect(first).toContainText("12,34");
});

test("services can be created, edited, filtered and removed from new public bookings without deletion", async ({
  page,
}) => {
  await enter(page, "/servicios");
  const name = `Servicio navegador ${uid()}`;
  const f = page.locator("#record-form");
  await page
    .getByRole("button", { name: "Añadir servicio", exact: true })
    .click();
  await f.getByLabel("Nombre del servicio").fill(name);
  await f
    .getByLabel("Descripción", { exact: true })
    .fill("Revisión detallada creada desde el navegador.");
  await f.getByLabel("Duración", { exact: true }).selectOption("90");
  await f
    .getByLabel("Precio orientativo con IVA (€)", { exact: true })
    .fill("123.45");
  await f.getByLabel("Icono", { exact: true }).selectOption("wrench");
  await submit(page);
  await page.getByRole("searchbox").fill(name);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody tr")).toContainText("90 min");
  await expect(page.locator("tbody tr")).toContainText("123,45");
  const meta = await (await page.request.get("/api/public/meta")).json();
  expect(meta.services.some((s: { name: string }) => s.name === name)).toBe(
    true,
  );
  await page
    .getByRole("button", { name: "Editar servicio", exact: true })
    .click();
  await expect(
    f.getByLabel("Precio orientativo con IVA (€)", { exact: true }),
  ).toHaveValue("123.45");
  await f.getByLabel("Duración", { exact: true }).selectOption("30");
  await f
    .getByLabel("Precio orientativo con IVA (€)", { exact: true })
    .fill("49.95");
  await f.getByLabel("Disponible para nuevas reservas").uncheck();
  await submit(page);
  await expect(page.locator("tbody tr")).toContainText("30 min");
  await expect(page.locator("tbody tr")).toContainText("49,95");
  await expect(page.locator("tbody tr .badge")).toHaveText("Inactivo");
  await page.getByRole("button", { name: /^Activos/ }).click();
  await expect(page.locator("tbody tr")).toHaveCount(0);
  await page.getByRole("button", { name: /^Inactivos/ }).click();
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await enter(page, "/reservar");
  await expect(page.locator(".service-choice")).not.toContainText([name]);
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  expect(
    state.services.filter((s: { name: string }) => s.name === name),
  ).toHaveLength(1);
});
test("team editor manages availability, hides inactive technicians and protects open work", async ({
  page,
}) => {
  await enter(page, "/equipo");
  const name = `Técnica navegador ${uid()}`,
    f = page.locator("#record-form");
  await page
    .getByRole("button", { name: "Añadir técnico", exact: true })
    .click();
  await f.getByLabel("Nombre y apellidos").fill(name);
  await f.getByLabel("Especialidad").fill("Diagnosis electrónica");
  await f.getByLabel("Color", { exact: true }).selectOption("purple");
  await submit(page);
  await page.getByPlaceholder("Buscar técnico o especialidad…").fill(name);
  await page
    .getByRole("button", { name: "Editar técnico", exact: true })
    .click();
  await f.getByLabel("Activo para nuevas órdenes").uncheck();
  await submit(page);
  await expect(page.locator("tbody tr .badge")).toHaveText("Inactivo");
  await page.locator('.sidebar a[href="#/ordenes"]').click();
  await page.getByRole("button", { name: "Nueva orden", exact: true }).click();
  await expect(
    f.getByLabel("Técnico responsable").locator("option"),
  ).not.toContainText([name]);
  await page.keyboard.press("Escape");
  await page.locator('.sidebar a[href="#/equipo"]').click();
  await page.getByPlaceholder("Buscar técnico o especialidad…").fill(name);
  await page
    .getByRole("button", { name: "Editar técnico", exact: true })
    .click();
  await f.getByLabel("Activo para nuevas órdenes").check();
  await submit(page);
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  const tech = state.technicians.find((t: { name: string }) => t.name === name);
  expect(
    (
      await page.request.post("/api/admin/actions", {
        headers,
        data: {
          kind: "create_order",
          vehicle_id: 11,
          technician_id: tech.id,
          title: "Orden que impide desactivar",
          estimate_cents: 1000,
        },
      })
    ).ok(),
  ).toBe(true);
  await page.reload();
  await page.getByPlaceholder("Buscar técnico o especialidad…").fill(name);
  await expect(page.locator("tbody tr")).toContainText("1 órdenes");
  await page
    .getByRole("button", { name: "Editar técnico", exact: true })
    .click();
  await f.getByLabel("Activo para nuevas órdenes").uncheck();
  await f.getByRole("button", { name: /^Guardar/ }).click();
  await expect(page.locator("#record-error")).toContainText(
    "Reasigna o termina",
  );
  await page.keyboard.press("Escape");
  await expect(page.locator("tbody tr .badge")).toHaveText("Activo");
});
test("an empty active catalogue disables booking without crashing and reactivation recovers", async ({
  page,
}) => {
  await enter(page, "/reservar");
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  const state = await (
    await page.request.get("/api/admin/state", { headers })
  ).json();
  const active = state.services.filter((s: { active: boolean }) => s.active);
  try {
    for (const service of active)
      expect(
        (
          await page.request.post("/api/admin/actions", {
            headers,
            data: { ...service, kind: "save_service", active: false },
          })
        ).ok(),
      ).toBe(true);
    await page.reload();
    await expect(page.locator("#booking-form")).toContainText(
      "No hay servicios disponibles",
    );
    await expect(
      page.getByRole("button", { name: "Confirmar mi cita" }),
    ).toBeDisabled();
    await expect(page.locator("[name=time]")).toContainText(
      "Selecciona un servicio y una fecha",
    );
    expect(errors).toEqual([]);
  } finally {
    for (const service of active)
      expect(
        (
          await page.request.post("/api/admin/actions", {
            headers,
            data: { ...service, kind: "save_service", active: true },
          })
        ).ok(),
      ).toBe(true);
  }
  await page.reload();
  await expect(page.locator(".service-choice")).toHaveCount(active.length);
  await expect(
    page.getByRole("button", { name: "Confirmar mi cita" }),
  ).toBeEnabled();
});
test("catalogue and team tables and dialogs fit a 375px screen", async ({
  page,
}) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await enter(page, "/servicios");
  for (const [path, button] of [
    ["/servicios", "Añadir servicio"],
    ["/equipo", "Añadir técnico"],
  ]) {
    await page.getByRole("button", { name: "Abrir navegación" }).click();
    await page.locator(`.sidebar a[href="#${path}"]`).click();
    await expect(page.locator("#sidebar")).toHaveJSProperty("inert", true);
    await expect(page.locator("#main h1")).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    await page.getByRole("button", { name: button, exact: true }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    await page.keyboard.press("Escape");
  }
});

test("agenda keeps original service name, duration and quote after catalogue edits and deactivation", async ({
  page,
}) => {
  await enter(page, "/reservar");
  const id = uid(),
    name = `Servicio histórico ${id}`;
  const date = new Date((await nextDay(page)) + "T12:00Z");
  date.setUTCDate(date.getUTCDate() + 14);
  const day = date.toISOString().slice(0, 10);
  const serviceResponse = await page.request.post("/api/admin/actions", {
    headers,
    data: {
      kind: "save_service",
      name,
      description: "Servicio para verificar el historial de citas.",
      duration: 90,
      price_cents: 12345,
      icon: "wrench",
      active: true,
    },
  });
  expect(serviceResponse.ok()).toBe(true);
  const service = await serviceResponse.json();
  const slotResponse = await page.request.get(
    `/api/public/slots?date=${day}&service_id=${service.id}`,
  );
  const slots = await slotResponse.json();
  expect(slots.length).toBeGreaterThan(0);
  const reservation = await page.request.post("/api/public/bookings", {
    data: {
      name: `Cliente histórico ${id}`,
      phone: id,
      email: "historico@example.test",
      plate: id.slice(-7),
      make: "Toyota",
      model: "Yaris",
      service_id: service.id,
      date: day,
      time: slots[0],
      consent: true,
    },
  });
  expect(reservation.ok()).toBe(true);
  expect(
    (
      await page.request.post("/api/admin/actions", {
        headers,
        data: {
          ...service,
          kind: "save_service",
          name: name + " actualizado",
          duration: 30,
          price_cents: 4995,
          active: false,
        },
      })
    ).ok(),
  ).toBe(true);
  await enter(page, "/citas");
  await page.getByLabel("Fecha de la agenda").fill(day);
  await page.getByRole("searchbox").fill(name);
  await expect(page.locator("tbody tr")).toHaveCount(1);
  await expect(page.locator("tbody tr")).toContainText("90 min");
  await expect(page.locator("tbody tr")).toContainText("123,45");
  await expect(page.locator("tbody tr")).not.toContainText("actualizado");
});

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
