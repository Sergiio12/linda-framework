import "./fonts.css";
import "@fontsource/jetbrains-mono/latin-400.css";
import "./style.css";
import {
  createIcons,
  ArrowRight,
  ArrowUpRight,
  ArrowLeft,
  Search,
  Command,
  ChevronRight,
  ChevronDown,
  Copy,
  Check,
  X,
  Menu,
  Sun,
  Moon,
  Github,
  BookOpen,
  Rocket,
  Boxes,
  Globe,
  Database,
  ShieldCheck,
  Activity,
  CircleCheck,
  Radio,
  FlaskConical,
  SlidersHorizontal,
  Layers,
  Code2,
  Terminal,
  Play,
  ExternalLink,
  Sparkles,
  FileCode2,
  GitBranch,
  Heart,
  Plus,
  Trash2,
  Pencil,
  RefreshCw,
  CircleHelp,
  Clock,
  Cpu,
  Braces,
  Zap,
} from "lucide";
import { modules, docs, snippets } from "./content";
import { diagnosticsPage, mountDiagnostics } from "./diagnostics";
const icons = {
  ArrowRight,
  ArrowUpRight,
  ArrowLeft,
  Search,
  Command,
  ChevronRight,
  ChevronDown,
  Copy,
  Check,
  X,
  Menu,
  Sun,
  Moon,
  Github,
  BookOpen,
  Rocket,
  Boxes,
  Globe,
  Database,
  ShieldCheck,
  Activity,
  CircleCheck,
  Radio,
  FlaskConical,
  SlidersHorizontal,
  Layers,
  Code2,
  Terminal,
  Play,
  ExternalLink,
  Sparkles,
  FileCode2,
  GitBranch,
  Heart,
  Plus,
  Trash2,
  Pencil,
  RefreshCw,
  CircleHelp,
  Clock,
  Cpu,
  Braces,
  Zap,
};
const i = (name: string, cls = "") =>
  `<i data-lucide="${name}" class="${cls}" aria-hidden="true"></i>`;
const esc = (v: unknown) =>
  String(v).replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ]!,
  );
