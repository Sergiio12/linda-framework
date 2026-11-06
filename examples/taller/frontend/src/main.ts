import "./fonts.css";
import "./style.css";
import {
  createIcons,
  LayoutDashboard,
  CalendarDays,
  ClipboardList,
  Users,
  Car,
  Package,
  Receipt,
  BarChart3,
  Settings,
  Search,
  Plus,
  ArrowUpRight,
  ArrowRight,
  ChevronRight,
  ChevronLeft,
  ChevronDown,
  Check,
  CheckCheck,
  X,
  Clock,
  Wrench,
  Bell,
  ExternalLink,
  RefreshCw,
  LogOut,
  Menu,
  Phone,
  Mail,
  MapPin,
  ShieldCheck,
  CircleDot,
  ScanLine,
  Copy,
  Printer,
  Wallet,
  CheckCircle2,
  AlertCircle,
  TrendingUp,
  MoreHorizontal,
} from "lucide";
const icons = {
  LayoutDashboard,
  CalendarDays,
  ClipboardList,
  Users,
  Car,
  Package,
  Receipt,
  BarChart3,
  Settings,
  Search,
  Plus,
  ArrowUpRight,
  ArrowRight,
  ChevronRight,
  ChevronLeft,
  ChevronDown,
  Check,
  CheckCheck,
  X,
  Clock,
  Wrench,
  Bell,
  ExternalLink,
  RefreshCw,
  LogOut,
  Menu,
  Phone,
  Mail,
  MapPin,
  ShieldCheck,
  CircleDot,
  ScanLine,
  Copy,
  Printer,
  Wallet,
  CheckCircle2,
  AlertCircle,
  TrendingUp,
  MoreHorizontal,
};
type Row = Record<string, any>;
type State = {
  settings: Row;
  customers: Row[];
  vehicles: Row[];
  services: Row[];
  technicians: Row[];
  orders: Row[];
  appointments: Row[];
  invoices: Row[];
  inventory: Row[];
  activity: Row[];
};
const $ = <T extends Element = HTMLElement>(q: string) =>
  document.querySelector<T>(q)!;
const esc = (x: unknown) =>
  String(x ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ]!,
  );
const icon = (n: string) => `<i data-lucide="${n}" aria-hidden="true"></i>`;
const money = (c: number) =>
  new Intl.NumberFormat("es-ES", {
    style: "currency",
    currency: "EUR",
    maximumFractionDigits: 2,
  }).format(c / 100);
