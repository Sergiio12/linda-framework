import { expect, type Page } from "@playwright/test";
export const real = process.env.TALLER_BACKEND === "rust";
export const secret = real
  ? "nexo-ci-only-0123456789abcdef0123456789abcdef"
  : "demo-workshop-only-not-production";
export const headers = { Authorization: `Bearer ${secret}` };
export const uid = () =>
  `${Date.now().toString().slice(-7)}${Math.floor(Math.random() * 90 + 10)}`;
export async function enter(page: Page, path = "/") {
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
export async function nextDay(page: Page) {
  const { today } = await (await page.request.get("/api/hello")).json();
  const d = new Date(today + "T12:00Z");
  d.setUTCDate(d.getUTCDate() + 7);
  while (d.getUTCDay() !== 1) d.setUTCDate(d.getUTCDate() + 1);
  return d.toISOString().slice(0, 10);
}
export async function submit(page: Page) {
  await page
    .getByRole("dialog")
    .getByRole("button", { name: /^Guardar/ })
    .click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
}