function highlight(code: string) {
  return code
    .split(
      /("(?:[^"\\]|\\.)*"|'static|\/\/[^\n]*|#[^\n]*|\b(?:use|pub|struct|impl|async|fn|let|mut|await|Ok|Result|String|Self|Box|dyn)\b)/g,
    )
    .map((t) => {
      const cls = t.startsWith("//")
        ? "comment"
        : t.startsWith('"')
          ? "string"
          : t.startsWith("#")
            ? "attr"
            : /^(use|pub|struct|impl|async|fn|let|mut|await|Ok|Result|String|Self|Box|dyn)$/.test(
                  t,
                )
              ? "keyword"
              : "";
      return cls ? `<span class="${cls}">${esc(t)}</span>` : esc(t);
    })
    .join("");
}
function codeBlock(code: string, label = "Rust") {
  return `<div class="code-block"><div class="code-label"><span>${i("file-code-2")}${esc(label)}</span><button class="icon-button copy-btn" data-copy="${esc(code)}" aria-label="Copiar código">${i("copy")}</button></div><pre><code>${highlight(code)}</code></pre></div>`;
}
const app = document.querySelector<HTMLDivElement>("#app")!;
let route = location.hash.slice(1) || "/";
let activeCode = "controller";
let moduleFilter = "Todos";
let moduleQuery = "";
let apiMode = "Sin conexión";
let projects: { id: number; name: string }[] = [];
let playgroundMethod = "GET";
let playgroundPath = "/api/hello";
let responseText = "// Ejecuta una petición para ver la respuesta.";
let responseStatus = "Sin ejecutar";
let responseTime = "—";
let pageToken = 0;
let disposePage: (() => void) | undefined;
const repo = "https://github.com/Sergiio12/linda-framework";
const links = [
  {
    title: "EXPLORA",
    items: [
      { path: "/", label: "Vista general", icon: "layers" },
      { path: "/quickstart", label: "Primeros pasos", icon: "rocket" },
      { path: "/architecture", label: "Arquitectura", icon: "git-branch" },
    ],
  },
  {
    title: "CONSTRUYE",
    items: [
      { path: "/modules", label: "Módulos", icon: "boxes", badge: "8" },
      { path: "/docs", label: "Documentación", icon: "book-open" },
      {
        path: "/playground",
        label: "API Playground",
        icon: "code-2",
        dot: true,
      },
      { path: "/diagnostics", label: "Estado del backend", icon: "activity" },
      { path: "/examples", label: "Ejemplos", icon: "file-code-2" },
    ],
  },
  {
    title: "PROYECTO",
    items: [
      { path: "/changelog", label: "Changelog", icon: "clock", badge: "0.1" },
      { path: "/community", label: "Comunidad", icon: "heart" },
    ],
  },
];
function iconRefresh() {
  createIcons({ icons });
}
function titleForRoute() {
  if (route === "/") return "Vista general";
  return (
    [
      ...links.flatMap((g) => g.items),
      ...docs.map((d) => ({ path: `/docs/${d.id}`, label: d.title })),
    ].find((x) => x.path === route)?.label || "Página no encontrada"
  );
}
function render() {
  disposePage?.();
  disposePage = undefined;
  pageToken++;
  document.title = `${titleForRoute()} · Linda Studio`;
  app.innerHTML = `<a class="skip" href="#main">Saltar al contenido</a><aside id="studio-sidebar" class="sidebar" aria-label="Barra lateral"><a href="#/" class="brand"><span class="logo-mark">l<span>.</span></span><span>linda<span class="brand-dot">.</span></span><span class="version">v0.1.0</span></a>
  <button class="search-launch">${i("search")}<span>Buscar en Linda</span><kbd>⌘ K</kbd></button>
  <nav aria-label="Navegación principal">${links.map((g) => `<div class="nav-group"><div class="nav-label">${g.title}</div>${g.items.map((l) => `<a class="nav-item ${route === l.path || (l.path === "/docs" && route.startsWith("/docs/")) ? "active" : ""}" href="#${l.path}" ${route === l.path ? 'aria-current="page"' : ""}>${i(l.icon)}<span>${l.label}</span>${"badge" in l ? `<small>${l.badge}</small>` : ""}${"dot" in l ? '<b class="tiny-dot"></b>' : ""}</a>`).join("")}</div>`).join("")}</nav>
  <div class="sidebar-bottom"><div class="sidebar-note"><span class="mini-spark">${i("sparkles")}</span><strong>Pequeño por diseño.<br>Grande en posibilidades.</strong><p>Activa solo lo que tu<br>aplicación necesita.</p><a href="#/modules">Explorar módulos ${i("arrow-up-right")}</a></div><a class="github-side" href="${repo}" target="_blank" rel="noreferrer">${i("github")}<span>Open source. Siempre.</span>${i("arrow-up-right")}</a><div class="side-foot"><span class="status-dot"></span> Hecho con Rust <span class="rust-small">⚙</span></div></div></aside>
  <div class="workspace"><header class="topbar"><div class="breadcrumb"><button class="icon-button mobile-toggle" aria-label="Abrir navegación" aria-controls="studio-sidebar" aria-expanded="false">${i("menu")}</button><span>Workspace</span>${i("chevron-right")}<strong>${esc(titleForRoute())}</strong></div><div class="top-actions"><a href="${repo}" target="_blank" rel="noreferrer" class="top-github">${i("github")}<span>GitHub</span>${i("arrow-up-right")}</a><span class="top-divider"></span><button class="icon-button theme-toggle" aria-label="Cambiar tema">${i(document.documentElement.dataset.theme === "dark" ? "sun" : "moon")}</button><a class="top-docs" href="#/docs">Documentación ${i("arrow-up-right")}</a></div></header>
  <main id="main" tabindex="-1">${pageContent()}</main><footer class="footer"><span><span class="footer-logo">l.</span> Ideas de Spring. Corazón de Rust.</span><div><a href="${repo}/blob/main/LICENSE-MIT" target="_blank" rel="noreferrer">Licencia MIT</a><span>Linda Framework © 2026</span><span class="footer-dot"></span> v0.1.0</div></footer></div><div id="toast" role="status"></div><div id="modal-root"></div>`;
  bind();
  iconRefresh();
  syncMobileNav();
  if (route === "/diagnostics") {
    disposePage = mountDiagnostics(
      document.querySelector<HTMLElement>("#main")!,
      toast,
    );
  }
  if (route === "/playground") {
    void loadPlayground(pageToken);
  }
}
function pageContent(): string {
  if (route === "/") return overview();
  if (route === "/modules") return modulePage();
  if (route === "/architecture") return architecture();
  if (route === "/docs") return docsIndex();
  if (route === "/quickstart") return docPage("quickstart");
  if (route.startsWith("/docs/")) return docPage(route.split("/")[2]);
  if (route === "/playground") return playground();
  if (route === "/diagnostics") return diagnosticsPage();
  if (route === "/examples") return examples();
  if (route === "/changelog") return changelog();
  if (route === "/community") return community();
  return `<div class="empty-page"><span class="eyebrow">404 · NO HAY NADA POR AQUÍ</span><h1>Esta ruta no está registrada.</h1><p>Volvamos a un lugar que sí conocemos.</p><a href="#/" class="button primary">Ir al inicio ${i("arrow-right")}</a></div>`;
}
function overview() {
  return `<div class="overview"><div class="announcement"><span class="new-badge">NOVEDAD</span><span>Linda 0.1.0 ya está aquí. El comienzo de algo grande.</span><a href="#/changelog">Conoce las novedades ${i("arrow-right")}</a></div>
<section class="hero"><div class="hero-copy"><div class="eyebrow"><span class="eyebrow-line"></span> FAMILIAR POR FUERA. RUST POR DENTRO.</div><h1>Tu backend.<br>Con todo <span>en su sitio.</span></h1><p>La estructura que te gusta de Spring.<br>La seguridad y el rendimiento que te da Rust.<br>Un framework modular para construir sin fricción.</p><div class="hero-actions"><a href="#/quickstart" class="button primary">Empieza a construir ${i("arrow-right")}</a><a href="#/playground" class="button secondary">${i("play")} Probar la API</a></div><div class="hero-proof"><span>${i("circle-check")} 100% Rust</span><b>·</b><span>Sin JVM</span><b>·</b><span>Open source</span><b>·</b><span>MIT</span></div></div><div class="hero-art" aria-label="Arquitectura modular: tu aplicación se conecta con Linda Core y sus módulos"><div class="art-grid"></div><div class="orbit orbit-one"></div><div class="orbit orbit-two"></div><div class="diagram-line line-top"></div><div class="diagram-line line-left"></div><div class="diagram-line line-right"></div><div class="diagram-line line-bottom"></div><div class="diagram-node node-top">${i("braces")}<span>Tu aplicación</span><span class="node-live"></span></div><div class="diagram-node node-left">${i("globe")}<span>Web</span></div><div class="diagram-node node-right">${i("database")}<span>Data</span></div><div class="diagram-core"><span class="core-symbol">l<span>.</span></span><strong>linda core</strong><small>Todo conectado.</small></div><div class="diagram-node node-bottom">${i("shield-check")}<span>Security</span></div><span class="diagram-tag tag-one">&lt;tipado seguro /&gt;</span><span class="diagram-tag tag-two">async by nature</span><div class="art-caption"><span class="status-dot"></span> Menos magia. Más control.</div><span class="art-plus p1">+</span><span class="art-plus p2">+</span></div></section>
<section class="stat-strip" aria-label="Características"><div>${i("boxes")}<span><strong>Modular por diseño</strong><small>Solo lo que necesitas</small></span></div><div>${i("zap")}<span><strong>Asíncrono de verdad</strong><small>Sobre Tokio y Axum</small></span></div><div>${i("shield-check")}<span><strong>Seguro desde la base</strong><small>El sistema de tipos de Rust</small></span></div><div>${i("code-2")}<span><strong>Familiar, no idéntico</strong><small>Inspirado en Spring</small></span></div></section>
<section class="getting-section"><div class="getting-copy"><span class="section-kicker">MENOS CEREMONIA, MÁS CÓDIGO</span><h2>Si conoces Spring,<br>ya te sentirás en casa.</h2><p>Controladores, inyección de dependencias y configuración. Los conceptos de siempre, con registros explícitos y sin reflexión en runtime.</p><a href="#/docs/controllers" class="text-link">Conoce tu primer controlador ${i("arrow-right")}</a><div class="getting-note">${i("terminal")}<span>De la idea al primer endpoint.<br><strong>Sin escribir el mismo boilerplate.</strong></span></div></div><div class="code-window"><div class="window-top"><div class="window-dots"><b></b><b></b><b></b></div><span>hello-linda</span><span class="rust-label">Rust ${i("chevron-down")}</span></div><div class="code-tabs" role="tablist" aria-label="Ejemplos de código"><button role="tab" aria-selected="${activeCode === "controller"}" data-code="controller" class="${activeCode === "controller" ? "selected" : ""}">${i("file-code-2")} controller.rs</button><button role="tab" aria-selected="${activeCode === "context"}" data-code="context" class="${activeCode === "context" ? "selected" : ""}">main.rs</button><button role="tab" aria-selected="${activeCode === "cargo"}" data-code="cargo" class="${activeCode === "cargo" ? "selected" : ""}">Cargo.toml</button><button class="copy-btn icon-button" data-copy="${esc(snippets[activeCode])}" aria-label="Copiar ejemplo">${i("copy")}</button></div><div class="numbered-code">${snippets[
    activeCode
  ]
    .split("\n")
    .map(
      (l, n) =>
        `<div><span class="line-number">${n + 1}</span><code>${highlight(l) || " "}</code></div>`,
    )
    .join(
      "",
    )}</div><div class="code-status"><span>${i("circle-check")} Sin reflexión. Sin sorpresas.</span><span>UTF-8</span></div></div></section>
<section class="module-section"><div class="section-heading"><div><span class="section-kicker">UNA BASE SÓLIDA. TUS PROPIAS PIEZAS.</span><h2>Todo lo que necesitas.<br class="mobile-only"> Nada que no.</h2></div><a href="#/modules" class="text-link">Todos los módulos ${i("arrow-right")}</a></div><div class="module-grid">${modules.slice(0, 6).map(moduleCard).join("")}</div></section>
<section class="bottom-cta"><div class="cta-icon">${i("rocket")}</div><div><h3>Tu próxima aplicación empieza aquí.</h3><p>Un pequeño paso en Cargo. Un gran paso para tu backend.</p></div><a href="#/quickstart" class="button dark-button">Guía de inicio rápido ${i("arrow-right")}</a></section></div>`;
}
function moduleCard(m: (typeof modules)[number]) {
  return `<button class="module-card" data-module="${m.id}"><div class="module-card-top"><span class="module-icon ${m.color}">${i(m.icon)}</span><span class="module-tag">${m.tag}</span></div><h3>${m.name} ${i("arrow-up-right")}</h3><p>${m.description}</p><span class="module-feature">${m.feature.split(" · ")[0]}</span></button>`;
}
function heading(kicker: string, title: string, subtitle: string) {
  return `<div class="page-heading"><div class="eyebrow"><span class="eyebrow-line"></span>${kicker}</div><h1>${title}</h1><p>${subtitle}</p></div>`;
}
function modulePage() {
  const list = modules.filter(
    (m) =>
      (moduleFilter === "Todos" || m.category === moduleFilter) &&
      `${m.name} ${m.description} ${m.feature}`
        .toLowerCase()
        .includes(moduleQuery.toLowerCase()),
  );
  return `${heading("COMPOSICIÓN, NO COMPLICACIÓN", "Elige tus piezas.", "Una base pequeña. Ocho áreas de capacidad. Activa las features que tu aplicación necesita y deja el resto fuera.")}<div class="filter-bar"><div class="filter-tabs">${["Todos", "Fundamentos", "Desarrollo", "Operación"].map((x) => `<button data-filter="${x}" class="${moduleFilter === x ? "active" : ""}">${x}</button>`).join("")}</div><label class="module-search">${i("search")}<input id="module-search" placeholder="Filtrar módulos…" value="${esc(moduleQuery)}" aria-label="Filtrar módulos"></label></div><div class="module-grid catalog">${list.map(moduleCard).join("") || '<div class="no-results">No encontramos módulos con ese nombre. Prueba con “web” o “data”.</div>'}</div><div class="info-callout">${i("circle-help")}<div><strong>Las capacidades no son siempre crates independientes.</strong><p>Eventos y tareas forman parte de Core. La fachada <code>linda</code> agrupa los starters opcionales mediante features Cargo. La versión 0.1.0 todavía puede cambiar sus APIs.</p></div></div>${codeBlock('[dependencies]\nlinda = { version = "0.1.0", path = "../../crates/linda",\n          default-features = false,\n          features = ["web", "data", "validation", "actuator"] }', "Cargo.toml · compón tu backend")}`;
}
function docsIndex() {
  return `${heading("DOCUMENTACIÓN", "Menos dudas. Más ideas.", "Aprende cómo encajan las piezas, desde tu primer endpoint hasta el ciclo de vida de la aplicación.")}<a class="featured-doc" href="#/quickstart"><span class="module-icon orange">${i("rocket")}</span><div><span class="section-kicker">EMPIEZA AQUÍ · 5 MINUTOS</span><h2>Tu primera aplicación con Linda</h2><p>Prepara el entorno, añade el framework y responde a tu primera petición.</p></div>${i("arrow-right")}</a><div class="docs-grid">${docs.map((d) => `<a class="doc-card" href="#/docs/${d.id}">${i(d.icon)}<span class="muted">${d.label} · ${d.time}</span><h3>${d.title}</h3><p>${d.subtitle}</p><span class="text-link">Leer guía ${i("arrow-right")}</span></a>`).join("")}</div><div class="section-heading"><h2>Ve un paso más allá</h2></div><div class="resource-list">${[
    ["docs/datos.md", "Acceso a datos", "Repositorios, pools y transacciones"],
    ["docs/seguridad.md", "Seguridad", "Identidad, autorización y CORS"],
    ["docs/operacion.md", "Operación", "Actuator, diagnósticos y despliegue"],
    [
      "docs/testing-y-desarrollo.md",
      "Testing y desarrollo",
      "Clientes en proceso y herramientas",
    ],
  ]
    .map(
      ([p, t, s]) =>
        `<a href="${repo}/blob/main/${p}" target="_blank" rel="noreferrer"><span><strong>${t}</strong><small>${s}</small></span>${i("arrow-up-right")}</a>`,
    )
    .join("")}</div>`;
}
function docPage(id: string) {
  const d = docs.find((d) => d.id === id);
  if (!d)
    return `<h1>Guía no encontrada</h1><a href="#/docs">Ver documentación</a>`;
  return `<a class="back-link" href="#/docs">${i("arrow-left")} Documentación</a>${heading(`${d.label.toUpperCase()} · ${d.time.toUpperCase()}`, d.title, d.subtitle)}<div class="article-layout"><article>${d.sections.map((s, idx) => `<section class="article-section" id="step-${idx}"><h2>${s.title}</h2><p>${s.body}</p>${codeBlock(s.code, s.lang)}</section>`).join("")}<div class="info-callout">${i("git-branch")}<div><strong>Documentación alineada con el código.</strong><p>Estos ejemplos se basan en el checkout de Linda 0.1.0. Consulta la referencia completa para conocer los límites de cada API.</p><a class="text-link" href="${repo}/tree/main/docs" target="_blank" rel="noreferrer">Ver referencia en GitHub ${i("arrow-up-right")}</a></div></div><a href="#/playground" class="button primary">Ahora, pruébalo ${i("arrow-right")}</a></article><aside class="article-toc"><span class="nav-label">EN ESTA GUÍA</span>${d.sections.map((s, idx) => `<button data-scroll="step-${idx}">${s.title.replace(/^\d+\. /, "")}</button>`).join("")}<div class="toc-note">${i("book-open")}<p>Aprende construyendo.<br>El playground está a un clic.</p><a href="#/playground">Abrir playground →</a></div></aside></div>`;
}
function architecture() {
  return `${heading("EL MAPA, SIN CAJAS NEGRAS", "Explícito. De principio a fin.", "Linda organiza el backend en crates pequeños. Las macros generan Rust inspeccionable; tú decides qué registrar y cuándo arrancar.")}<div class="architecture-map"><div class="arch-row"><div class="arch-node app-node">${i("braces")}<strong>Tu aplicación Rust</strong><small>Composition root · wiring explícito</small></div></div><div class="arch-arrow">↓</div><div class="arch-row"><div class="arch-node facade-node"><span class="footer-logo">l.</span><strong>linda</strong><small>Fachada · features Cargo</small></div></div><div class="arch-arrow">↓</div><div class="arch-row arch-modules">${modules
    .filter((m) => m.id !== "events")
    .map(
      (m) =>
        `<button data-module="${m.id}" class="arch-small"><span class="module-icon ${m.color}">${i(m.icon)}</span>${m.name}</button>`,
    )
    .join(
      "",
    )}</div><div class="arch-foundation"><span>Tokio · ejecución async</span><span>Axum · HTTP</span><span>SQLx · datos opcionales</span></div></div><div class="two-columns"><section><h2>Un arranque predecible</h2><ol class="steps"><li><b>1</b><div><strong>Carga el entorno</strong><p>Lee TOML, perfiles y variables de entorno.</p></div></li><li><b>2</b><div><strong>Construye y registra</strong><p>Instancia repositorios, servicios y controladores. Declara sus dependencias.</p></div></li><li><b>3</b><div><strong>Valida el contexto</strong><p>start() verifica el grafo y congela el registro. No instancia factories.</p></div></li><li><b>4</b><div><strong>Sirve tu aplicación</strong><p>Registra rutas, instrumenta el router y abre el listener.</p></div></li></ol></section><section class="limits-card"><h2>Lo que no debes asumir</h2><p>Convenciones familiares no significan comportamiento idéntico a Spring.</p><ul><li>Sin reflexión general ni escaneo de componentes.</li><li>Solo beans singleton; no hay scope por petición.</li><li>El bus de eventos es síncrono, local y no persistente.</li><li>Los jobs no tienen ejecución única distribuida.</li><li>Los repositorios SQL no son un ORM automático.</li><li>La API 0.1.0 no garantiza estabilidad futura.</li></ul><a href="${repo}/blob/main/docs/arquitectura.md" target="_blank" rel="noreferrer" class="text-link">Leer arquitectura interna ${i("arrow-up-right")}</a></section></div>`;
}
function playground() {
  return `${heading("NO TE LO CONTAMOS. PRUÉBALO.", "Una petición. Cero misterio.", "Explora endpoints, crea proyectos y observa respuestas reales. La API Rust usa controladores, validación, IoC y repositorios de Linda.")}<div class="playground-banner">${i("radio")}<span id="api-mode">Comprobando backend…</span><button id="reconnect" class="text-link">Reconectar ${i("refresh-cw")}</button></div><div class="playground-layout"><section class="request-panel"><div class="panel-heading"><h2>${i("terminal")} Petición</h2><span class="module-tag">Mismo origen</span></div><div class="endpoint-presets">${[
    ["GET", "/api/hello", "Saludo"],
    ["GET", "/api/projects", "Proyectos"],
    ["POST", "/api/projects", "Crear"],
    ["GET", "/actuator/health", "Health"],
  ]
    .map(
      ([m, p, t]) =>
        `<button data-preset="${m}|${p}" class="${playgroundMethod === m && playgroundPath === p ? "active" : ""}">${t}</button>`,
    )
    .join(
      "",
    )}</div><form id="request-form"><div class="request-url"><select id="request-method" aria-label="Método HTTP">${["GET", "POST", "PUT", "DELETE"].map((m) => `<option ${m === playgroundMethod ? "selected" : ""}>${m}</option>`).join("")}</select><input id="request-path" aria-label="Ruta del endpoint" value="${esc(playgroundPath)}" required><button class="button primary" id="send-request" type="submit">Enviar ${i("arrow-right")}</button></div><label class="field-label" for="request-body">BODY <span>application/json</span></label><textarea id="request-body" spellcheck="false" rows="7">{\n  "name": "Mi próxima gran idea"\n}</textarea><div class="request-hint">${i("circle-help")} El body se envía en peticiones POST y PUT. Usa DELETE /api/projects/:id para eliminar.</div></form></section><section class="response-panel"><div class="panel-heading"><h2>${i("braces")} Respuesta</h2><span id="response-status">${esc(responseStatus)}</span></div><div class="response-meta"><span>JSON</span><span id="response-time">${responseTime}</span><button class="icon-button copy-btn" id="copy-response" data-copy="${esc(responseText)}" aria-label="Copiar respuesta">${i("copy")}</button></div><pre id="response-output" aria-live="polite">${esc(responseText)}</pre></section></div><section class="projects-panel"><div class="section-heading"><div><span class="section-kicker">REPOSITORY EN ACCIÓN</span><h2>Tu pequeño laboratorio.</h2><p class="muted">Proyectos en memoria, compartidos por esta instancia. Se reinician al detener la API.</p></div><button class="button secondary" id="refresh-projects">${i("refresh-cw")} Actualizar</button></div><div id="project-list" class="project-list"><p class="muted">Cargando proyectos…</p></div><form id="project-form" class="project-form"><label for="project-name" class="sr-only">Nombre del proyecto</label><input id="project-name" required maxlength="80" placeholder="Dale un nombre a tu próxima idea…"><button class="button primary" type="submit">${i("plus")} Crear proyecto</button></form><p id="project-error" role="alert" class="form-error"></p></section><div class="info-callout">${i("shield-check")}<div><strong>Un laboratorio, no un entorno de producción.</strong><p>Esta API de ejemplo no requiere autenticación y limita el tamaño de entrada. No introduzcas datos personales ni secretos. El modo de demostración Node se identifica arriba; no ejecuta Rust.</p></div></div>`;
}
function examples() {
  return `${heading("DEL CONCEPTO AL CÓDIGO", "No empieces de una hoja en blanco.", "Aplicaciones del repositorio que muestran cómo conectar el framework con una interfaz real.")}<div class="example-grid"><div class="example-card"><div class="example-art studio-art"><span class="logo-mark">l<span>.</span></span><div><strong>Linda Studio</strong><small>Estás aquí.</small></div><span class="example-pill">NUEVO</span></div><div class="example-content"><span class="section-kicker">RUST + TYPESCRIPT + VITE</span><h2>El framework, en primera persona.</h2><p>Documentación navegable, catálogo de módulos y un playground con API Linda: IoC, macros, validación, repositorios en memoria y Actuator.</p><div class="tag-row"><span>REST</span><span>IoC</span><span>Validation</span><span>Actuator</span></div><a href="#/playground" class="button primary">Explorar la API ${i("arrow-right")}</a><a class="text-link" target="_blank" rel="noreferrer" href="${repo}/tree/arena/4c732454-linda-framework/examples/linda-studio">Ver código fuente ${i("arrow-up-right")}</a></div></div><div class="example-card"><div class="example-art workshop-art">${i("code-2")}<div><strong>Nexo Taller</strong><small>Todo tu taller. Un mismo lugar.</small></div></div><div class="example-content"><span class="section-kicker">RUST + TYPESCRIPT + SQLITE</span><h2>Un taller conectado, de principio a fin.</h2><p>Agenda, clientes, vehículos, órdenes, inventario y documentos de cobro; un portal público permite reservar horarios disponibles. Persistencia SQLite y API con Linda.</p><div class="tag-row"><span>Reservas</span><span>SQLx</span><span>TypeScript</span></div><a class="button secondary" href="${repo}/tree/arena/4c732454-linda-framework/examples/taller" target="_blank" rel="noreferrer">Explorar backend ${i("arrow-up-right")}</a><a class="text-link" href="${repo}/tree/arena/4c732454-linda-framework/examples/taller/frontend" target="_blank" rel="noreferrer">Explorar frontend ${i("arrow-up-right")}</a></div></div></div>`;
}
function changelog() {
  return `${heading("PASO A PASO, HACIA DELANTE", "Un framework en movimiento.", "La versión actual del workspace es 0.1.0. Una base en desarrollo, con decisiones explícitas y espacio para crecer.")}<div class="release-card"><div class="release-side"><span class="release-version">v0.1.0</span><span class="release-label">VERSIÓN DEL WORKSPACE</span><span class="muted">API en evolución</span></div><div><h2>Las piezas fundamentales.</h2><p>El proyecto reúne una fachada modular, macros y starters que cubren el ciclo de una aplicación backend.</p><ul class="release-list"><li>${i("plus")} Contexto IoC con validación del grafo de dependencias.</li><li>${i("plus")} Controladores declarativos y generación OpenAPI.</li><li>${i("plus")} Repositorios, adaptadores SQL y validación HTTP.</li><li>${i("plus")} Seguridad, salud, métricas y diagnósticos.</li><li>${i("plus")} CLI y aplicaciones de ejemplo separadas de la biblioteca.</li></ul><div class="info-callout compact">Este es un resumen de capacidades, no una cronología de releases publicadas.</div><a class="text-link" href="${repo}/blob/main/CHANGELOG.md" target="_blank" rel="noreferrer">Consultar el changelog completo ${i("arrow-up-right")}</a></div></div>`;
}
function community() {
  return `${heading("OPEN SOURCE. PUERTAS ABIERTAS.", "Las buenas ideas se construyen juntos.", "Linda tiene licencia MIT. Explora el código, comparte una idea o ayúdanos a mejorar la próxima aplicación.")}<div class="community-hero"><span class="community-symbol">${i("heart")}</span><h2>Tu curiosidad también es una contribución.</h2><p>Una pregunta clara, un bug reproducible o una mejora en la documentación pueden marcar la diferencia.</p><a class="button primary" href="${repo}" target="_blank" rel="noreferrer">${i("github")} Explorar en GitHub ${i("arrow-up-right")}</a></div><div class="docs-grid">${[
    [
      "circle-help",
      "¿Algo no encaja?",
      "Consulta los issues existentes o abre uno con los pasos para reproducir el problema.",
      "/issues",
    ],
    [
      "git-branch",
      "Construyamos mejor.",
      "Revisa el código, ejecuta las pruebas y propón un cambio pequeño y enfocado.",
      "/pulls",
    ],
    [
      "book-open",
      "Comparte lo que aprendes.",
      "La documentación también es código que ayuda a otras personas.",
      "/tree/main/docs",
    ],
  ]
    .map(
      ([icon, title, body, url]) =>
        `<a class="doc-card" href="${repo}${url}" target="_blank" rel="noreferrer">${i(icon)}<h3>${title}</h3><p>${body}</p><span class="text-link">Ir a GitHub ${i("arrow-up-right")}</span></a>`,
    )
    .join("")}</div>`;
}
function toast(text: string) {
  const el = document.querySelector("#toast")!;
  el.textContent = text;
  el.classList.add("show");
  window.setTimeout(() => el.classList.remove("show"), 3000);
}
function syncMobileNav() {
  const mobile = window.matchMedia("(max-width: 640px)").matches;
  const open = document.body.classList.contains("nav-open");
  const sidebar = document.querySelector<HTMLElement>(".sidebar");
  if (sidebar) sidebar.inert = mobile && !open;
  document
    .querySelector(".mobile-toggle")
    ?.setAttribute("aria-expanded", String(open && mobile));
}
window
  .matchMedia("(max-width: 640px)")
  .addEventListener("change", syncMobileNav);
