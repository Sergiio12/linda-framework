export const $ = <T extends Element = HTMLElement>(q: string) =>
  document.querySelector<T>(q)!;
export const esc = (x: unknown) =>
  String(x ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ]!,
  );
export const icon = (n: string) =>
  `<i data-lucide="${n}" aria-hidden="true"></i>`;
export const money = (c: number) =>
  new Intl.NumberFormat("es-ES", {
    style: "currency",
    currency: "EUR",
    maximumFractionDigits: 2,
  }).format(c / 100);
export const dayLabel = (
  d: string,
  opts: Intl.DateTimeFormatOptions = {
    weekday: "long",
    day: "numeric",
    month: "long",
  },
) =>
  new Intl.DateTimeFormat("es-ES", {
    ...opts,
    timeZone: "Europe/Madrid",
  }).format(new Date(d + "T12:00:00Z"));
export const shiftDay = (d: string, n: number) => {
  const date = new Date(d + "T12:00:00Z");
  date.setUTCDate(date.getUTCDate() + n);
  return date.toISOString().slice(0, 10);
};
export const label: Record<string, string> = {
  confirmada: "Confirmada",
  en_taller: "En taller",
  completada: "Completada",
  cancelada: "Cancelada",
  pendiente: "Pendiente",
  en_curso: "En curso",
  listo: "Listo para entregar",
  entregado: "Entregado",
};
export const badge = (s: string) =>
  `<span class="badge ${s}"><b></b>${esc(label[s] || s)}</span>`;
export const initials = (name: string) =>
  name
    .split(" ")
    .slice(0, 2)
    .map((x) => x[0])
    .join("");
export const avatar = (name: string, c = "blue") =>
  `<span class="avatar ${c}">${esc(initials(name))}</span>`;
export const nextWorkingDay = (d: string) => {
  let next = shiftDay(d, 1);
  while ([0, 6].includes(new Date(next + "T12:00:00Z").getUTCDay()))
    next = shiftDay(next, 1);
  return next;
};
