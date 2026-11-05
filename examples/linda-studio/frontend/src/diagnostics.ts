// Read-only operation UI. The demo and the real Actuator publish different
// schemas, so show the original JSON and never invent missing measurements.
const endpoints = [
  {
    id: "health",
    title: "Salud del proceso",
    icon: "activity",
    description:
      "Estado agregado de las sondas registradas. Un proceso sano no garantiza que todos los servicios externos lo estén.",
  },
  {
    id: "info",
    title: "Información",
    icon: "circle-help",
    description:
      "Metadatos publicados por la aplicación. El backend Rust también puede incluir información de arranque.",
  },
  {
    id: "metrics",
    title: "Métricas",
    icon: "radio",
    description:
      "En Rust se publica el índice de series registradas. La demo muestra únicamente su contador local de peticiones.",
  },
  {
    id: "mappings",
    title: "Rutas registradas",
    icon: "git-branch",
    description:
      "Mapa de aplicación y endpoints operativos expuestos. La demo solo anuncia su subconjunto de rutas.",
  },
] as const;

export function diagnosticsPage(): string {
  return `<div class="page-heading"><div class="eyebrow"><span class="eyebrow-line"></span>OBSERVA, NO ADIVINES</div><h1>Tu backend, por dentro.</h1><p>Consulta los endpoints de operación de esta instancia. Sin métricas simuladas, sin sondeo en segundo plano y sin controles que modifiquen el servidor.</p></div>
  <div class="diagnostics-toolbar"><div><span class="section-kicker">INSTANCIA ACTUAL</span><p id="diagnostics-mode" role="status">Identificando backend…</p></div><button id="diagnostics-refresh" class="button secondary"><i data-lucide="refresh-cw" aria-hidden="true"></i>Actualizar lecturas</button></div>
  <p class="diagnostics-timestamp" id="diagnostics-time" role="status">Consultando endpoints…</p>
  <div class="diagnostics-grid">${endpoints.map((e) => `<section class="diagnostic-card" id="diagnostic-${e.id}" data-state="loading" aria-labelledby="diagnostic-title-${e.id}"><div class="panel-heading"><h2 id="diagnostic-title-${e.id}"><i data-lucide="${e.icon}" aria-hidden="true"></i>${e.title}</h2><span class="reading-status" role="status">Leyendo…</span></div><div class="diagnostic-content"><code>/actuator/${e.id}</code><p>${e.description}</p><strong class="reading-summary">—</strong><p class="reading-detail"></p><details><summary>Ver respuesta JSON</summary><div class="reading-json"><button class="icon-button reading-copy" aria-label="Copiar respuesta de ${e.id}"><i data-lucide="copy" aria-hidden="true"></i></button><pre>Esperando respuesta…</pre></div></details></div></section>`).join("")}</div>
  <div class="info-callout"><i data-lucide="shield-check" aria-hidden="true"></i><div><strong>Visibilidad con límites claros.</strong><p>Este ejemplo solo expone health, info, metrics y mappings. No permite recargar configuración, cambiar loggers ni consultar variables de entorno. Cada panel informa de su propio error; un endpoint ausente no oculta los demás.</p><a class="text-link" href="#/playground">Explorar una petición manual →</a></div></div>`;
}

type JsonObject = Record<string, unknown>;
function object(value: unknown): JsonObject {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as JsonObject)
    : {};
}
function summary(id: string, body: JsonObject): string {
  if (id === "health")
    return typeof body.status === "string"
      ? body.status
      : "Estado no informado";
  if (id === "info")
    return typeof body.application === "string"
      ? body.application
      : "Metadatos disponibles";
  if (id === "metrics") {
    if (Array.isArray(body.names))
      return `${body.names.length} métricas registradas`;
    if (body.mode === "demo" && typeof body.requests === "number")
      return `${body.requests} peticiones · demo`;
    return "Consulta el documento JSON";
  }
  const routes = Array.isArray(body.mappings)
    ? body.mappings
    : Array.isArray(body.routes)
      ? body.routes
      : null;
  return routes
    ? `${routes.length} rutas publicadas`
    : "Consulta el documento JSON";
}

/** Returns a disposer: navigating away cancels outstanding reads and prevents
 * old responses from updating a freshly rendered page. */
