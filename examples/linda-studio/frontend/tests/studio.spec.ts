import { test, expect } from "@playwright/test";

test("overview and code tabs work", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toContainText(
    "Tu backend.",
  );
  await page.getByRole("tab", { name: "main.rs" }).click();
  await expect(page.locator(".numbered-code")).toContainText(
    "ApplicationContext",
  );
  await page.getByRole("tab", { name: "Cargo.toml" }).click();
  await expect(page.locator(".numbered-code")).toContainText("[dependencies]");
  await page.getByRole("link", { name: "Empieza a construir" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Tu primera aplicación",
  );
});

test("global search supports keyboard and has a focus trap", async ({
  page,
}) => {
  await page.goto("/");
  await page.keyboard.press("Control+k");
  await page
    .getByRole("textbox", { name: "Buscar documentación" })
    .fill("Controladores");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Controladores REST",
  );
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.getByRole("button", { name: "Buscar en Linda" }).click();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Buscar en Linda" }),
  ).toBeFocused();
});

test("module filters, search and detail modal", async ({ page }) => {
  await page.goto("/#/modules");
  await expect(page.locator(".module-card")).toHaveCount(8);
  await page.getByRole("button", { name: "Operación", exact: true }).click();
  await expect(page.locator(".module-card")).toHaveCount(2);
  await page.getByRole("button", { name: "Todos", exact: true }).click();
  await page.getByRole("textbox", { name: "Filtrar módulos" }).fill("Data");
  await expect(page.locator(".module-card")).toHaveCount(1);
  await page.locator(".module-card").click();
  await expect(page.getByRole("dialog")).toContainText(
    "No es un ORM automático",
  );
  await page.getByRole("button", { name: "Cerrar la ventana" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page
    .getByRole("textbox", { name: "Filtrar módulos" })
    .fill("does-not-exist");
  await expect(page.locator(".no-results")).toBeVisible();
});

test("theme preference survives reload", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Cambiar tema" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

test("playground sends requests, shows validation and rejects external URLs", async ({
  page,
}) => {
  await page.goto("/#/playground");
  await expect(page.locator("#api-mode")).toContainText(
    /demostración|Backend Rust/,
  );
  await page.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect(page.locator("#response-status")).toContainText("200");
  await expect(page.locator("#response-output")).toContainText("Hola, mundo");
  await page.getByRole("button", { name: "Crear", exact: true }).click();
  await page.locator("#request-body").fill('{"name":""}');
  await page.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect(page.locator("#response-status")).toContainText("422");
  await page.locator("#request-method").selectOption("PUT");
  await page.locator("#request-path").fill("/api/projects/99999999");
  await page.locator("#request-body").fill('{"name":"Valid update"}');
  await page.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect(page.locator("#response-status")).toContainText("404");
  await page.locator("#request-path").fill("https://example.com");
  await page.getByRole("button", { name: "Enviar", exact: true }).click();
  await expect(page.locator("#toast")).toContainText("ruta local");
});

test("projects create, persist after navigation, escape HTML and delete", async ({
  page,
}) => {
  await page.goto("/#/playground");
  const name = `<img src=x onerror=alert(1)> ${Date.now()}`;
  await page.locator("#project-name").fill(name);
  await page.getByRole("button", { name: "Crear proyecto" }).click();
  await expect(
    page.locator(".project-row").filter({ hasText: name }),
  ).toBeVisible();
  await expect(page.locator("#project-list img")).toHaveCount(0);
  await page.goto("/#/architecture");
  await page.goto("/#/playground");
  const row = page.locator(".project-row").filter({ hasText: name });
  await expect(row).toBeVisible();
  await row.getByRole("button", { name: "Eliminar" }).click();
  await expect(row).toHaveCount(0);
});

test("backend failures are visible and recoverable", async ({ page }) => {
  await page.route("**/api/**", (route) => route.abort());
  await page.goto("/#/playground");
  await expect(page.locator("#api-mode")).toContainText("sin conexión");
  await expect(page.locator("#project-list")).toContainText(
    "No se pudieron cargar",
  );
  await page.unroute("**/api/**");
  await page.getByRole("button", { name: "Reconectar" }).click();
  await expect(page.locator("#api-mode")).toContainText(
    /demostración|Backend Rust/,
  );
  await expect(page.locator(".project-row").first()).toBeVisible();
});

test("all routes render without errors or horizontal overflow on mobile", async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  for (const route of [
    "/",
    "/modules",
    "/docs",
    "/docs/controllers",
    "/docs/injection",
    "/architecture",
    "/playground",
    "/diagnostics",
    "/examples",
    "/community",
    "/changelog",
    "/unknown",
  ]) {
    await page.goto(`/#${route}`);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      route,
    ).toBe(true);
  }
  expect(errors).toEqual([]);
});

test("mobile menu navigates and closes", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await page.getByRole("button", { name: "Abrir navegación" }).click();
  await page.getByRole("link", { name: "Arquitectura", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toContainText(
    "Explícito.",
  );
  await expect(page.locator("body")).not.toHaveClass(/nav-open/);
});

test("backend identity matches the requested test mode", async ({
  request,
}) => {
  const response = await request.get("/api/hello");
  expect(response.ok()).toBe(true);
  expect((await response.json()).mode).toBe(
    process.env.STUDIO_BACKEND === "rust" ? "rust" : "demo",
  );
});

test("skip link focuses main without breaking hash navigation", async ({
  page,
}) => {
  await page.goto("/#/docs");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.locator("#main")).toBeFocused();
  await expect(page).toHaveURL(/#\/docs$/);
  await expect(page.getByRole("heading", { level: 1 })).toContainText(
    "Menos dudas",
  );
});

test("diagnostics reads each endpoint and supports manual refresh", async ({
  page,
}) => {
  await page.goto("/#/diagnostics");
  await expect(page.locator("#diagnostics-mode")).toContainText(
    /demostración|Backend Rust/,
  );
  await expect(page.locator("#diagnostic-health .reading-summary")).toHaveText(
    "UP",
  );
  for (const id of ["health", "info", "metrics", "mappings"]) {
    await expect(page.locator(`#diagnostic-${id}`)).toHaveAttribute(
      "data-state",
      "ok",
    );
  }
  await page.locator("#diagnostic-mappings summary").click();
  await expect(page.locator("#diagnostic-mappings pre")).toContainText(
    "/api/projects",
  );
  await expect(page.locator("#diagnostics-time")).toContainText(
    "Última consulta",
  );
  await page.getByRole("button", { name: "Actualizar lecturas" }).click();
  await expect(
    page.getByRole("button", { name: "Actualizar lecturas" }),
  ).toBeEnabled();
});

test("diagnostics treats 503 health as a reading and isolates missing endpoints", async ({
  page,
}) => {
  await page.route("**/actuator/health", (route) =>
    route.fulfill({
      status: 503,
      contentType: "application/json",
      body: JSON.stringify({ status: "DOWN", components: {} }),
    }),
  );
  await page.route("**/actuator/info", (route) =>
    route.fulfill({
      status: 404,
      contentType: "application/problem+json",
      body: JSON.stringify({ detail: "Not exposed" }),
    }),
  );
  await page.goto("/#/diagnostics");
  await expect(page.locator("#diagnostic-health .reading-summary")).toHaveText(
    "DOWN",
  );
  await expect(page.locator("#diagnostic-health .reading-status")).toHaveText(
    "HTTP 503",
  );
  await expect(page.locator("#diagnostic-info .reading-summary")).toHaveText(
    "Endpoint no disponible",
  );
  await expect(page.locator("#diagnostic-metrics")).toHaveAttribute(
    "data-state",
    "ok",
  );
  await expect(page.locator("#diagnostic-mappings")).toHaveAttribute(
    "data-state",
    "ok",
  );
});

test("diagnostics handles network failure and recovers", async ({ page }) => {
  await page.route("**/actuator/**", (route) => route.abort());
  await page.goto("/#/diagnostics");
  await expect(page.locator("#diagnostic-health")).toHaveAttribute(
    "data-state",
    "error",
  );
  await page.unroute("**/actuator/**");
  await page.getByRole("button", { name: "Actualizar lecturas" }).click();
  await expect(page.locator("#diagnostic-health .reading-summary")).toHaveText(
    "UP",
  );
});

test("projects can be edited with validation and survive reload", async ({
  page,
}) => {
  await page.goto("/#/playground");
  const name = `Edit test ${Date.now()}`;
  await page.locator("#project-name").fill(name);
  await page.getByRole("button", { name: "Crear proyecto" }).click();
  const row = page.locator(".project-row").filter({ hasText: name });
  await row.getByRole("button", { name: "Editar" }).click();
  await expect(page.locator("#edit-project-name")).toBeFocused();
  await page.locator("#edit-project-name").fill("   ");
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.locator("#edit-project-error")).not.toBeEmpty();
  const renamed = `Renamed <script> ${Date.now()}`;
  await page.locator("#edit-project-name").fill(renamed);
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await page.reload();
  const updatedRow = page.locator(".project-row").filter({ hasText: renamed });
  await expect(updatedRow).toBeVisible();
  await expect(page.locator("#project-list script")).toHaveCount(0);
  await updatedRow.getByRole("button", { name: "Eliminar" }).click();
  await expect(updatedRow).toHaveCount(0);
});

test("edit cancellation does not save and server failures keep the dialog open", async ({
  page,
}) => {
  await page.goto("/#/playground");
  const edit = page.locator(".edit-project").first();
  await edit.click();
  await page.locator("#edit-project-name").fill("Not saved");
  await page.getByRole("button", { name: "Cancelar", exact: true }).click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(edit).toBeFocused();
  await edit.click();
  await page.route("**/api/projects/*", (route) =>
    route.request().method() === "PUT"
      ? route.fulfill({
          status: 404,
          contentType: "application/problem+json",
          body: '{"detail":"Missing"}',
        })
      : route.continue(),
  );
  await page.locator("#edit-project-name").fill("Valid name");
  await page.getByRole("button", { name: "Guardar cambios" }).click();
  await expect(page.locator("#edit-project-error")).toContainText(
    "ya no existe",
  );
  await expect(page.getByRole("dialog")).toBeVisible();
  await expect(
    page.getByRole("button", { name: "Guardar cambios" }),
  ).toBeEnabled();
});
