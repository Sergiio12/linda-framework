import type { Row, Settings, Service } from "../../core/models";
import type { createApiClient } from "../../core/api";
import {
  $,
  esc,
  icon,
  money,
  dayLabel,
  shiftDay,
  label,
  nextWorkingDay,
} from "../../shared/ui";
import { input } from "../../shared/components";
import { renderIcons } from "../../shared/icons";
export interface PublicMeta {
  settings: Settings;
  services: Service[];
  today: string;
}
export interface BookingContext {
  app: HTMLElement;
  meta: PublicMeta | null;
  today: string;
  mode: string;
  request: ReturnType<typeof createApiClient>;
  toast: (message: string) => void;
  fillSlots: (form: HTMLFormElement) => Promise<void>;
  init: () => Promise<void>;
}
export function renderBookingPage(context: BookingContext) {
  const { app, meta, today, mode, request, toast, fillSlots, init } = context;
  app.innerHTML = `<div class="public-site"><header class="public-header"><a class="brand" href="#/reservar"><span class="brand-mark">N</span><span>nexo<span class="brand-point">.</span><small>${esc(meta?.settings.name || "TU TALLER, CONECTADO")}</small></span></a><div><a href="tel:${esc((meta?.settings.phone || "").replace(/ /g, ""))}" class="phone-link">${icon("phone")}${esc(meta?.settings.phone || "Tu taller de confianza")}</a><a class="button secondary" href="#/">Acceso al taller ${icon("arrow-up-right")}</a></div></header><main class="public-main"><section class="booking-hero"><div><span class="eyebrow">BUENAS MANOS. CERO COMPLICACIONES.</span><h1>Cuida de tu coche.<br>Nosotros, del resto<span class="orange-dot">.</span></h1><p>Elige el servicio, encuentra tu hueco y deja tu coche en manos de quienes lo conocen. Así de fácil.</p><div class="booking-proof"><span>${icon("check-circle-2")}Sin llamadas ni esperas</span><span>${icon("shield-check")}Atención de confianza</span></div></div><div class="public-illustration"><span class="illustration-ring"></span>${icon("car")}<span class="floating-label">${icon("check")}Tu próxima revisión, resuelta.</span><span class="floating-date">${icon("calendar-days")}Un hueco para ti.</span></div></section>${!meta ? `<div class="notice">No se pudo conectar con el taller. <button id="retry-public" class="text-link">Reintentar</button></div>` : `<div class="booking-layout"><section class="booking-form-panel"><div class="booking-step"><b>01</b><div><h2>¿Qué necesita tu coche?</h2><p>Selecciona el servicio que mejor encaja.</p></div></div><form id="booking-form"><div class="service-grid">${meta.services.length ? "" : '<p class="form-note full" role="status">No hay servicios disponibles para nuevas reservas. Contacta con el taller.</p>'}${meta.services.map((s: Row, idx: number) => `<label class="service-choice"><input type="radio" name="service_id" value="${s.id}" ${idx === 0 ? "checked" : ""} required><span class="service-choice-body"><span class="service-icon">${icon(s.icon)}</span><strong>${esc(s.name)}</strong><small>${esc(s.description)}</small><span><b>Desde ${money(s.price_cents)}</b><small>${s.duration} min</small></span></span></label>`).join("")}</div><div class="booking-step"><b>02</b><div><h2>Encuentra tu momento.</h2><p>De lunes a viernes, de 09:00 a 18:00.</p></div></div><div class="form-grid">${input("date", "Fecha", "date", nextWorkingDay(today))}<label>Hora<select name="time" aria-label="Hora" required><option value="">Buscando disponibilidad…</option></select></label></div><div class="booking-step"><b>03</b><div><h2>Nos vemos muy pronto.</h2><p>Unos datos para preparar tu visita.</p></div></div><div class="form-grid">${input("name", "Nombre y apellidos")}${input("phone", "Teléfono", "tel")}${input("email", "Correo electrónico", "email")}${input("plate", "Matrícula")}${input("make", "Marca del vehículo")}${input("model", "Modelo")}${input("notes", "¿Algo que debamos saber?", "text", "", false)}</div><label class="consent"><input name="consent" type="checkbox" required><span>Acepto que el taller utilice estos datos únicamente para gestionar esta cita. No se enviarán comunicaciones comerciales.</span></label><p class="form-note">Precios orientativos, IVA incluido. La reserva no realiza ningún cobro ni envía SMS o correo automáticamente.</p><p id="booking-error" class="form-error" role="alert"></p><button type="submit" class="button primary booking-submit" ${meta.services.length ? "" : "disabled"}>Confirmar mi cita ${icon("arrow-right")}</button></form></section><aside class="booking-aside"><div class="trust-card"><span class="trust-icon">${icon("wrench")}</span><h2>Tu taller de siempre.<br>Más cerca que nunca.</h2><p>Una buena revisión empieza por escucharte. Cuéntanos lo que necesitas y prepararemos tu visita.</p><div>${icon("map-pin")}<span>${esc(meta.settings.address)}</span></div><div>${icon("phone")}<span>${esc(meta.settings.phone)}</span></div><div>${icon("clock")}<span>Lunes a viernes · 09:00–18:00<br>Hora local de Madrid</span></div></div><div class="lookup-card"><h3>¿Ya tienes una cita?</h3><p>Consulta tu reserva con la referencia y el teléfono que utilizaste.</p><form id="lookup-form">${input("reference", "Referencia de reserva")}${input("phone", "Teléfono", "tel")}<button class="text-link" type="submit">Consultar mi cita ${icon("arrow-right")}</button><p id="lookup-result" role="status"></p></form></div></aside></div>`}<div class="public-bottom"><span>${icon("shield-check")}Tus datos no se muestran a otros clientes.</span><span>${mode === "demo" ? "Demostración Node · no uses datos reales" : mode === "rust" ? "Reservas gestionadas con Linda / Rust" : "Conexión no disponible"}</span></div></main><footer class="public-footer"><span>© ${today.slice(0, 4) || "2026"} ${esc(meta?.settings.name || "Nexo Taller")}</span><span>Hecho para cuidar de lo que te mueve. <b class="footer-n">n.</b></span></footer></div><div id="toast" role="status"></div><div id="modal-root"></div>`;
  renderIcons();
  document
    .querySelector("#retry-public")
    ?.addEventListener("click", () => void init());
  if (!meta) return;
  const form = $<HTMLFormElement>("#booking-form");
  const date = form.elements.namedItem("date") as HTMLInputElement;
  date.min = today;
  date.max = shiftDay(today, 90);
  form
    .querySelectorAll("input[name=service_id],input[name=date]")
    .forEach((el) => el.addEventListener("change", () => void fillSlots(form)));
  void fillSlots(form);
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = form.querySelector<HTMLButtonElement>("[type=submit]")!;
    btn.disabled = true;
    const values = Object.fromEntries(new FormData(form));
    try {
      const result = await request("/api/public/bookings", {
        method: "POST",
        body: JSON.stringify({
          ...values,
          service_id: Number(values.service_id),
          consent: values.consent === "on",
        }),
      });
      form.innerHTML = `<div class="booking-confirmation"><span class="success-symbol">${icon("check-check")}</span><span class="eyebrow">YA TIENES TU HUECO</span><h2>Nos vemos en el taller.</h2><p>Tu cita está registrada para el <strong>${dayLabel(result.date)}</strong> a las <strong>${esc(result.time)}</strong>.</p><div class="reference"><small>GUARDA TU REFERENCIA</small><strong>${esc(result.reference)}</strong><button type="button" id="copy-reference" class="text-link">${icon("copy")}Copiar referencia</button></div><p>Para cualquier cambio, llama al ${esc(meta!.settings.phone)}. No hemos enviado ninguna notificación automática.</p><a class="button secondary" href="#/reservar" id="new-booking">Volver a reservar</a></div>`;
      renderIcons();
      $("#copy-reference").addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(result.reference);
          toast("Referencia copiada");
        } catch {
          toast("Selecciona y copia la referencia manualmente");
        }
      });
      $("#new-booking").addEventListener("click", (e) => {
        e.preventDefault();
        renderBookingPage(context);
      });
    } catch (err) {
      $("#booking-error").textContent =
        err instanceof Error ? err.message : "No se pudo reservar";
      btn.disabled = false;
      void fillSlots(form);
    }
  });
  $<HTMLFormElement>("#lookup-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const values = Object.fromEntries(
      new FormData(e.currentTarget as HTMLFormElement),
    );
    try {
      const a = await request("/api/public/lookup", {
        method: "POST",
        body: JSON.stringify(values),
      });
      $("#lookup-result").textContent =
        `${a.service} · ${dayLabel(a.date)} · ${a.time} · ${label[a.status]}`;
    } catch (err) {
      $("#lookup-result").textContent =
        err instanceof Error ? err.message : "No se pudo consultar";
    }
  });
}