function bind() {
  document.querySelector(".skip")?.addEventListener("click", (e) => {
    e.preventDefault();
    const main = document.querySelector<HTMLElement>("#main");
    main?.focus();
    main?.scrollIntoView();
  });
  document
    .querySelector(".search-launch")
    ?.addEventListener("click", openSearch);
  document.querySelector(".mobile-toggle")?.addEventListener("click", () => {
    document.body.classList.toggle("nav-open");
    syncMobileNav();
  });
  document.querySelector(".theme-toggle")?.addEventListener("click", () => {
    const dark = document.documentElement.dataset.theme !== "dark";
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    try {
      localStorage.setItem("linda-theme", dark ? "dark" : "light");
    } catch {}
    render();
  });
  document.querySelectorAll<HTMLButtonElement>(".copy-btn").forEach((b) =>
    b.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(b.dataset.copy || "");
        toast("Código copiado al portapapeles");
      } catch {
        toast("No se pudo copiar. Selecciona el código manualmente.");
      }
    }),
  );
  document.querySelectorAll<HTMLButtonElement>("[data-code]").forEach((b) =>
    b.addEventListener("click", () => {
      activeCode = b.dataset.code!;
      const y = window.scrollY;
      render();
      window.scrollTo(0, y);
    }),
  );
  document
    .querySelectorAll<HTMLButtonElement>("[data-module]")
    .forEach((b) =>
      b.addEventListener("click", () => openModule(b.dataset.module!)),
    );
  document.querySelectorAll<HTMLButtonElement>("[data-filter]").forEach((b) =>
    b.addEventListener("click", () => {
      moduleFilter = b.dataset.filter!;
      render();
    }),
  );
  document
    .querySelector<HTMLInputElement>("#module-search")
    ?.addEventListener("input", (e) => {
      const input = e.target as HTMLInputElement;
      const pos = input.selectionStart;
      moduleQuery = input.value;
      render();
      const next = document.querySelector<HTMLInputElement>("#module-search")!;
      next.focus();
      next.setSelectionRange(pos, pos);
    });
  document
    .querySelectorAll<HTMLButtonElement>("[data-scroll]")
    .forEach((b) =>
      b.addEventListener("click", () =>
        document
          .getElementById(b.dataset.scroll!)
          ?.scrollIntoView({ behavior: "smooth", block: "start" }),
      ),
    );
  document.querySelectorAll<HTMLButtonElement>("[data-preset]").forEach((b) =>
    b.addEventListener("click", () => {
      [playgroundMethod, playgroundPath] = b.dataset.preset!.split("|");
      render();
    }),
  );
  document
    .querySelector<HTMLFormElement>("#request-form")
    ?.addEventListener("submit", (e) => {
      e.preventDefault();
      void sendRequest();
    });
  document
    .querySelector("#reconnect")
    ?.addEventListener("click", () => void loadPlayground(pageToken));
  document
    .querySelector("#refresh-projects")
    ?.addEventListener("click", () => void loadProjects(pageToken));
  document
    .querySelector<HTMLFormElement>("#project-form")
    ?.addEventListener("submit", async (e) => {
      e.preventDefault();
      const form = e.currentTarget as HTMLFormElement;
      const button = form.querySelector("button")!;
      const input = form.querySelector("input")!;
      const error = document.querySelector("#project-error")!;
      error.textContent = "";
      button.disabled = true;
      try {
        const result = await fetch("/api/projects", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ name: input.value.trim() }),
          signal: AbortSignal.timeout(10000),
        });
        if (!result.ok) {
          const body = await result.json();
          throw Error(body.detail || "No se ha podido crear el proyecto.");
        }
        input.value = "";
        toast("Proyecto creado");
        await loadProjects(pageToken);
      } catch (err) {
        error.textContent =
          err instanceof Error ? err.message : "API no disponible";
      } finally {
        button.disabled = false;
      }
    });
}
let previousFocus: HTMLElement | null = null;
function showModal(content: string, cls = "") {
  previousFocus = document.activeElement as HTMLElement;
  const root = document.querySelector("#modal-root")!;
  root.innerHTML = `<div class="modal-backdrop"><section class="modal ${cls}" role="dialog" aria-modal="true" aria-labelledby="modal-title">${content}</section></div>`;
  document.body.classList.add("modal-open");
  root.querySelector(".modal-backdrop")!.addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeModal();
  });
  root.querySelector("[data-close]")?.addEventListener("click", closeModal);
  root.querySelector<HTMLElement>("input,button,a")?.focus();
  iconRefresh();
}
function closeModal() {
  document.querySelector("#modal-root")!.innerHTML = "";
  document.body.classList.remove("modal-open");
  previousFocus?.focus();
}
function openModule(id: string) {
  const m = modules.find((m) => m.id === id)!;
  showModal(
    `<div class="modal-title-row"><span class="module-icon ${m.color}">${i(m.icon)}</span><button class="icon-button" data-close aria-label="Cerrar la ventana">${i("x")}</button></div><span class="section-kicker">${m.category.toUpperCase()} · ${m.tag.toUpperCase()}</span><h2 id="modal-title">${m.name}</h2><p>${m.details}</p><div class="feature-box"><span>IMPORTACIÓN / FEATURES</span><code>${m.feature}</code></div><a href="#/docs" class="button primary modal-link">Explorar documentación ${i("arrow-right")}</a>`,
  );
  document.querySelector(".modal-link")?.addEventListener("click", closeModal);
}
function openSearch() {
  const searchItems = [
    ...links
      .flatMap((g) => g.items)
      .map((l) => ({
        title: l.label,
        path: l.path,
        type: "Página",
        icon: l.icon,
      })),
    ...docs.map((d) => ({
      title: d.title,
      path: `/docs/${d.id}`,
      type: "Guía",
      icon: d.icon,
    })),
    ...modules.map((m) => ({
      title: m.name,
      path: `/modules`,
      type: "Módulo",
      icon: m.icon,
    })),
  ];
  showModal(
    `<h2 id="modal-title" class="sr-only">Buscar en Linda</h2><div class="search-modal-input">${i("search")}<input id="global-search" autocomplete="off" placeholder="¿Qué quieres construir?" aria-label="Buscar documentación"><button data-close class="key-button">Esc</button></div><div class="search-results" id="search-results"></div><div class="search-modal-foot"><span>Documentación, módulos y guías</span><span>↑ ↓ navegar · ↵ abrir</span></div>`,
    "search-modal",
  );
  const draw = (q: string) => {
    const found = searchItems.filter((x) =>
      x.title.toLowerCase().includes(q.toLowerCase()),
    );
    const root = document.querySelector("#search-results")!;
    root.innerHTML =
      found
        .map(
          (x) =>
            `<a href="#${x.path}">${i(x.icon)}<span>${x.title}</span><small>${x.type}</small>${i("arrow-up-right")}</a>`,
        )
        .join("") ||
      '<p class="no-results">Sin resultados. Prueba con “REST”, “Data” o “Configuración”.</p>';
    root
      .querySelectorAll("a")
      .forEach((a) => a.addEventListener("click", closeModal));
    iconRefresh();
  };
  draw("");
  document
    .querySelector<HTMLInputElement>("#global-search")!
    .addEventListener("input", (e) =>
      draw((e.target as HTMLInputElement).value),
    );
}
async function loadPlayground(token: number) {
  try {
    const r = await fetch("/api/hello", { signal: AbortSignal.timeout(6000) });
    if (!r.ok) throw Error();
    const b = await r.json();
    if (b.framework !== "linda" || !["demo", "rust"].includes(b.mode)) {
      throw Error("Backend no reconocido");
    }
    apiMode =
      b.mode === "demo"
        ? "Modo demostración · API Node · no ejecuta Rust"
        : "Backend Rust · Linda 0.1.0 · conectado";
  } catch {
    apiMode = "API sin conexión · inicia el backend Rust o el modo demo";
  }
  if (token !== pageToken) return;
  const mode = document.querySelector("#api-mode");
  if (mode) mode.textContent = apiMode;
  await loadProjects(token);
}
async function loadProjects(token: number) {
  try {
    const r = await fetch("/api/projects", {
      signal: AbortSignal.timeout(6000),
    });
    if (!r.ok) throw Error();
    projects = await r.json();
    if (token !== pageToken) return;
    const list = document.querySelector("#project-list");
    if (!list) return;
    list.innerHTML = projects.length
      ? projects
          .map(
            (p) =>
              `<div class="project-row"><span class="project-avatar">${i("file-code-2")}</span><div><strong>${esc(p.name)}</strong><small>project-${p.id} · Repository en memoria</small></div><span class="project-id">#${p.id}</span><button class="icon-button edit-project" data-id="${p.id}" aria-label="Editar ${esc(p.name)}">${i("pencil")}</button><button class="icon-button delete-project" data-id="${p.id}" aria-label="Eliminar ${esc(p.name)}">${i("trash-2")}</button></div>`,
          )
          .join("")
      : '<div class="empty-projects">Aún no hay proyectos. Tu próxima idea puede ser la primera.</div>';
    list.querySelectorAll<HTMLButtonElement>(".delete-project").forEach((b) =>
      b.addEventListener("click", async () => {
        b.disabled = true;
        try {
          const r = await fetch(`/api/projects/${b.dataset.id}`, {
            method: "DELETE",
            signal: AbortSignal.timeout(6000),
          });
          if (!r.ok) throw Error();
          toast("Proyecto eliminado");
          await loadProjects(token);
        } catch {
          toast(
            "No se pudo eliminar. Actualiza la lista y vuelve a intentarlo.",
          );
          b.disabled = false;
        }
      }),
    );
    list.querySelectorAll<HTMLButtonElement>(".edit-project").forEach((b) =>
      b.addEventListener("click", () => {
        const project = projects.find(
          (project) => project.id === Number(b.dataset.id),
        );
        if (project) editProject(project, token);
      }),
    );
    iconRefresh();
  } catch {
    if (token !== pageToken) return;
    const list = document.querySelector("#project-list");
    if (list)
      list.innerHTML =
        '<p class="form-error">No se pudieron cargar los proyectos. Comprueba la conexión y pulsa Actualizar.</p>';
  }
}
function editProject(project: { id: number; name: string }, token: number) {
  showModal(
    `<div class="modal-title-row"><span class="module-icon orange">${i("pencil")}</span><button class="icon-button" data-close aria-label="Cerrar la ventana">${i("x")}</button></div><span class="section-kicker">PROJECT-${project.id} · PUT</span><h2 id="modal-title">Una idea, un nuevo nombre.</h2><p>El identificador no cambia. El nombre se valida en el servidor antes de guardarlo.</p><form id="edit-project-form"><label for="edit-project-name" class="field-label">NOMBRE DEL PROYECTO</label><input id="edit-project-name" class="edit-name-input" required value="${esc(project.name)}" aria-describedby="edit-project-error"><p id="edit-project-error" role="alert" class="form-error"></p><div class="edit-actions"><button type="button" id="cancel-edit" class="button secondary">Cancelar</button><button type="submit" class="button primary">Guardar cambios ${i("check")}</button></div></form>`,
  );
  const input = document.querySelector<HTMLInputElement>("#edit-project-name")!;
  input.focus();
  input.select();
  document.querySelector("#cancel-edit")!.addEventListener("click", closeModal);
  const form = document.querySelector<HTMLFormElement>("#edit-project-form")!;
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const button = form.querySelector<HTMLButtonElement>("[type=submit]")!;
    const error = form.querySelector("#edit-project-error")!;
    button.disabled = true;
    error.textContent = "";
    try {
      const response = await fetch(`/api/projects/${project.id}`, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ name: input.value }),
        signal: AbortSignal.timeout(10000),
      });
      if (!response.ok) {
        let detail = "No se pudo guardar el proyecto. Inténtalo de nuevo.";
        if (response.status === 404)
          detail =
            "Este proyecto ya no existe. Cierra la ventana y actualiza la lista.";
        else {
          try {
            const problem = await response.json();
            detail = problem.detail || detail;
          } catch {}
        }
        throw Error(detail);
      }
      // The user may have closed the dialog or navigated while saving.
      if (token !== pageToken || !form.isConnected) return;
      closeModal();
      toast("Proyecto actualizado");
      await loadProjects(token);
      document
        .querySelector<HTMLButtonElement>(
          `.edit-project[data-id="${project.id}"]`,
        )
        ?.focus();
    } catch (err) {
      if (form.isConnected)
        error.textContent =
          err instanceof Error ? err.message : "API no disponible";
    } finally {
      button.disabled = false;
    }
  });
}
async function sendRequest() {
  const token = pageToken;
  const method =
    document.querySelector<HTMLSelectElement>("#request-method")!.value;
  const path = document
    .querySelector<HTMLInputElement>("#request-path")!
    .value.trim();
  const body =
    document.querySelector<HTMLTextAreaElement>("#request-body")!.value;
  const button = document.querySelector<HTMLButtonElement>("#send-request")!;
  if (
    !/^\/(api(?:\/|$)|actuator(?:\/|$)|openapi\.json$)/.test(path) ||
    path.includes("..") ||
    path.includes("\\")
  ) {
    toast("Utiliza una ruta local /api, /actuator o /openapi.json.");
    return;
  }
  if (method === "POST" || method === "PUT") {
    try {
      JSON.parse(body);
    } catch {
      toast("El body no es un JSON válido.");
      return;
    }
  }
  button.disabled = true;
  button.textContent = "Enviando…";
  const start = performance.now();
  try {
    const r = await fetch(path, {
      method,
      ...(method === "POST" || method === "PUT"
        ? { headers: { "Content-Type": "application/json" }, body }
        : {}),
      signal: AbortSignal.timeout(10000),
    });
    const text = await r.text();
    let formatted = text;
    try {
      formatted = JSON.stringify(JSON.parse(text), null, 2);
    } catch {}
    responseText = text ? formatted : "// Sin contenido";
    responseStatus = `${r.status} ${r.statusText}`;
    responseTime = `${Math.round(performance.now() - start)} ms`;
  } catch {
    responseText =
      "No se pudo conectar con la API. Inicia el backend y vuelve a intentarlo.";
    responseStatus = "Error de conexión";
    responseTime = "—";
  }
  if (token !== pageToken) return;
  document.querySelector("#response-output")!.textContent = responseText;
  document.querySelector("#response-status")!.textContent = responseStatus;
  document.querySelector("#response-time")!.textContent = responseTime;
  (document.querySelector("#copy-response") as HTMLElement).dataset.copy =
    responseText;
  button.disabled = false;
  button.innerHTML = `Enviar ${i("arrow-right")}`;
  iconRefresh();
  if (method !== "GET") await loadProjects(token);
}
window.addEventListener("hashchange", () => {
  route = location.hash.slice(1) || "/";
  document.body.classList.remove("nav-open", "modal-open");
  render();
  window.scrollTo({ top: 0 });
  document.querySelector<HTMLElement>("#main")?.focus({ preventScroll: true });
});
document.addEventListener("keydown", (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    openSearch();
  }
  if (e.key === "Escape") {
    closeModal();
    document.body.classList.remove("nav-open");
    syncMobileNav();
  }
  const modal = document.querySelector<HTMLElement>(".modal");
  if (!modal) return;
  const focusable = Array.from(
    modal.querySelectorAll<HTMLElement>(
      "a[href],button:not([disabled]),input,textarea,select",
    ),
  );
  if (e.key === "Tab") {
    const first = focusable[0],
      last = focusable.at(-1);
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last?.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first?.focus();
    }
  }
  if (
    modal.classList.contains("search-modal") &&
    ["ArrowDown", "ArrowUp", "Enter"].includes(e.key)
  ) {
    const results = Array.from(
      modal.querySelectorAll<HTMLAnchorElement>(".search-results a"),
    );
    const idx = results.indexOf(document.activeElement as HTMLAnchorElement);
    if (e.key === "Enter" && idx < 0) {
      e.preventDefault();
      results[0]?.click();
    } else if (e.key !== "Enter") {
      e.preventDefault();
      results[
        (idx + (e.key === "ArrowDown" ? 1 : -1) + results.length) %
          results.length
      ]?.focus();
    }
  }
});
try {
  document.documentElement.dataset.theme =
    localStorage.getItem("linda-theme") || "light";
} catch {}
render();
