import type { Row } from "../core/models";
import { esc, icon } from "./ui";
export function pageHeading(
  kicker: string,
  title: string,
  sub: string,
  button = "",
) {
  return `<section class="page-heading"><div><span class="eyebrow">${kicker}</span><h1>${title}</h1><p>${sub}</p></div>${button}</section>`;
}
export const newButton = (text: string, kind: string) =>
  `<button class="button primary" data-new="${kind}">${icon("plus")}${text}</button>`;
export function empty(text = "No hay resultados para este filtro.") {
  return `<div class="empty-list">${icon("search")}<p>${text}</p></div>`;
}
export function table(headers: string[], body: string) {
  return `<div class="table-scroll"><table><thead><tr>${headers.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${body}</tbody></table></div>`;
}
export function input(
  name: string,
  title: string,
  type = "text",
  value = "",
  required = true,
) {
  return `<label>${title}<input name="${name}" type="${type}" ${required ? "required" : ""} value="${esc(value)}" ${type === "number" ? 'min="0" step="1"' : ""}></label>`;
}
export function select(
  name: string,
  title: string,
  options: Row[],
  display: (v: Row) => string,
) {
  return `<label>${title}<select name="${name}" aria-label="${esc(title)}" required><option value="">Seleccionar…</option>${options.map((o) => `<option value="${o.id}">${esc(display(o))}</option>`).join("")}</select></label>`;
}
