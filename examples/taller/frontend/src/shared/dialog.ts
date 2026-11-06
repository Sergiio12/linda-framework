import { $, icon } from "./ui";
import { renderIcons } from "./icons";
let priorFocus: HTMLElement | null = null;
export function modal(title: string, body: string) {
  priorFocus = document.activeElement as HTMLElement;
  $("#modal-root").innerHTML =
    `<div class="modal-overlay"><section class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title"><div class="modal-header"><span class="eyebrow">NEXO · TU TALLER CONECTADO</span><button class="icon-button" data-close aria-label="Cerrar ventana">${icon("x")}</button></div><h2 id="modal-title">${title}</h2>${body}</section></div>`;
  document.body.classList.add("modal-open");
  $("[data-close]").addEventListener("click", closeModal);
  $(".modal-overlay").addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeModal();
  });
  renderIcons();
  $(".modal").querySelector<HTMLElement>("input,select,button")?.focus();
}
export function closeModal() {
  $("#modal-root").innerHTML = "";
  document.body.classList.remove("modal-open");
  if (priorFocus?.isConnected) priorFocus.focus();
}