export function mountDiagnostics(
  root: HTMLElement,
  notify: (text: string) => void,
): () => void {
  let controller = new AbortController();
  let disposed = false;
  let generation = 0;
  const button = root.querySelector<HTMLButtonElement>("#diagnostics-refresh")!;
  async function refresh() {
    controller.abort();
    controller = new AbortController();
    const token = ++generation;
    const signal = AbortSignal.any([
      controller.signal,
      AbortSignal.timeout(8000),
    ]);
    button.disabled = true;
    root.querySelector("#diagnostics-time")!.textContent =
      "Consultando endpoints…";
    const identify = async () => {
      let label =
        "No se pudo identificar la API. Las lecturas se muestran por separado.";
      try {
        const response = await fetch("/api/hello", { signal });
        const body = object(await response.json());
        if (response.ok && body.framework === "linda") {
          if (body.mode === "demo")
            label = "Modo demostración · Node · no ejecuta Rust ni Actuator";
          if (body.mode === "rust")
            label = "Backend Rust · Linda 0.1.0 · Actuator real";
        }
      } catch {
        /* Each endpoint can still provide a useful independent reading. */
      }
      if (!disposed && token === generation)
        root.querySelector("#diagnostics-mode")!.textContent = label;
    };
    const read = async (entry: (typeof endpoints)[number]) => {
      const card = root.querySelector<HTMLElement>(`#diagnostic-${entry.id}`)!;
      card.dataset.state = "loading";
      card.querySelector(".reading-status")!.textContent = "Leyendo…";
      card.querySelector(".reading-summary")!.textContent = "—";
      card.querySelector(".reading-detail")!.textContent = "";
      card.querySelector("pre")!.textContent = "Esperando respuesta…";
      try {
        const response = await fetch(`/actuator/${entry.id}`, { signal });
        const text = await response.text();
        let body: unknown;
        try {
          body = JSON.parse(text);
        } catch {
          throw Error(`HTTP ${response.status} · respuesta no JSON`);
        }
        if (disposed || token !== generation) return;
        // 503 health reports are valid readings, not transport failures.
        const healthReport =
          entry.id === "health" &&
          response.status === 503 &&
          typeof object(body).status === "string";
        const healthy =
          response.ok &&
          !(entry.id === "health" && object(body).status !== "UP");
        card.dataset.state = healthy ? "ok" : "warning";
        card.querySelector(".reading-status")!.textContent =
          `HTTP ${response.status}`;
        card.querySelector(".reading-summary")!.textContent =
          response.ok || healthReport
            ? summary(entry.id, object(body))
            : "Endpoint no disponible";
        card.querySelector(".reading-detail")!.textContent =
          response.status === 404
            ? "No está expuesto en esta instancia. Revisa la configuración del backend."
            : healthReport
              ? "La sonda informa de un estado degradado. Revisa los componentes en el JSON."
              : !response.ok
                ? "El servidor devolvió un error; el documento original está disponible debajo."
                : "Lectura recibida de esta instancia.";
        card.querySelector("pre")!.textContent = JSON.stringify(body, null, 2);
      } catch (error) {
        if (disposed || token !== generation) return;
        card.dataset.state = "error";
        card.querySelector(".reading-status")!.textContent = "Sin lectura";
        card.querySelector(".reading-summary")!.textContent =
          "No se pudo consultar";
        card.querySelector(".reading-detail")!.textContent =
          "Comprueba la conexión y pulsa Actualizar lecturas para reintentar.";
        card.querySelector("pre")!.textContent =
          error instanceof Error ? error.message : "Error de conexión";
      }
    };
    await Promise.all([identify(), ...endpoints.map(read)]);
    if (disposed || token !== generation) return;
    root.querySelector("#diagnostics-time")!.textContent =
      `Última consulta: ${new Date().toLocaleTimeString("es-ES")} · solo se actualiza al abrir o pulsar el botón`;
    button.disabled = false;
  }
  const copy = async (event: Event) => {
    const target = event.currentTarget as HTMLElement;
    try {
      await navigator.clipboard.writeText(
        target.closest(".reading-json")!.querySelector("pre")!.textContent ||
          "",
      );
      notify("Respuesta copiada");
    } catch {
      notify("No se pudo copiar. Selecciona el JSON manualmente.");
    }
  };
  const copies = root.querySelectorAll(".reading-copy");
  copies.forEach((el) => el.addEventListener("click", copy));
  button.addEventListener("click", refresh);
  void refresh();
  return () => {
    disposed = true;
    controller.abort();
    button.removeEventListener("click", refresh);
    copies.forEach((el) => el.removeEventListener("click", copy));
  };
}