const dayLabel = (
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
const shiftDay = (d: string, n: number) => {
  const date = new Date(d + "T12:00:00Z");
  date.setUTCDate(date.getUTCDate() + n);
  return date.toISOString().slice(0, 10);
};
const label: Record<string, string> = {
  confirmada: "Confirmada",
  en_taller: "En taller",
  completada: "Completada",
  cancelada: "Cancelada",
  pendiente: "Pendiente",
  en_curso: "En curso",
  listo: "Listo para entregar",
  entregado: "Entregado",
};
const badge = (s: string) =>
  `<span class="badge ${s}"><b></b>${esc(label[s] || s)}</span>`;
const initials = (name: string) =>
  name
    .split(" ")
    .slice(0, 2)
    .map((x) => x[0])
    .join("");
const avatar = (name: string, c = "blue") =>
  `<span class="avatar ${c}">${esc(initials(name))}</span>`;
const nav = [
  ["/", "Vista general", "layout-dashboard"],
  ["/citas", "Agenda de citas", "calendar-days"],
  ["/ordenes", "Órdenes de trabajo", "clipboard-list"],
  ["/clientes", "Clientes", "users"],
  ["/vehiculos", "Vehículos", "car"],
  ["/inventario", "Inventario", "package"],
  ["/servicios", "Servicios", "wrench"],
  ["/equipo", "Equipo", "users"],
  ["/facturacion", "Facturación", "receipt"],
  ["/informes", "Informes", "bar-chart-3"],
];
const nextWorkingDay = (d: string) => {
  let next = shiftDay(d, 1);
  while ([0, 6].includes(new Date(next + "T12:00:00Z").getUTCDay()))
    next = shiftDay(next, 1);
  return next;
};
let route = location.hash.slice(1) || "/",
  state: State | null = null,
  meta: Row | null = null,
  today = "",
  selectedDay = "",
  mode = "",
  query = "",
  filter = "todas",
  loading = true,
  fatal = "",
  token = "",
  lastSync = "",
  slotGeneration = 0;
try {
  token = sessionStorage.getItem("nexo-token") || "";
} catch {}
const app = $("#app");
function customer(id: number) {
  return (
    state?.customers.find((x) => x.id === id) || {
      name: "Cliente no disponible",
      phone: "",
      email: "",
    }
  );
}
function vehicle(id: number) {
  return (
    state?.vehicles.find((x) => x.id === id) || {
      make: "",
      model: "Vehículo no disponible",
      plate: "—",
    }
  );
}
function tech(id: number) {
  return (
    state?.technicians.find((x) => x.id === id) || {
      name: "Sin asignar",
      color: "blue",
    }
  );
}
async function request(path: string, options: RequestInit = {}) {
  const r = await fetch(path, {
    ...options,
    headers: {
      ...(options.body ? { "Content-Type": "application/json" } : {}),
      ...(path.startsWith("/api/admin")
        ? { Authorization: `Bearer ${token}` }
        : {}),
      ...options.headers,
    },
    signal: AbortSignal.timeout(10000),
  });
  let body: any;
  try {
    body = await r.json();
  } catch {
    throw Error(`Respuesta no válida (${r.status})`);
  }
  if (!r.ok) {
    if (r.status === 401) {
      token = "";
      try {
        sessionStorage.removeItem("nexo-token");
      } catch {}
    }
    throw Error(body.detail || `Error ${r.status}`);
  }
  return body;
}
async function refresh() {
  loading = true;
  fatal = "";
  render();
  try {
    state = await request("/api/admin/state");
    if (meta && state) {
      meta = {
        ...meta,
        settings: state.settings,
        services: state.services.filter((item) => item.active),
      };
    }

    lastSync = new Date().toLocaleTimeString("es-ES", {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch (e) {
    fatal = e instanceof Error ? e.message : "No se ha podido conectar";
  }
  loading = false;
  render();
}
async function action(input: Row) {
  await request("/api/admin/actions", {
    method: "POST",
    body: JSON.stringify(input),
  });
  await refresh();
}
function toast(message: string) {
  let el = $("#toast");
  el.textContent = message;
  el.classList.add("visible");
  setTimeout(() => el.classList.remove("visible"), 3500);
}
function errorPage() {
  return `<div class="empty-state">${icon("alert-circle")}<h2>No hemos podido cargar el taller</h2><p>${esc(fatal)}</p><button class="button primary" id="retry">Volver a intentar ${icon("refresh-cw")}</button></div>`;
}
function topTitle() {
  return (
    nav.find((x) => x[0] === route)?.[1] ||
    (route === "/ajustes" ? "Configuración" : "Página no encontrada")
  );
}
function render() {
  slotGeneration++;
  document.body.classList.remove("modal-open");
  document.title = `${route === "/reservar" ? "Reserva tu cita" : topTitle()} · Nexo Taller`;
  if (route === "/reservar") {
    renderBooking();
    return;
  }
  app.innerHTML = `<a class="skip" href="#main" id="skip-main">Saltar al contenido</a><aside id="sidebar" class="sidebar"><a class="brand" href="#/"><span class="brand-mark">N</span><span>nexo<span class="brand-point">.</span><small>WORKSHOP MANAGER</small></span></a><div class="workspace-switch">${icon("wrench")}<span><strong>${esc(state?.settings.name || "Nexo Taller")}</strong><small>Espacio de trabajo</small></span>${icon("chevron-down")}</div><span class="nav-label">GESTIÓN DEL TALLER</span><nav>${nav.map(([path, title, ic]) => `<a href="#${path}" class="nav-item ${route === path ? "active" : ""}" ${route === path ? 'aria-current="page"' : ""}>${icon(ic)}<span>${title}</span>${path === "/citas" && state ? `<small>${state.appointments.filter((a) => a.date === today && a.status === "confirmada").length}</small>` : ""}</a>`).join("")}</nav><div class="sidebar-bottom"><a class="portal-card" href="#/reservar"><span class="portal-symbol">${icon("calendar-days")}</span><strong>Tu taller, también online.</strong><p>Deja que tus clientes reserven<br>su próxima cita en un clic.</p><span>Ver portal de clientes ${icon("arrow-up-right")}</span></a><a class="nav-item ${route === "/ajustes" ? "active" : ""}" href="#/ajustes">${icon("settings")}<span>Configuración</span></a><div class="profile">${avatar("Administración", "dark")}<span><strong>Administración</strong><small>Gestión del taller</small></span><button class="icon-button" id="logout" aria-label="Cerrar sesión">${icon("log-out")}</button></div></div></aside><div class="workspace"><header class="topbar"><div class="breadcrumb"><button class="icon-button mobile-menu" aria-controls="sidebar" aria-expanded="false" aria-label="Abrir navegación">${icon("menu")}</button><span>Mi taller</span>${icon("chevron-right")}<strong>${topTitle()}</strong></div><div class="header-actions"><span class="connection" data-mode="${mode === "demo" ? "Demo" : mode === "rust" ? "Linda / Rust" : "Sin conexión"}"><b></b>${mode === "demo" ? "Demo · datos ficticios" : mode === "rust" ? "Linda · Rust" : "Sin conexión"}</span><a class="public-link" href="#/reservar">Portal de clientes ${icon("arrow-up-right")}</a><button class="icon-button" id="refresh" aria-label="Actualizar datos">${icon("refresh-cw")}</button>${avatar("Administración", "dark")}</div></header><main id="main" tabindex="-1">${fatal && !mode ? errorPage() : !token ? login() : loading && !state ? '<div class="loading"><span class="spinner"></span>Preparando tu taller…</div>' : fatal ? errorPage() : state ? content() : ""}</main><footer><span><b class="footer-n">n.</b> Todo tu taller. Un mismo lugar.</span><span>${mode === "demo" ? "Vista previa Node · no ejecuta Rust" : mode === "rust" ? "Persistencia SQLite · Backend Linda" : "Servidor sin identificar"}<b class="footer-dot"></b> ${esc(lastSync ? "Última lectura " + lastSync : "")}</span></footer></div><div id="toast" role="status"></div><div id="modal-root"></div>`;
  bind();
  createIcons({ icons });
  syncMenu();
}
function login() {
  return `<section class="login"><span class="large-symbol">${icon("shield-check")}</span><span class="eyebrow">TU TALLER, PROTEGIDO</span><h1>Bienvenido a Nexo.</h1><p>Introduce la clave de administración configurada en tu servidor. Los clientes pueden reservar sin acceder al panel.</p><form id="login-form"><label for="secret">Clave de administración</label><input type="password" id="secret" required autocomplete="current-password"><p class="form-error" id="login-error" role="alert"></p><button class="button primary">Entrar al taller ${icon("arrow-right")}</button></form><a class="text-link" href="#/reservar">Quiero reservar una cita ${icon("arrow-up-right")}</a></section>`;
}
function pageHeading(kicker: string, title: string, sub: string, button = "") {
  return `<section class="page-heading"><div><span class="eyebrow">${kicker}</span><h1>${title}</h1><p>${sub}</p></div>${button}</section>`;
}
const newButton = (text: string, kind: string) =>
  `<button class="button primary" data-new="${kind}">${icon("plus")}${text}</button>`;
function content() {
  switch (route) {
    case "/":
      return dashboard();
    case "/citas":
      return appointments();
    case "/ordenes":
      return orders();
    case "/clientes":
      return customers();
    case "/vehiculos":
      return vehicles();
    case "/inventario":
      return inventory();
    case "/servicios":
      return servicesPage();
    case "/equipo":
      return teamPage();
    case "/facturacion":
      return invoices();
    case "/informes":
      return reports();
    case "/ajustes":
      return settings();
    default:
      return '<div class="empty-state"><h1>Esta página no está en el taller.</h1><a class="button primary" href="#/">Volver al inicio</a></div>';
  }
}
function stats() {
  const s = state!;
  const ap = s.appointments.filter(
      (a) => a.date === today && a.status !== "cancelada",
    ).length,
    active = s.orders.filter((o) => o.status !== "entregado").length,
    revenue = s.invoices
      .filter(
        (i) =>
          i.paid && (i.paid_date || i.date).slice(0, 7) === today.slice(0, 7),
      )
      .reduce((n, i) => n + i.total_cents, 0),
    low = s.inventory.filter((i) => i.quantity < i.min_stock).length;
  return `<div class="stats-grid">${[
    [
      String(ap),
      "Citas de hoy",
      "calendar-days",
      "orange",
      `${s.appointments.filter((a) => a.date === today && a.source === "online").length} reservas online`,
    ],
    [
      String(active),
      "Órdenes activas",
      "wrench",
      "blue",
      `${s.orders.filter((o) => o.status === "listo").length} listas para entregar`,
    ],
    [
      money(revenue),
      "Ingresos del mes",
      "wallet",
      "green",
      "Cobros registrados · IVA incluido",
    ],
    [
      String(low),
      "Alertas de inventario",
      "package",
      "purple",
      "Referencias por debajo del mínimo",
    ],
  ]
    .map(
      ([v, l, ic, c, foot]) =>
        `<div class="stat-card"><div><span>${l}</span><span class="stat-icon ${c}">${icon(ic)}</span></div><strong>${v}</strong><small>${icon(c === "purple" ? "alert-circle" : "arrow-up-right")}${foot}</small></div>`,
    )
    .join("")}</div>`;
}
function dashboard() {
  const s = state!,
    dayAppointments = s.appointments
      .filter((a) => a.date === today && a.status !== "cancelada")
      .sort((a, b) => a.time.localeCompare(b.time));
  return `${pageHeading("TU TALLER, AL DÍA", 'Todo listo para un gran día<span class="orange-dot">.</span>', "Una visión clara de lo que pasa. Más tiempo para lo que importa.", `<div class="heading-actions"><span class="date-pill">${icon("calendar-days")}${dayLabel(today, { day: "numeric", month: "short", year: "numeric" })}</span>${newButton("Nueva cita", "appointment")}</div>`)}${stats()}<div class="overview-columns"><section class="panel revenue-panel"><div class="panel-head"><div><h2>El pulso de tu taller</h2><p>Cobros registrados durante los últimos 7 días</p></div><a class="text-link" href="#/informes">Ver informe ${icon("arrow-up-right")}</a></div>${chart()}<div class="chart-footer"><span><b></b>Importe cobrado, IVA incluido</span><span>Sin previsiones ni importes pendientes</span></div></section><section class="panel day-panel"><div class="panel-head"><div><h2>La agenda de hoy <small>${dayAppointments.length}</small></h2><p>${dayLabel(today)}</p></div><a class="icon-button" href="#/citas" aria-label="Ver toda la agenda">${icon("arrow-up-right")}</a></div><div class="day-list">${
    dayAppointments
      .slice(0, 4)
      .map((a) => agendaRow(a))
      .join("") ||
    empty("No hay citas para hoy. Todo preparado para las próximas.")
  }</div><a class="agenda-link" href="#/citas">Ver toda la agenda ${icon("arrow-right")}</a></section></div><section class="panel orders-panel"><div class="panel-head"><div><h2>Cada vehículo, en su punto</h2><p>Las últimas órdenes de trabajo de tu taller</p></div><a href="#/ordenes" class="text-link">Ver todas las órdenes ${icon("arrow-right")}</a></div>${orderTable(s.orders.filter((o) => o.status !== "entregado").slice(0, 5))}</section><div class="bottom-grid"><section class="panel team-panel"><div class="panel-head"><div><h2>Un equipo. Todo en marcha.</h2><p>Carga actual por técnico</p></div><span class="tiny-label">${s.technicians.filter((t) => t.active).length} TÉCNICOS</span></div><div class="team-grid">${s.technicians
    .filter((t) => t.active)
    .map((t) => {
      const count = s.orders.filter(
        (o) => o.technician_id === t.id && o.status === "en_curso",
      ).length;
      return `<div class="team-item">${avatar(t.name, t.color)}<strong>${esc(t.name)}</strong><small>${esc(t.role)}</small><span>${count} trabajo${count === 1 ? "" : "s"} en curso</span></div>`;
    })
    .join(
      "",
    )}</div></section><section class="booking-banner"><span class="banner-circle">${icon("calendar-days")}</span><div><span class="eyebrow">MENOS LLAMADAS. MÁS FACILIDADES.</span><h2>La próxima cita<br>empieza con un clic.</h2><p>Comparte tu portal y recibe reservas online.</p><a class="button white" href="#/reservar">Abrir portal de clientes ${icon("arrow-up-right")}</a></div><span class="banner-decoration">↗</span></section></div>`;
}
function chart() {
  const days = Array.from({ length: 7 }, (_, i) => shiftDay(today, i - 6));
  const sums = days.map((d) =>
    state!.invoices
      .filter((x) => (x.paid_date || x.date) === d && x.paid)
      .reduce((n, x) => n + x.total_cents, 0),
  );
  const max = Math.max(...sums, 100);
  return `<div class="chart-total"><strong>${money(sums.reduce((a, b) => a + b, 0))}</strong><span>total cobrado esta semana</span></div><div class="chart"><div class="chart-lines"><span>${money(max)}</span><span>${money(Math.round(max / 2))}</span><span>0 €</span></div><div class="chart-bars">${days.map((d, i) => `<div class="bar-column"><span class="bar-value">${money(sums[i])}</span><div class="bar ${d === today ? "current" : ""}" style="height:${Math.max(2, Math.round((sums[i] / max) * 125))}px" title="${dayLabel(d)}: ${money(sums[i])}"></div><span class="bar-label">${dayLabel(d, { weekday: "short" })}</span></div>`).join("")}</div></div>`;
}
function agendaRow(a: Row) {
  const car = vehicle(a.vehicle_id),
    c = customer(a.customer_id);
  return `<div class="agenda-row"><div class="agenda-time">${a.time}<small>${a.duration} min</small></div><span class="agenda-line ${a.status}"></span><div><strong>${esc(c.name)}</strong><small>${esc(car.make + " " + car.model)} <b>·</b> ${esc(car.plate)}</small><span>${esc(a.service_name)}</span></div><span class="agenda-dot ${a.status}" title="${esc(label[a.status])}"></span></div>`;
}
function empty(text = "No hay resultados para este filtro.") {
  return `<div class="empty-list">${icon("search")}<p>${text}</p></div>`;
}
function searchBar(placeholder: string, extra = "") {
  return `<div class="table-toolbar"><label class="search-field">${icon("search")}<input id="list-search" type="search" value="${esc(query)}" placeholder="${placeholder}" aria-label="Buscar registros"></label>${extra}</div>`;
}
function matches(...v: unknown[]) {
  return v
    .join(" ")
    .toLocaleLowerCase("es")
    .includes(query.toLocaleLowerCase("es"));
}
function table(headers: string[], body: string) {
  return `<div class="table-scroll"><table><thead><tr>${headers.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${body}</tbody></table></div>`;
}
function orderTable(items: Row[]) {
  return (
    table(
      [
        "ORDEN / VEHÍCULO",
        "CLIENTE",
        "TRABAJO",
        "TÉCNICO",
        "ESTADO",
        "IMPORTE",
        "",
      ],
      items
        .map((o) => {
          const car = vehicle(o.vehicle_id),
            c = customer(car.customer_id),
            t = tech(o.technician_id),
            next: Record<string, string> = {
              pendiente: "en_curso",
              en_curso: "listo",
              listo: "entregado",
            };
          return `<tr><td><a class="order-id" href="#/ordenes">OT-${String(o.id).padStart(4, "0")}</a><strong class="table-strong">${esc(car.make + " " + car.model)}</strong><span class="plate">${esc(car.plate)}</span></td><td><div class="person-cell">${avatar(c.name)}<span>${esc(c.name)}</span></div></td><td class="job-title">${esc(o.title)}</td><td><span class="tech-cell">${avatar(t.name, t.color)}${esc(t.name.split(" ")[0])}</span></td><td>${badge(o.status)}</td><td class="amount">${money(o.estimate_cents)}<small>sin IVA</small></td><td>${["pendiente", "en_curso"].includes(o.status) ? `<button class="small-button" data-edit="order" data-id="${o.id}" aria-label="Editar orden ${o.id}">Editar</button>` : ""} ${next[o.status] ? `<button class="icon-button" data-action='${esc(JSON.stringify({ kind: "set_order_status", id: o.id, status: next[o.status] }))}' aria-label="Avanzar orden ${o.id} a ${label[next[o.status]]}" title="${label[next[o.status]]}">${icon("arrow-right")}</button>` : icon("check-check")}</td></tr>`;
        })
        .join(""),
    ) + (items.length ? "" : empty())
  );
}
function orders() {
  const counts = state!.orders;
  return `${pageHeading("DEL DIAGNÓSTICO A LA ENTREGA", "Cada trabajo, bajo control.", "Sigue el estado del vehículo y asigna el trabajo a tu equipo.", newButton("Nueva orden", "order"))}<div class="filter-tabs">${["todas", "pendiente", "en_curso", "listo", "entregado"].map((f) => `<button data-filter="${f}" class="${filter === f ? "active" : ""}">${f === "todas" ? "Todas las órdenes" : label[f]}<span>${f === "todas" ? counts.length : counts.filter((x) => x.status === f).length}</span></button>`).join("")}</div><section class="panel">${searchBar("Buscar orden, matrícula o cliente…")} ${orderTable(counts.filter((o) => (filter === "todas" || o.status === filter) && matches(o.id, o.title, vehicle(o.vehicle_id).plate, customer(vehicle(o.vehicle_id).customer_id).name)))}</section>`;
}
function appointments() {
  const items = state!.appointments
    .filter(
      (a) =>
        a.date === selectedDay &&
        matches(
          customer(a.customer_id).name,
          vehicle(a.vehicle_id).plate,
          a.service_name,
        ),
    )
    .sort((a, b) => a.time.localeCompare(b.time));
  return `${pageHeading("EL DÍA EMPIEZA CON UNA BUENA AGENDA", "Cada cita cuenta.", "Dos puestos de recepción · de lunes a viernes, de 09:00 a 18:00.", newButton("Nueva cita", "appointment"))}<section class="panel">${searchBar("Buscar cliente, matrícula o servicio…", `<div class="date-controls"><button class="icon-button" data-day="-1" aria-label="Día anterior">${icon("chevron-left")}</button><input type="date" id="agenda-date" aria-label="Fecha de la agenda" value="${selectedDay}"><button class="icon-button" data-day="1" aria-label="Día siguiente">${icon("chevron-right")}</button></div>`)}${table(
    ["HORA", "CLIENTE / VEHÍCULO", "SERVICIO", "ORIGEN", "ESTADO", "ACCIONES"],
    items
      .map((a) => {
        const c = customer(a.customer_id),
          car = vehicle(a.vehicle_id);
        return `<tr><td><strong class="time">${a.time}</strong><small>${a.duration} min</small></td><td><div class="person-cell">${avatar(c.name)}<span><strong>${esc(c.name)}</strong><small>${esc(car.make + " " + car.model)} · ${esc(car.plate)}</small></span></div></td><td>${esc(a.service_name)}<small>${money(a.quoted_price_cents)} orientativo · IVA incl.</small></td><td><span class="source ${a.source}">${a.source === "online" ? "↗ Online" : "En taller"}</span></td><td>${badge(a.status)}</td><td><div class="row-actions">${a.status === "confirmada" ? `<button class="small-button" data-action='${esc(JSON.stringify({ kind: "set_appointment_status", id: a.id, status: "en_taller" }))}'>Recibir</button><button class="icon-button" data-action='${esc(JSON.stringify({ kind: "set_appointment_status", id: a.id, status: "cancelada" }))}' aria-label="Cancelar cita ${a.id}">${icon("x")}</button>` : a.status === "en_taller" ? `<button class="small-button" data-action='${esc(JSON.stringify({ kind: "set_appointment_status", id: a.id, status: "completada" }))}'>Completar</button>` : "—"}</div></td></tr>`;
      })
      .join(""),
  )}${items.length ? "" : empty("No hay citas para este día o búsqueda.")}</section>`;
}
function customers() {
  const items = state!.customers.filter((c) =>
    matches(c.name, c.phone, c.email),
  );
  return `${pageHeading("PERSONAS, NO SOLO MATRÍCULAS", "Clientes que vuelven.", "La información de tus clientes, siempre a mano.", newButton("Nuevo cliente", "customer"))}<section class="panel">${searchBar("Buscar por nombre, teléfono o email…", `<span class="result-count">${items.length} clientes</span>`)}${table(["CLIENTE", "CONTACTO", "VEHÍCULOS", "ACCIONES"], items.map((c) => `<tr><td><div class="person-cell">${avatar(c.name)}<strong>${esc(c.name)}</strong></div></td><td>${esc(c.phone)}<small>${esc(c.email)}</small></td><td>${state!.vehicles.filter((v) => v.customer_id === c.id).length} vehículos</td><td><button class="small-button" data-edit="customer" data-id="${c.id}">Editar</button> <button class="text-link" data-customer="${c.id}">Ver ficha ${icon("arrow-up-right")}</button></td></tr>`).join(""))}${items.length ? "" : empty()}</section>`;
}
function vehicles() {
  const items = state!.vehicles.filter((v) =>
    matches(v.make, v.model, v.plate, customer(v.customer_id).name),
  );
  return `${pageHeading("SU HISTORIA, EN UN SOLO LUGAR", "Conoce cada vehículo.", "Ficha del vehículo, kilometraje e historial de intervenciones.", newButton("Nuevo vehículo", "vehicle"))}<section class="panel">${searchBar("Buscar matrícula, marca o propietario…", `<span class="result-count">${items.length} vehículos</span>`)}${table(["VEHÍCULO", "MATRÍCULA", "PROPIETARIO", "AÑO / KILÓMETROS", ""], items.map((v) => `<tr><td><div class="person-cell"><span class="car-symbol">${icon("car")}</span><strong>${esc(v.make + " " + v.model)}</strong></div></td><td><span class="plate">${esc(v.plate)}</span></td><td>${esc(customer(v.customer_id).name)}</td><td>${v.year || "Sin indicar"}<small>${v.mileage.toLocaleString("es-ES")} km</small></td><td><button class="small-button" data-edit="vehicle" data-id="${v.id}">Editar</button> <button class="text-link" data-vehicle="${v.id}">Ver historial ${icon("arrow-up-right")}</button></td></tr>`).join(""))}${items.length ? "" : empty()}</section>`;
}
function inventory() {
  const items = state!.inventory.filter((i) => matches(i.name, i.sku));
  return `${pageHeading("CADA PIEZA EN SU SITIO", "Que nada te frene.", "Control de existencias y alertas de reposición. Los ajustes de stock son manuales.", newButton("Añadir referencia", "inventory"))}<section class="panel">${searchBar("Buscar recambio o referencia…")}${table(["REFERENCIA", "PRODUCTO", "EXISTENCIAS", "MÍNIMO", "PRECIO UNITARIO", "AJUSTAR"], items.map((i) => `<tr><td class="mono">${esc(i.sku)}</td><td><strong>${esc(i.name)}</strong></td><td><span class="stock ${i.quantity < i.min_stock ? "low" : ""}">${i.quantity} unidades ${i.quantity < i.min_stock ? icon("alert-circle") : ""}</span></td><td>${i.min_stock}</td><td>${money(i.price_cents)}</td><td><div class="stock-controls"><button class="small-button" data-edit="inventory" data-id="${i.id}" aria-label="Editar referencia ${esc(i.sku)}">Editar</button><button class="small-button" data-action='${esc(JSON.stringify({ kind: "adjust_stock", id: i.id, delta: -1 }))}' aria-label="Restar una unidad a ${esc(i.name)}">−</button><button class="small-button" data-action='${esc(JSON.stringify({ kind: "adjust_stock", id: i.id, delta: 1 }))}' aria-label="Añadir una unidad a ${esc(i.name)}">+</button></div></td></tr>`).join(""))}</section>`;
}
function invoices() {
  return `${pageHeading("NÚMEROS CLAROS, SIN COMPLICACIONES", "Del trabajo al cobro.", "Documentos de cobro de ejemplo. No son facturas fiscales ni realizan cargos bancarios.")}<div class="invoice-summary"><div><span>Pendiente de cobro</span><strong>${money(state!.invoices.filter((i) => !i.paid).reduce((n, i) => n + i.total_cents, 0))}</strong></div><div><span>Cobros registrados</span><strong>${money(state!.invoices.filter((i) => i.paid).reduce((n, i) => n + i.total_cents, 0))}</strong></div></div><section class="panel"><div class="panel-head"><div><h2>Documentos emitidos</h2><p>Importes en euros · IVA del 21 %</p></div><button class="button secondary" data-new="invoice">${icon("plus")}Emitir documento</button></div>${table(
    ["DOCUMENTO", "CLIENTE", "FECHA", "TOTAL", "ESTADO", "ACCIONES"],
    state!.invoices
      .filter((i) => matches(i.number, customer(i.customer_id).name))
      .map(
        (i) =>
          `<tr><td class="mono">${esc(i.number)}</td><td>${esc(customer(i.customer_id).name)}</td><td>${dayLabel(i.date, { day: "numeric", month: "short" })}</td><td class="amount">${money(i.total_cents)}</td><td>${badge(i.paid ? "completada" : "pendiente")}</td><td><div class="row-actions"><button class="icon-button" data-invoice="${i.id}" aria-label="Ver documento ${esc(i.number)}">${icon("receipt")}</button>${!i.paid ? `<button class="small-button" data-action='${esc(JSON.stringify({ kind: "pay_invoice", id: i.id }))}'>Registrar cobro</button>` : ""}</div></td></tr>`,
      )
      .join(""),
  )}</section>`;
}
function reports() {
  return `${pageHeading("UNA VISIÓN PARA TOMAR DECISIONES", "Conoce el ritmo del taller.", "Resumen calculado a partir de las órdenes, los documentos y las citas registradas.")} ${stats()}<section class="panel revenue-panel"><div class="panel-head"><div><h2>Ingresos de los últimos 7 días</h2><p>Solo documentos con cobro registrado</p></div></div>${chart()}</section><div class="bottom-grid"><section class="panel"><div class="panel-head"><h2>Distribución de las órdenes</h2></div><div class="report-list">${["pendiente", "en_curso", "listo", "entregado"].map((st) => `<div>${badge(st)}<strong>${state!.orders.filter((o) => o.status === st).length}</strong></div>`).join("")}</div></section><section class="panel"><div class="panel-head"><h2>Reservas por canal</h2></div><div class="report-list"><div><span>Portal de clientes</span><strong>${state!.appointments.filter((a) => a.source === "online").length}</strong></div><div><span>Recepción del taller</span><strong>${state!.appointments.filter((a) => a.source === "admin").length}</strong></div><div><span>Canceladas</span><strong>${state!.appointments.filter((a) => a.status === "cancelada").length}</strong></div></div></section></div>`;
}
function activeBadge(active: boolean) {
  return `<span class="badge ${active ? "completada" : "cancelada"}"><b></b>${active ? "Activo" : "Inactivo"}</span>`;
}
function catalogueFilters(items: Row[]) {
  return `<div class="filter-tabs">${["todas", "activo", "inactivo"].map((value) => `<button data-filter="${value}" class="${filter === value ? "active" : ""}">${value === "todas" ? "Todos" : value === "activo" ? "Activos" : "Inactivos"}<span>${value === "todas" ? items.length : items.filter((item) => item.active === (value === "activo")).length}</span></button>`).join("")}</div>`;
}
function servicesPage() {
  const items = state!.services.filter(
    (item) =>
      matches(item.name, item.description) &&
      (filter === "todas" || item.active === (filter === "activo")),
  );
  return `${pageHeading("LO QUE TU TALLER SABE HACER", "Servicios que dan confianza.", "Define duración, precio orientativo y disponibilidad para nuevas reservas. Las citas existentes conservan sus condiciones.", newButton("Añadir servicio", "service"))}${catalogueFilters(state!.services)}<section class="panel">${searchBar("Buscar servicio o descripción…", `<span class="result-count">${items.length} servicios</span>`)}${table(["SERVICIO", "DURACIÓN", "PRECIO ORIENTATIVO", "DISPONIBILIDAD", "ACCIONES"], items.map((item) => `<tr><td><div class="person-cell"><span class="car-symbol">${icon(item.icon)}</span><span><strong>${esc(item.name)}</strong><small>${esc(item.description)}</small></span></div></td><td>${item.duration} min</td><td class="amount">${money(item.price_cents)}<small>IVA incluido</small></td><td>${activeBadge(item.active)}</td><td><button class="small-button" data-edit="service" data-id="${item.id}">Editar servicio</button></td></tr>`).join(""))}${items.length ? "" : empty("No hay servicios para este filtro. Puedes añadir uno nuevo.")}</section>`;
}
function teamPage() {
  const items = state!.technicians.filter(
    (item) =>
      matches(item.name, item.role) &&
      (filter === "todas" || item.active === (filter === "activo")),
  );
  return `${pageHeading("PERSONAS QUE LO HACEN POSIBLE", "Un equipo bien organizado.", "Gestiona técnicos y especialidades. No son cuentas de acceso ni roles de administración.", newButton("Añadir técnico", "technician"))}${catalogueFilters(state!.technicians)}<section class="panel">${searchBar("Buscar técnico o especialidad…", `<span class="result-count">${items.length} técnicos</span>`)}${table(["TÉCNICO", "ESPECIALIDAD", "ÓRDENES ABIERTAS", "ESTADO", "ACCIONES"], items.map((item) => `<tr><td><div class="person-cell">${avatar(item.name, item.color)}<strong>${esc(item.name)}</strong></div></td><td>${esc(item.role)}</td><td>${state!.orders.filter((order) => order.technician_id === item.id && ["pendiente", "en_curso"].includes(order.status)).length} órdenes</td><td>${activeBadge(item.active)}</td><td><button class="small-button" data-edit="technician" data-id="${item.id}">Editar técnico</button></td></tr>`).join(""))}${items.length ? "" : empty("No hay técnicos para este filtro. Puedes añadir uno nuevo.")}</section><div class="notice">${icon("shield-check")}<div><strong>El historial se conserva.</strong><p>Reasigna o termina las órdenes pendientes y en curso antes de desactivar un técnico. Los inactivos no se pueden asignar a nuevos trabajos.</p></div></div>`;
}

function settings() {
  const st = state!.settings;
  return `${pageHeading("DALE TU PROPIO NOMBRE", "El centro de tu taller.", "Estos datos se muestran en el portal de clientes y los documentos de cobro.")}<section class="panel settings-panel"><h2>Información del taller</h2><form id="settings-form" class="form-grid">${input("name", "Nombre del taller", "text", st.name)}${input("phone", "Teléfono", "tel", st.phone)}${input("email", "Correo electrónico", "email", st.email)}${input("address", "Dirección", "text", st.address)}<p class="form-error full" id="settings-error" role="alert"></p><button class="button primary" type="submit">Guardar cambios ${icon("check")}</button></form></section><div class="notice">${icon("shield-check")}<div><strong>Un acceso de administración, una instancia de taller.</strong><p>La clave se configura en el servidor. Esta versión no incluye roles, pagos online, envíos de SMS ni facturación electrónica. No uses datos reales en la demostración.</p></div></div>`;
}
function input(
  name: string,
  title: string,
  type = "text",
  value = "",
  required = true,
) {
  return `<label>${title}<input name="${name}" type="${type}" ${required ? "required" : ""} value="${esc(value)}" ${type === "number" ? 'min="0" step="1"' : ""}></label>`;
}
function select(
  name: string,
  title: string,
  options: Row[],
  display: (v: Row) => string,
) {
  return `<label>${title}<select name="${name}" aria-label="${esc(title)}" required><option value="">Seleccionar…</option>${options.map((o) => `<option value="${o.id}">${esc(display(o))}</option>`).join("")}</select></label>`;
}
let priorFocus: HTMLElement | null = null;
function modal(title: string, body: string) {
  priorFocus = document.activeElement as HTMLElement;
  $("#modal-root").innerHTML =
    `<div class="modal-overlay"><section class="modal" role="dialog" aria-modal="true" aria-labelledby="modal-title"><div class="modal-header"><span class="eyebrow">NEXO · TU TALLER CONECTADO</span><button class="icon-button" data-close aria-label="Cerrar ventana">${icon("x")}</button></div><h2 id="modal-title">${title}</h2>${body}</section></div>`;
  document.body.classList.add("modal-open");
  $("[data-close]").addEventListener("click", closeModal);
  $(".modal-overlay").addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeModal();
  });
  createIcons({ icons });
  $(".modal").querySelector<HTMLElement>("input,select,button")?.focus();
}
function closeModal() {
  $("#modal-root").innerHTML = "";
  document.body.classList.remove("modal-open");
  if (priorFocus?.isConnected) priorFocus.focus();
}
function newRecord(kind: string, id?: number) {
  const s = state!;
  const collections: Record<string, Row[]> = {
    customer: s.customers,
    vehicle: s.vehicles,
    order: s.orders,
    inventory: s.inventory,
    service: s.services,
    technician: s.technicians,
  };
  const record = id ? collections[kind]?.find((row) => row.id === id) : null;
  let title = "",
    fields = "",
    actionKind = "";
  switch (kind) {
    case "customer":
      title = "Un nuevo cliente. Una nueva relación.";
      actionKind = "create_customer";
      fields =
        input("name", "Nombre y apellidos") +
        input("phone", "Teléfono", "tel") +
        input("email", "Correo electrónico", "email") +
        input("notes", "Notas", "text", "", false);
      break;
    case "vehicle":
      title = "Añadir vehículo";
      actionKind = "create_vehicle";
      fields =
        select("customer_id", "Propietario", s.customers, (c) => c.name) +
        input("plate", "Matrícula") +
        input("make", "Marca") +
        input("model", "Modelo") +
        input("year", "Año", "number", "2020") +
        input("mileage", "Kilometraje", "number", "0");
      break;
    case "order":
      title = "Una nueva orden de trabajo";
      actionKind = "create_order";
      fields =
        select(
          "vehicle_id",
          "Vehículo",
          s.vehicles,
          (v) => `${v.plate} · ${v.make} ${v.model}`,
        ) +
        select(
          "technician_id",
          "Técnico responsable",
          s.technicians.filter((technician) => technician.active),
          (t) => t.name,
        ) +
        input("title", "Trabajo a realizar") +
        input("estimate", "Presupuesto sin IVA (€)", "number", "0") +
        input("notes", "Notas", "text", "", false);
      break;
    case "inventory":
      title = "Todo empieza por una pieza";
      actionKind = "save_inventory";
      fields =
        input("name", "Nombre del producto") +
        input("sku", "Referencia / SKU") +
        input("quantity", "Existencias", "number", "0") +
        input("min_stock", "Stock mínimo", "number", "0") +
        input("price", "Precio unitario (€)", "number", "0");
      break;
    case "service":
      title = "Un nuevo servicio para tus clientes";
      actionKind = "save_service";
      fields =
        input("name", "Nombre del servicio") +
        input("description", "Descripción") +
        select(
          "duration",
          "Duración",
          [30, 60, 90].map((id) => ({ id })),
          (item) => `${item.id} minutos`,
        ) +
        input("price", "Precio orientativo con IVA (€)", "number", "0") +
        select(
          "icon",
          "Icono",
          [
            { id: "wrench", name: "Mantenimiento" },
            { id: "circle-dot", name: "Neumáticos" },
            { id: "scan-line", name: "Diagnosis" },
            { id: "shield-check", name: "Seguridad" },
          ],
          (item) => item.name,
        ) +
        '<label class="checkbox-field full"><input type="checkbox" name="active" checked><span>Disponible para nuevas reservas</span></label>' +
        '<p class="form-note full">Los cambios no modifican el nombre, duración ni precio orientativo guardados en citas existentes. Desactivar no cancela reservas.</p>';
      break;
    case "technician":
      title = "Un nuevo integrante del equipo";
      actionKind = "save_technician";
      fields =
        input("name", "Nombre y apellidos") +
        input("role", "Especialidad") +
        select(
          "color",
          "Color",
          [
            { id: "orange", name: "Naranja" },
            { id: "purple", name: "Violeta" },
            { id: "blue", name: "Azul" },
            { id: "green", name: "Verde" },
          ],
          (item) => item.name,
        ) +
        '<label class="checkbox-field full"><input type="checkbox" name="active" checked><span>Activo para nuevas órdenes</span></label>' +
        '<p class="form-note full">Antes de desactivar, reasigna o termina las órdenes pendientes y en curso. Esta ficha no crea una cuenta de acceso.</p>';
      break;
    case "invoice": {
      title = "Emitir documento de cobro";
      actionKind = "create_invoice";
      const orders = s.orders.filter(
        (o) =>
          ["listo", "entregado"].includes(o.status) &&
          !s.invoices.some((i) => i.order_id === o.id),
      );
      fields =
        select(
          "order_id",
          "Orden lista o entregada",
          orders,
          (o) =>
            `OT-${o.id} · ${vehicle(o.vehicle_id).plate} · ${money(o.estimate_cents)} sin IVA`,
        ) +
        `<p class="form-note full">Se calculará el 21 % de IVA. Es un documento de ejemplo, sin validez fiscal.</p>`;
      break;
    }
    case "appointment":
      title = "Vamos a encontrar su hueco";
      actionKind = "create_appointment";
      fields =
        select("customer_id", "Cliente", s.customers, (c) => c.name) +
        select("vehicle_id", "Vehículo", [], (v) => v.plate) +
        select(
          "service_id",
          "Servicio",
          s.services.filter((service) => service.active),
          (x) => x.name,
        ) +
        input("date", "Fecha", "date", selectedDay || today) +
        `<label>Hora<select name="time" aria-label="Hora" required><option value="">Selecciona servicio y fecha</option></select></label>` +
        input("notes", "Observaciones", "text", "", false);
      break;
  }
  if (record) {
    title = (
      {
        customer: "Editar cliente",
        vehicle: "Editar vehículo",
        order: "Editar orden de trabajo",
        inventory: "Editar referencia",
        service: "Editar servicio",
        technician: "Editar técnico",
      } as Record<string, string>
    )[kind];
    actionKind = ["service", "technician"].includes(kind)
      ? "save_" + kind
      : "update_" + kind;
  }
  modal(
    title,
    `<form id="record-form" class="form-grid">${fields}<p id="record-error" class="form-error full" role="alert"></p><div class="form-actions full"><button type="button" class="button secondary" id="cancel-form">Cancelar</button><button class="button primary" type="submit">${kind === "appointment" ? "Confirmar cita" : "Guardar"} ${icon("check")}</button></div></form>`,
  );
  const form = $<HTMLFormElement>("#record-form");
  if (record) {
    for (const [key, value] of Object.entries(record)) {
      const field = form.elements.namedItem(key);
      if (field instanceof HTMLInputElement && field.type === "checkbox")
        field.checked = value === true;
      else if (
        field instanceof HTMLInputElement ||
        field instanceof HTMLSelectElement
      )
        field.value = String(value ?? "");
    }
    if (kind === "order")
      (form.elements.namedItem("estimate") as HTMLInputElement).value = String(
        record.estimate_cents / 100,
      );
    if (["inventory", "service"].includes(kind))
      (form.elements.namedItem("price") as HTMLInputElement).value = String(
        record.price_cents / 100,
      );
    if (kind === "vehicle")
      (form.elements.namedItem("customer_id") as HTMLSelectElement).disabled =
        true;
  }

  $("#cancel-form").addEventListener("click", closeModal);
  form
    .querySelectorAll<HTMLInputElement>(
      "input[name=estimate],input[name=price]",
    )
    .forEach((i) => (i.step = "0.01"));
  if (kind === "appointment") {
    const client = form.elements.namedItem("customer_id") as HTMLSelectElement,
      car = form.elements.namedItem("vehicle_id") as HTMLSelectElement;
    client.addEventListener("change", () => {
      car.innerHTML =
        '<option value="">Seleccionar…</option>' +
        s.vehicles
          .filter((v) => v.customer_id === Number(client.value))
          .map(
            (v) =>
              `<option value="${v.id}">${esc(v.plate + " · " + v.make + " " + v.model)}</option>`,
          )
          .join("");
    });
    ["service_id", "date"].forEach((n) =>
      form
        .querySelector(`[name=${n}]`)
        ?.addEventListener("change", () => void fillSlots(form)),
    );
  }
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const btn = form.querySelector<HTMLButtonElement>("[type=submit]")!,
      error = $("#record-error");
    btn.disabled = true;
    error.textContent = "";
    const values = Object.fromEntries(new FormData(form)) as Row;
    for (const key of [
      "customer_id",
      "vehicle_id",
      "technician_id",
      "service_id",
      "year",
      "mileage",
      "quantity",
      "min_stock",
      "order_id",
      "duration",
    ])
      if (key in values) values[key] = Number(values[key]);
    if (["service", "technician"].includes(kind))
      values.active = values.active === "on";
    if ("estimate" in values) {
      values.estimate_cents = Math.round(Number(values.estimate) * 100);
      delete values.estimate;
    }
    if ("price" in values) {
      values.price_cents = Math.round(Number(values.price) * 100);
      delete values.price;
    }
    try {
      await action({
        kind: actionKind,
        ...values,
        ...(record ? { id: record.id } : {}),
      });
      toast("Cambios guardados");
    } catch (err) {
      error.textContent =
        err instanceof Error ? err.message : "No se ha podido guardar";
      btn.disabled = false;
    }
  });
}
async function fillSlots(form: HTMLFormElement) {
  const generation = ++slotGeneration;
  const serviceId =
      (
        form.elements.namedItem("service_id") as
          HTMLSelectElement | HTMLInputElement | RadioNodeList | null
      )?.value || "",
    date = (form.elements.namedItem("date") as HTMLInputElement).value,
    time = form.elements.namedItem("time") as HTMLSelectElement;
  if (!serviceId || !date) {
    time.innerHTML =
      '<option value="">Selecciona un servicio y una fecha</option>';
    return;
  }
  time.innerHTML = '<option value="">Buscando huecos…</option>';
  try {
    const slots = await request(
      `/api/public/slots?date=${encodeURIComponent(date)}&service_id=${encodeURIComponent(serviceId)}`,
    );
    if (generation !== slotGeneration || !form.isConnected) return;
    time.innerHTML =
      '<option value="">' +
      (slots.length ? "Selecciona una hora" : "Sin disponibilidad") +
      "</option>" +
      slots.map((t: string) => `<option value="${t}">${t}</option>`).join("");
  } catch (e) {
    if (generation === slotGeneration && form.isConnected)
      time.innerHTML =
        '<option value="">No disponible. Cambia la fecha para reintentar.</option>';
  }
}
function detailCustomer(id: number) {
  const c = customer(id),
    cars = state!.vehicles.filter((v) => v.customer_id === id);
  modal(
    esc(c.name),
    `<div class="detail-contact"><span>${icon("phone")}${esc(c.phone)}</span><span>${icon("mail")}${esc(c.email)}</span></div><h3>Sus vehículos</h3>${cars.map((v) => `<div class="detail-item">${icon("car")}<strong>${esc(v.make + " " + v.model)}</strong><span class="plate">${esc(v.plate)}</span></div>`).join("") || "<p>Sin vehículos registrados.</p>"}<h3>Últimas citas</h3>${
      state!.appointments
        .filter((a) => a.customer_id === id)
        .slice(-5)
        .reverse()
        .map(
          (a) =>
            `<div class="detail-item"><span>${esc(a.date)} · ${esc(a.time)}</span>${badge(a.status)}</div>`,
        )
        .join("") || "<p>No hay citas registradas.</p>"
    }`,
  );
}
function detailVehicle(id: number) {
  const v = vehicle(id);
  modal(
    `${esc(v.make + " " + v.model)} <span class="plate">${esc(v.plate)}</span>`,
    `<p class="form-note">Propietario: ${esc(customer(v.customer_id).name)} · ${v.mileage.toLocaleString("es-ES")} km</p><h3>Historial de órdenes</h3>${
      state!.orders
        .filter((o) => o.vehicle_id === id)
        .map(
          (o) =>
            `<div class="detail-item"><div><strong>OT-${o.id} · ${esc(o.title)}</strong><small>${esc(o.date)} · ${money(o.estimate_cents)} sin IVA</small></div>${badge(o.status)}</div>`,
        )
        .join("") || "<p>No hay intervenciones registradas.</p>"
    }`,
  );
}
function showInvoice(id: number) {
  const i = state!.invoices.find((x) => x.id === id)!;
  modal(
    `Documento ${esc(i.number)}`,
    `<div class="invoice-document"><div class="invoice-brand"><strong>${esc(state!.settings.name)}</strong><span>${esc(state!.settings.address)}</span></div><p>Cliente: ${esc(customer(i.customer_id).name)}<br>Fecha: ${esc(i.date)} · Orden OT-${i.order_id}</p><div class="invoice-line"><span>Base imponible</span><strong>${money(i.subtotal_cents)}</strong></div><div class="invoice-line"><span>IVA (21 %)</span><strong>${money(i.tax_cents)}</strong></div><div class="invoice-line total"><span>Total</span><strong>${money(i.total_cents)}</strong></div><p class="form-note">Documento de ejemplo sin validez fiscal. ${i.paid ? "Cobro registrado manualmente." : "Pendiente de cobro."}</p></div><button class="button secondary" id="print-invoice">${icon("printer")}Imprimir / guardar PDF</button>`,
  );
  $("#print-invoice").addEventListener("click", () => window.print());
}
function bind() {
  document
    .querySelectorAll<HTMLButtonElement>("[data-edit]")
    .forEach((button) =>
      button.addEventListener("click", () =>
        newRecord(button.dataset.edit!, Number(button.dataset.id)),
      ),
    );
  document.querySelector("#skip-main")?.addEventListener("click", (e) => {
    e.preventDefault();
    $("#main").focus();
  });
  document.querySelector(".skip")?.addEventListener("click", (e) => {
    e.preventDefault();
    $("#main").focus();
  });
  document.querySelector(".mobile-menu")?.addEventListener("click", () => {
    document.body.classList.toggle("nav-open");
    syncMenu();
  });
  document.querySelectorAll('.sidebar a[href^="#/"]').forEach((link) =>
    link.addEventListener("click", () => {
      document.body.classList.remove("nav-open");
      syncMenu();
    }),
  );
  document
    .querySelector("#refresh")
    ?.addEventListener("click", () => void refresh());
  document
    .querySelector("#retry")
    ?.addEventListener("click", () => void init());
  document.querySelector("#logout")?.addEventListener("click", () => {
    token = "";
    state = null;
    try {
      sessionStorage.removeItem("nexo-token");
    } catch {}
    render();
  });
  document
    .querySelector<HTMLFormElement>("#login-form")
    ?.addEventListener("submit", async (e) => {
      e.preventDefault();
      token = $<HTMLInputElement>("#secret").value;
      const error = $("#login-error");
      try {
        state = await request("/api/admin/state");
        try {
          sessionStorage.setItem("nexo-token", token);
        } catch {}
        loading = false;
        fatal = "";
        render();
      } catch (err) {
        error.textContent =
          err instanceof Error ? err.message : "No se ha podido acceder";
      }
    });
  document
    .querySelectorAll<HTMLButtonElement>("[data-new]")
    .forEach((b) =>
      b.addEventListener("click", () => newRecord(b.dataset.new!)),
    );
  document.querySelectorAll<HTMLButtonElement>("[data-action]").forEach((b) =>
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        await action(JSON.parse(b.dataset.action!));
        toast("Cambios guardados");
      } catch (e) {
        toast(e instanceof Error ? e.message : "No se ha podido guardar");
        b.disabled = false;
      }
    }),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-filter]").forEach((b) =>
    b.addEventListener("click", () => {
      filter = b.dataset.filter!;
      render();
    }),
  );
  document
    .querySelector<HTMLInputElement>("#list-search")
    ?.addEventListener("input", (e) => {
      const value = e.target as HTMLInputElement;
      query = value.value;
      render();
      const next = $<HTMLInputElement>("#list-search");
      next.focus();
    });
  document.querySelectorAll<HTMLButtonElement>("[data-day]").forEach((b) =>
    b.addEventListener("click", () => {
      selectedDay = shiftDay(selectedDay, Number(b.dataset.day));
      render();
    }),
  );
  document
    .querySelector<HTMLInputElement>("#agenda-date")
    ?.addEventListener("change", (e) => {
      const value = (e.target as HTMLInputElement).value;
      if (value) {
        selectedDay = value;
        render();
      }
    });
  document
    .querySelectorAll<HTMLButtonElement>("[data-customer]")
    .forEach((b) =>
      b.addEventListener("click", () =>
        detailCustomer(Number(b.dataset.customer)),
      ),
    );
  document
    .querySelectorAll<HTMLButtonElement>("[data-vehicle]")
    .forEach((b) =>
      b.addEventListener("click", () =>
        detailVehicle(Number(b.dataset.vehicle)),
      ),
    );
  document
    .querySelectorAll<HTMLButtonElement>("[data-invoice]")
    .forEach((b) =>
      b.addEventListener("click", () => showInvoice(Number(b.dataset.invoice))),
    );
  document
    .querySelector<HTMLFormElement>("#settings-form")
    ?.addEventListener("submit", async (e) => {
      e.preventDefault();
      const form = e.currentTarget as HTMLFormElement;
      const values = Object.fromEntries(new FormData(form));
      try {
        await action({ kind: "save_settings", ...values });
        meta = await request("/api/public/meta");
        toast("Datos del taller actualizados");
      } catch (err) {
        $("#settings-error").textContent =
          err instanceof Error ? err.message : "No se ha podido guardar";
      }
    });
}
function syncMenu() {
  const mobile = matchMedia("(max-width: 760px)").matches,
    open = document.body.classList.contains("nav-open");
  const sidebar = document.querySelector<HTMLElement>("#sidebar");
  if (sidebar) sidebar.inert = mobile && !open;
  document
    .querySelector(".mobile-menu")
    ?.setAttribute("aria-expanded", String(mobile && open));
}
matchMedia("(max-width:760px)").addEventListener("change", syncMenu);
function renderBooking() {
  app.innerHTML = `<div class="public-site"><header class="public-header"><a class="brand" href="#/reservar"><span class="brand-mark">N</span><span>nexo<span class="brand-point">.</span><small>${esc(meta?.settings.name || "TU TALLER, CONECTADO")}</small></span></a><div><a href="tel:${esc((meta?.settings.phone || "").replace(/ /g, ""))}" class="phone-link">${icon("phone")}${esc(meta?.settings.phone || "Tu taller de confianza")}</a><a class="button secondary" href="#/">Acceso al taller ${icon("arrow-up-right")}</a></div></header><main class="public-main"><section class="booking-hero"><div><span class="eyebrow">BUENAS MANOS. CERO COMPLICACIONES.</span><h1>Cuida de tu coche.<br>Nosotros, del resto<span class="orange-dot">.</span></h1><p>Elige el servicio, encuentra tu hueco y deja tu coche en manos de quienes lo conocen. Así de fácil.</p><div class="booking-proof"><span>${icon("check-circle-2")}Sin llamadas ni esperas</span><span>${icon("shield-check")}Atención de confianza</span></div></div><div class="public-illustration"><span class="illustration-ring"></span>${icon("car")}<span class="floating-label">${icon("check")}Tu próxima revisión, resuelta.</span><span class="floating-date">${icon("calendar-days")}Un hueco para ti.</span></div></section>${!meta ? `<div class="notice">No se pudo conectar con el taller. <button id="retry-public" class="text-link">Reintentar</button></div>` : `<div class="booking-layout"><section class="booking-form-panel"><div class="booking-step"><b>01</b><div><h2>¿Qué necesita tu coche?</h2><p>Selecciona el servicio que mejor encaja.</p></div></div><form id="booking-form"><div class="service-grid">${meta.services.length ? "" : '<p class="form-note full" role="status">No hay servicios disponibles para nuevas reservas. Contacta con el taller.</p>'}${meta.services.map((s: Row, idx: number) => `<label class="service-choice"><input type="radio" name="service_id" value="${s.id}" ${idx === 0 ? "checked" : ""} required><span class="service-choice-body"><span class="service-icon">${icon(s.icon)}</span><strong>${esc(s.name)}</strong><small>${esc(s.description)}</small><span><b>Desde ${money(s.price_cents)}</b><small>${s.duration} min</small></span></span></label>`).join("")}</div><div class="booking-step"><b>02</b><div><h2>Encuentra tu momento.</h2><p>De lunes a viernes, de 09:00 a 18:00.</p></div></div><div class="form-grid">${input("date", "Fecha", "date", nextWorkingDay(today))}<label>Hora<select name="time" aria-label="Hora" required><option value="">Buscando disponibilidad…</option></select></label></div><div class="booking-step"><b>03</b><div><h2>Nos vemos muy pronto.</h2><p>Unos datos para preparar tu visita.</p></div></div><div class="form-grid">${input("name", "Nombre y apellidos")}${input("phone", "Teléfono", "tel")}${input("email", "Correo electrónico", "email")}${input("plate", "Matrícula")}${input("make", "Marca del vehículo")}${input("model", "Modelo")}${input("notes", "¿Algo que debamos saber?", "text", "", false)}</div><label class="consent"><input name="consent" type="checkbox" required><span>Acepto que el taller utilice estos datos únicamente para gestionar esta cita. No se enviarán comunicaciones comerciales.</span></label><p class="form-note">Precios orientativos, IVA incluido. La reserva no realiza ningún cobro ni envía SMS o correo automáticamente.</p><p id="booking-error" class="form-error" role="alert"></p><button type="submit" class="button primary booking-submit" ${meta.services.length ? "" : "disabled"}>Confirmar mi cita ${icon("arrow-right")}</button></form></section><aside class="booking-aside"><div class="trust-card"><span class="trust-icon">${icon("wrench")}</span><h2>Tu taller de siempre.<br>Más cerca que nunca.</h2><p>Una buena revisión empieza por escucharte. Cuéntanos lo que necesitas y prepararemos tu visita.</p><div>${icon("map-pin")}<span>${esc(meta.settings.address)}</span></div><div>${icon("phone")}<span>${esc(meta.settings.phone)}</span></div><div>${icon("clock")}<span>Lunes a viernes · 09:00–18:00<br>Hora local de Madrid</span></div></div><div class="lookup-card"><h3>¿Ya tienes una cita?</h3><p>Consulta tu reserva con la referencia y el teléfono que utilizaste.</p><form id="lookup-form">${input("reference", "Referencia de reserva")}${input("phone", "Teléfono", "tel")}<button class="text-link" type="submit">Consultar mi cita ${icon("arrow-right")}</button><p id="lookup-result" role="status"></p></form></div></aside></div>`}<div class="public-bottom"><span>${icon("shield-check")}Tus datos no se muestran a otros clientes.</span><span>${mode === "demo" ? "Demostración Node · no uses datos reales" : mode === "rust" ? "Reservas gestionadas con Linda / Rust" : "Conexión no disponible"}</span></div></main><footer class="public-footer"><span>© ${today.slice(0, 4) || "2026"} ${esc(meta?.settings.name || "Nexo Taller")}</span><span>Hecho para cuidar de lo que te mueve. <b class="footer-n">n.</b></span></footer></div><div id="toast" role="status"></div><div id="modal-root"></div>`;
  createIcons({ icons });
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
      createIcons({ icons });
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
        renderBooking();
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
async function init() {
  try {
    const hello = await request("/api/hello");
    if (hello.application !== "nexo-taller")
      throw Error("Servidor no reconocido");
    mode = hello.mode;
    today = hello.today;
    selectedDay ||= today;
    meta = await request("/api/public/meta");
    if (mode === "demo" && !token) {
      token = "demo-workshop-only-not-production";
    }
    if (route !== "/reservar" && token) await refresh();
    else {
      loading = false;
      render();
    }
  } catch (err) {
    fatal = err instanceof Error ? err.message : "No se pudo conectar";
    loading = false;
    render();
  }
}
window.addEventListener("hashchange", () => {
  route = location.hash.slice(1) || "/";
  query = "";
  filter = "todas";
  document.body.classList.remove("nav-open", "modal-open");
  render();
  if (route !== "/reservar" && token && !state) void refresh();
  window.scrollTo(0, 0);
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    closeModal();
    document.body.classList.remove("nav-open");
    syncMenu();
  }
  const modalEl = document.querySelector(".modal");
  if (!modalEl || e.key !== "Tab") return;
  const items = Array.from(
    modalEl.querySelectorAll<HTMLElement>(
      "a[href],input:not([disabled]),select:not([disabled]),button:not([disabled])",
    ),
  );
  if (e.shiftKey && document.activeElement === items[0]) {
    e.preventDefault();
    items.at(-1)?.focus();
  } else if (!e.shiftKey && document.activeElement === items.at(-1)) {
    e.preventDefault();
    items[0]?.focus();
  }
});
render();
void init();
