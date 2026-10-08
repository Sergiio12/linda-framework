import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  inject,
  signal,
} from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import {
  ApiHealthService,
  HealthGroupProbeReport,
  JobAction,
  MappingOriginFilter,
} from './core/api-health.service';

/** Formats whole seconds as `1d 02h` / `2h 05m` / `3m 07s` / `42s`. */
export function formatUptime(seconds: number): string {
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3_600);
  const minutes = Math.floor((seconds % 3_600) / 60);
  const remainder = seconds % 60;
  if (days > 0) return `${days}d ${String(hours).padStart(2, '0')}h`;
  if (hours > 0) return `${hours}h ${String(minutes).padStart(2, '0')}m`;
  if (minutes > 0) return `${minutes}m ${String(remainder).padStart(2, '0')}s`;
  return `${remainder}s`;
}

@Component({
  selector: 'app-root',
  imports: [RouterLink, RouterLinkActive, RouterOutlet],
  templateUrl: './app.html',
  styleUrl: './app.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class App {
  readonly apiHealth = inject(ApiHealthService);
  /** Identity, profiles, counters, beans, log level, and uptime; empty without data. */
  readonly backendLabel = computed(() => {
    const parts: string[] = [];
    const application = this.apiHealth.applicationLabel();
    const profiles = this.apiHealth.activeProfiles();
    const requests = this.apiHealth.requestCount();
    const uptime = this.apiHealth.uptimeSeconds();
    if (application) parts.push(application);
    if (profiles) parts.push(profiles);
    if (requests !== null) parts.push(`${requests} peticiones`);
    const events = this.apiHealth.eventCount();
    if (events !== null) parts.push(`${events} eventos`);
    const jobs = this.apiHealth.jobCount();
    const executions = this.apiHealth.jobExecutions();
    if (jobs !== null && jobs > 0 && executions !== null) {
      parts.push(`${executions} ejecuciones`);
    }
    const beans = this.apiHealth.beanCount();
    if (beans !== null) parts.push(`${beans} beans`);
    const logLevel = this.apiHealth.rootLogLevel();
    if (logLevel !== null) parts.push(`log ${logLevel}`);
    const conditions = this.apiHealth.conditions();
    if (conditions !== null && conditions.positive + conditions.negative > 0) {
      parts.push(`${conditions.positive}/${conditions.positive + conditions.negative} reglas`);
    }
    const sources = this.apiHealth.propertySources();
    if (sources !== null) {
      parts.push(`${sources.properties} propiedades en ${sources.sources} fuentes`);
    }
    const caches = this.apiHealth.caches();
    if (caches !== null) {
      const label =
        caches.entries === 1 ? '1 entrada en caché' : `${caches.entries} entradas en caché`;
      parts.push(
        caches.hitRatio === null
          ? label
          : `${label} · ${Math.round(caches.hitRatio * 100)}% aciertos`,
      );
    }
    if (uptime !== null) parts.push(formatUptime(uptime));
    return parts.join(' · ');
  });
  /** Outcome of the last manual reload: what changed, or why it failed. */
  readonly refreshLabel = computed(() => {
    const error = this.apiHealth.refreshError();
    if (error) return `Recarga fallida: ${error}`;
    const refresh = this.apiHealth.lastRefresh();
    if (!refresh) return null;
    const properties =
      refresh.changedKeys.length === 1
        ? '1 propiedad'
        : `${refresh.changedKeys.length} propiedades`;
    const parts: string[] = [];
    if (refresh.changedKeys.length === 0) {
      parts.push('Configuración recargada sin cambios');
    } else {
      parts.push(`Configuración recargada: ${properties}`);
      if (refresh.profilesChanged) parts.push('perfiles actualizados');
    }
    if (refresh.rebound.length > 0) {
      parts.push(`${refresh.rebound.length} re-bindeados`);
    }
    if (refresh.failedRebinds > 0) {
      parts.push(`${refresh.failedRebinds} sin re-bindear`);
    }
    return parts.join(' · ');
  });
  /** Whether the QR panel is on screen; it starts closed. */
  readonly qrOpen = signal(false);
  /** Whether the configuration panel is on screen; it starts closed. */
  readonly configOpen = signal(false);
  /** Whether the log panel is on screen; it starts closed. */
  readonly logOpen = signal(false);
  /** Whether the requests panel is on screen; it starts closed. */
  readonly exchangesOpen = signal(false);
  /** Whether the endpoints panel is on screen; it starts closed. */
  readonly endpointsOpen = signal(false);
  /** Whether the startup panel is on screen; it starts closed. */
  readonly startupOpen = signal(false);
  /** Whether the timeline was read already this session. */
  private readonly startupRead = signal(false);
  /** Whether the route table panel is on screen; it starts closed. */
  readonly mappingsOpen = signal(false);
  /**
   * Which publisher the panel is showing.
   *
   * The filter travels to the backend as `?origin=`, so the panel exercises the
   * same query a client would use instead of hiding rows locally.
   */
  readonly mappingOrigin = signal<MappingOriginFilter>('all');
  /** Whether the tasks panel is on screen; it starts closed. */
  readonly jobsOpen = signal(false);
  /** Whether the configuration panel finished its first read. */
  readonly configLoaded = signal(false);
  /** Bumped whenever the backend may draw a different address. */
  private readonly qrReload = signal(0);
  /**
   * Source of the image drawn by `GET /actuator/qr`.
   *
   * The token changes on every open and after every reload, so the browser asks
   * the backend again instead of showing a cached symbol.
   */
  readonly qrImage = computed(
    () => `${this.apiHealth.actuatorBaseUrl}/actuator/qr?t=${this.qrReload()}`,
  );
  /** Raster rendering of the same symbol, for printing or a design tool. */
  readonly qrPngImage = computed(
    () => `${this.apiHealth.actuatorBaseUrl}/actuator/qr?format=png&t=${this.qrReload()}`,
  );

  /**
   * Shows or hides the panel, asking the backend for the symbol when it opens.
   *
   * The `<img>` needs nothing else, but the JSON variant names the address it
   * encodes and distinguishes an older backend from an unreachable one.
   */
  toggleQr(): void {
    const open = !this.qrOpen();
    this.qrOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      this.qrReload.update((token) => token + 1);
      this.apiHealth.loadQrCode().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
    }
  }

  /** Closes the panel, used by its close button and the Escape key. */
  closeQr(): void {
    this.qrOpen.set(false);
  }

  /**
   * Shows or hides the configuration panel, reading it when it opens.
   *
   * The panel shows what `/actuator/env` and `/actuator/configprops` report when
   * it appears, and a reload can change both, so every open reads again.
   */
  toggleConfig(): void {
    const open = !this.configOpen();
    this.configOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      this.apiHealth
        .loadConfiguration()
        .pipe(takeUntilDestroyed(this.destroyRef))
        .subscribe({
          next: () => this.configLoaded.set(true),
          // A backend without either endpoint still gets the panel; it explains
          // what it could not read instead of staying silent.
          error: () => this.configLoaded.set(true),
        });
    }
  }

  /** Closes the configuration panel. */
  closeConfig(): void {
    this.configOpen.set(false);
  }

  /**
   * Shows or hides the log panel, reading the tail of the file when it opens.
   *
   * The footer summary already knows whether the backend has a file; the open
   * read fetches the lines themselves, so a backend without `logging.file.name`
   * explains it instead of showing an empty box.
   */
  toggleLog(): void {
    const open = !this.logOpen();
    this.logOpen.set(open);
    if (open) {
      // The four panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      this.apiHealth.loadLogFile().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
    }
  }

  /** Closes the log panel. */
  closeLog(): void {
    this.logOpen.set(false);
  }

  /**
   * Shows or hides the requests panel, reading the record when it opens.
   *
   * Every open reads again: the point of the panel is the last requests, and the
   * answer is bounded by `limit`.
   */
  toggleExchanges(): void {
    const open = !this.exchangesOpen();
    this.exchangesOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      this.apiHealth.loadExchanges().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
    }
  }

  /** Closes the requests panel. */
  closeExchanges(): void {
    this.exchangesOpen.set(false);
  }

  /** Reads the record again, without closing and reopening the panel. */
  reloadExchanges(): void {
    this.apiHealth.loadExchanges().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /**
   * Shows or hides the endpoints panel, reading the index when it opens.
   *
   * The index is a discovery document, not a live reading: it changes only when
   * the backend is reconfigured, so reading it when the panel opens is enough.
   */
  toggleEndpoints(): void {
    const open = !this.endpointsOpen();
    this.endpointsOpen.set(open);
    if (open) {
      // The five panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      this.apiHealth.loadEndpoints().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
    }
  }

  /** Closes the endpoints panel. */
  closeEndpoints(): void {
    this.endpointsOpen.set(false);
  }

  /** Reads the index again, without closing and reopening the panel. */
  reloadEndpoints(): void {
    this.apiHealth.loadEndpoints().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /**
   * Shows or hides the startup panel.
   *
   * A startup timeline is a fact about the past, so it is read once per session:
   * opening the panel again shows what was already read instead of asking the
   * backend the same question. Its button can read it again on purpose.
   */
  toggleStartup(): void {
    const open = !this.startupOpen();
    this.startupOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.mappingsOpen.set(false);
      this.jobsOpen.set(false);
      if (!this.startupRead()) {
        this.startupRead.set(true);
        this.apiHealth.loadStartup().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
      }
    }
  }

  /** Closes the startup panel. */
  closeStartup(): void {
    this.startupOpen.set(false);
  }

  /** Reads the timeline again, on purpose. */
  reloadStartup(): void {
    this.apiHealth.loadStartup().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /**
   * Shows or hides the tasks panel, reading the scheduler's counters when it opens.
   *
   * The board changes with every run, so it is read on each open and with its
   * button, like the requests panel.
   */
  toggleJobs(): void {
    const open = !this.jobsOpen();
    this.jobsOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.mappingsOpen.set(false);
      this.apiHealth.loadJobsBoard().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
    }
  }

  /** Closes the tasks panel. */
  closeJobs(): void {
    this.jobsOpen.set(false);
  }

  /** Reads the board again, without closing and reopening the panel. */
  reloadJobs(): void {
    this.apiHealth.loadJobsBoard().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /** Header of the tasks panel: how many jobs there are and how they behave. */
  readonly jobsSummary = computed(() => {
    if (this.apiHealth.jobsBoardAvailable() === false) {
      return 'El backend no publica /actuator/jobs: revisa su exposición';
    }
    const board = this.apiHealth.jobsBoard();
    if (board === null) {
      return this.apiHealth.loadingJobsBoard() ? 'Leyendo /actuator/jobs…' : 'Sin tareas';
    }
    const parts = [
      `${board.jobs.length} ${board.jobs.length === 1 ? 'tarea' : 'tareas'}`,
      `${board.executions} ejecuciones`,
    ];
    const scheduled = board.jobs.filter((job) => job.timing === 'cron').length;
    if (scheduled > 0) {
      parts.push(`${scheduled} en el calendario`);
    }
    const moved = board.jobs.filter((job) => job.overridden).length;
    if (moved > 0) {
      parts.push(`${moved} ${moved === 1 ? 'reprogramada' : 'reprogramadas'} por configuración`);
    }
    const retried = board.jobs.filter((job) => job.attempts > 1).length;
    if (retried > 0) {
      parts.push(`${retried} con reintentos`);
    }
    const limited = board.jobs.filter((job) => job.timeout !== '').length;
    if (limited > 0) {
      parts.push(`${limited} con límite por intento`);
    }
    const parked = board.jobs.filter((job) => job.state === 'paused').length;
    if (parked > 0) {
      parts.push(`${parked} en pausa`);
    }
    if (board.failures > 0) {
      parts.push(`${board.failures} fallos`);
    }
    return parts.join(' · ');
  });

  /** What the `×N` chip explains when the pointer rests on it. */
  retryTitle(row: { attempts: number; backoff: string; timeout: string }): string {
    const attempts = `${row.attempts} intentos`;
    const wait = row.backoff
      ? `espera ${row.backoff} antes del siguiente`
      : 'sin espera entre ellos';
    const limit = row.timeout ? `, cada intento se corta a los ${row.timeout}` : '';
    return `${attempts}, ${wait}${limit}`;
  }

  /** What the row's executions answer when the pointer rests on them. */
  runsTitle(row: { lastRuns: string; running: boolean }): string {
    const header = row.running ? 'Una ejecución en curso\n' : '';
    return row.lastRuns.length > 0
      ? `${header}Últimas ejecuciones:\n${row.lastRuns}`
      : `${header}Sin ejecuciones registradas`;
  }

  /**
   * What a probe chip explains when the pointer rests on it.
   *
   * The chip is a name and a colour because the footer is a summary; the sentence
   * says what the probe asked and, when it answered no, which components failed —
   * which is the whole reason the backend groups its indicators.
   */
  /**
   * Tooltip of the counter in the footer: the labels the HTTP metric carries, so a
   * reader learns that a read can be narrowed by tag without opening the docs. An
   * untagged counter — an older backend — has nothing to say and answers `''`.
   */
  readonly requestTagsTitle = computed(() => {
    const tags = this.apiHealth.requestTags();
    if (tags.length === 0) {
      return '';
    }
    return (
      `El contador de peticiones se etiqueta por ${tags.join(', ')}: ` +
      '`?tag=key:value` acota la lectura'
    );
  });

  probeTitle(probe: HealthGroupProbeReport): string {
    const group = `Sonda ${probe.name}`;
    if (probe.status === 'UP') {
      return `${group}: sana`;
    }
    if (probe.status === 'UNKNOWN') {
      return `${group}: sin respuesta — el sondeo no obtuvo un informe de salud`;
    }
    const failing =
      probe.failing.length > 0 ? probe.failing.join('; ') : 'sin componentes que detallen el fallo';
    return `${group}: no sana — ${failing}`;
  }

  /** What the limit chip explains when the pointer rests on it. */
  timeoutTitle(row: { timeout: string }): string {
    return row.timeout
      ? `Cada intento se corta a los ${row.timeout}: un intento que los supere cuenta como fallo`
      : '';
  }

  /**
   * Runs, parks, or resumes one job through the backend.
   *
   * The service re-reads the board as part of the call, so the table shows the
   * state that followed the action and the status line says what the scheduler
   * answered.
   */
  controlJob(name: string, action: JobAction): void {
    this.apiHealth.controlJob(name, action).pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /** Whether the row's control button is the one in flight. */
  isControlling(name: string, action: JobAction): boolean {
    return this.apiHealth.controllingJob() === `${name}/${action}`;
  }

  /** One row per job, with the cadence a reader compares. */
  readonly jobRows = computed(() =>
    (this.apiHealth.jobsBoard()?.jobs ?? []).map((job) => ({
      name: job.name,
      cadence: job.cadence,
      // The panel marks a cadence a deployment moved: the same row with and
      // without the chip is the difference between the code and the deployment.
      overridden: job.overridden,
      attempts: job.attempts,
      backoff: job.backoff,
      // The limit is per attempt, and a row without one says nothing about it.
      timeout: job.timeout,
      // An attempt in flight is the difference between «this job is working» and
      // «this job is idle», which is the question a row of a board answers.
      running: job.running,
      lastRuns: job.lastRuns,
      // A cron row shows the hour it runs next, which is the question a calendar
      // job raises; the fixed timings leave it empty because their next run
      // depends on the previous one.
      nextRun: job.nextRun ?? '—',
      state: job.state,
      // A parked job is not a broken one: the row says which of the two states it
      // is in, because the buttons below are the way back.
      parked: job.state === 'paused',
      executions: `${job.executions}${job.failures > 0 ? ` (${job.failures} fallos)` : ''}`,
      lastError: job.lastError ?? '',
    })),
  );

  /**
   * Shows or hides the route table, reading it when it opens.
   *
   * The table changes when the backend is reconfigured (a reload can bind new
   * controllers) or when the panel's filter changes, so every open reads again
   * with the filter in effect.
   */
  toggleMappings(): void {
    const open = !this.mappingsOpen();
    this.mappingsOpen.set(open);
    if (open) {
      // The panels share the bottom of the screen, so only one is open.
      this.configOpen.set(false);
      this.qrOpen.set(false);
      this.logOpen.set(false);
      this.exchangesOpen.set(false);
      this.endpointsOpen.set(false);
      this.startupOpen.set(false);
      this.jobsOpen.set(false);
      this.apiHealth
        .loadMappings(this.mappingOrigin())
        .pipe(takeUntilDestroyed(this.destroyRef))
        .subscribe();
    }
  }

  /** Closes the route table. */
  closeMappings(): void {
    this.mappingsOpen.set(false);
  }

  /** Reads the table again, without closing and reopening the panel. */
  reloadMappings(): void {
    this.apiHealth
      .loadMappings(this.mappingOrigin())
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe();
  }

  /** Asks the backend for one publisher only; `all` asks for every row. */
  filterMappings(origin: MappingOriginFilter): void {
    this.mappingOrigin.set(origin);
    this.reloadMappings();
  }

  /** Header of the route table: how many paths, and who publishes them. */
  readonly mappingsSummary = computed(() => {
    if (this.apiHealth.mappingsAvailable() === false) {
      return 'El backend no publica /actuator/mappings: revisa su exposición o su versión';
    }
    const report = this.apiHealth.mappings();
    if (report === null) {
      return this.apiHealth.loadingMappings() ? 'Leyendo /actuator/mappings…' : 'Sin rutas';
    }
    const { application, actuator } = report.routesByOrigin;
    const parts = [
      `${report.paths} ${report.paths === 1 ? 'ruta' : 'rutas'}`,
      `${report.total} métodos`,
      `${application} de la aplicación`,
      `${actuator} del actuator`,
      `base ${report.basePath}`,
    ];
    if (report.origin !== null) {
      // The filter is the backend's, so saying which one it applied is part of
      // reading the document honestly: the totals above are of both publishers.
      parts.push(`filtrado por ${report.origin} (${report.returned} filas)`);
    }
    return parts.join(' · ');
  });

  /** One row per path and publisher, as the table shows them. */
  readonly mappingRows = computed(() =>
    (this.apiHealth.mappings()?.mappings ?? []).map((row) => ({
      path: row.path,
      methods: row.methods.join(', '),
      // A row answers the question "who published this?", so the label is the
      // endpoint id for the framework and `app` for the application's own routes.
      publisher: row.origin === 'application' ? 'app' : (row.endpoint ?? 'actuator'),
      origin: row.origin,
    })),
  );

  /** Header of the startup panel: how much was recorded and where it went. */
  readonly startupSummary = computed(() => {
    if (this.apiHealth.startupAvailable() === false) {
      return 'El backend arrancó sin grabar su arranque: activa `with_startup_recording`';
    }
    const report = this.apiHealth.startup();
    if (report === null) {
      return this.apiHealth.loadingStartup() ? 'Leyendo /actuator/startup…' : 'Sin línea de tiempo';
    }
    const parts = [
      `${report.recorded} ${report.recorded === 1 ? 'paso' : 'pasos'}`,
      `${report.totalDurationMillis.toFixed(2)} ms grabados`,
      report.startedAt.slice(11, 19),
    ];
    if (report.dropped > 0) {
      parts.push(`${report.dropped} descartados`);
    }
    const slowest = this.slowestStartupStep();
    if (slowest !== null) {
      parts.push(`el más lento: ${slowest.name}`);
    }
    return parts.join(' · ');
  });

  /** The step that took longest, which is the one worth looking at first. */
  private readonly slowestStartupStep = computed(() => {
    const steps = this.apiHealth.startup()?.steps ?? [];
    return steps.reduce<{ name: string; durationMicros: number } | null>(
      (slowest, step) =>
        slowest === null || step.durationMicros > slowest.durationMicros ? step : slowest,
      null,
    );
  });

  /** One row per step, with its share of the recorded time. */
  readonly startupRows = computed(() => {
    const report = this.apiHealth.startup();
    if (report === null) {
      return [];
    }
    const total = report.totalDurationMicros || 1;
    return report.steps.map((step) => ({
      name: step.name,
      // The share is of the recorded time, not of the wall clock: it answers
      // "where did the measured startup go", which is what a reader can act on.
      share: `${Math.round((step.durationMicros / total) * 100)} %`,
      duration: `${step.durationMillis.toFixed(2)} ms`,
      details: Object.entries(step.details)
        .map(([key, value]) => `${key}=${value}`)
        .join(' · '),
    }));
  });

  /** Header of the endpoints panel: how much of the backend is published. */
  readonly endpointsSummary = computed(() => {
    if (this.apiHealth.endpointsAvailable() === false) {
      return 'El backend no responde en /actuator: su base-path está movido';
    }
    const report = this.apiHealth.endpoints();
    if (report === null) {
      return this.apiHealth.loadingEndpoints()
        ? 'Leyendo el índice de endpoints…'
        : 'Sin índice de endpoints';
    }
    const parts = [`${report.exposed} de ${report.total} endpoints`, `base ${report.basePath}`];
    const { include, exclude } = report.exposure;
    if (include !== null) {
      parts.push(`include ${include}`);
    }
    if (exclude !== null) {
      parts.push(`exclude ${exclude}`);
    }
    return parts.join(' · ');
  });

  /** One row per endpoint, as the table shows them. */
  readonly endpointRows = computed(() =>
    (this.apiHealth.endpoints()?.endpoints ?? []).map((endpoint) => ({
      id: endpoint.id,
      path: endpoint.path,
      methods: endpoint.methods,
      description: endpoint.description,
      enabled: endpoint.enabled,
    })),
  );

  /** Header of the requests panel: how many were served, how they went. */
  readonly exchangesSummary = computed(() => {
    if (this.apiHealth.exchangesAvailable() === false) {
      return 'El backend no graba peticiones: activa `with_exchange_recording`';
    }
    const report = this.apiHealth.exchanges();
    if (report === null) {
      return this.apiHealth.loadingExchanges()
        ? 'Leyendo /actuator/httpexchanges…'
        : 'Sin peticiones';
    }
    const parts = [
      `${report.returned} de ${report.recorded} peticiones`,
      report.capacity + ' en memoria',
    ];
    if (report.errors > 0) {
      parts.push(`${report.errors} ${report.errors === 1 ? 'error' : 'errores'}`);
    }
    if (report.dropped > 0) {
      parts.push(`${report.dropped} descartadas`);
    }
    return parts.join(' · ');
  });

  /** One row per exchange, as the table shows them. */
  readonly exchangeRows = computed(() =>
    (this.apiHealth.exchanges()?.exchanges ?? []).map((exchange) => ({
      method: exchange.method,
      uri: exchange.uri,
      status: exchange.status,
      error: exchange.error,
      // Two decimals are what a chart of a request wants; the exact micro
      // seconds stay in the payload for anything that needs them.
      duration: `${exchange.durationMillis.toFixed(2)} ms`,
      timestamp: exchange.timestamp.slice(11, 23),
    })),
  );

  /** Header of the log panel: where the lines come from and how many there are. */
  readonly logSummary = computed(() => {
    const report = this.apiHealth.logFile();
    if (this.apiHealth.logFileAvailable() === false) {
      return 'El backend no escribe archivo de log: activa `logging.file.name`';
    }
    if (report === null) {
      return this.apiHealth.readingLogFile() ? 'Leyendo /actuator/logfile…' : 'Sin líneas todavía';
    }
    const parts = [`${report.returned} de ${report.lines} líneas`, report.path];
    if (report.truncated) {
      parts.push('solo la cola');
    }
    return parts.join(' · ');
  });

  /** The tail as it arrives, one line per row. */
  readonly logLines = computed(() => {
    const content = this.apiHealth.logFile()?.content ?? '';
    const lines = content.split('\n');
    // A file ends with a newline; the empty slot after it is not a line.
    if (lines.length > 0 && lines[lines.length - 1] === '') {
      lines.pop();
    }
    return lines;
  });

  /** Header of the configuration panel: where the values come from. */
  readonly configSummary = computed(() => {
    const sources = this.apiHealth.sources();
    const prefixes = this.apiHealth.boundPrefixes();
    if (!this.configLoaded()) {
      return 'Leyendo /actuator/env y /actuator/configprops…';
    }
    const values = sources.reduce((total, source) => total + source.properties.length, 0);
    if (values === 0 && prefixes.length === 0) {
      return 'El backend no expone configuración en el actuator';
    }
    const parts = [`${values} ${values === 1 ? 'valor' : 'valores'} en ${sources.length} fuentes`];
    if (prefixes.length > 0) {
      parts.push(`${prefixes.length} ${prefixes.length === 1 ? 'prefijo' : 'prefijos'} enlazados`);
    }
    const profiles = this.apiHealth.environmentProfiles();
    if (profiles.length > 0) {
      parts.push(`perfiles [${profiles.join(', ')}]`);
    }
    return parts.join(' · ');
  });

  /** What the panel says about the symbol: the address, or why there is none. */
  readonly qrStatus = computed(() => {
    if (this.apiHealth.qrAvailable() === false) {
      return 'El backend no expone /actuator/qr';
    }
    return this.apiHealth.qrTarget();
  });

  private readonly destroyRef = inject(DestroyRef);

  constructor() {
    this.apiHealth.startPolling(this.destroyRef);
  }

  /**
   * Empties the backend caches through the actuator.
   *
   * A successful clear re-polls immediately (the service does it), so the footer
   * counters reset on screen right away.
   */
  clearCache(): void {
    this.apiHealth.clearCaches().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  /** Outcome of the last clear, or why it failed; `null` before the first one. */
  get cacheClearLabel(): string | null {
    return this.apiHealth.cacheClearStatus();
  }

  /** Reloads the backend configuration without restarting it. */
  reloadConfiguration(): void {
    this.apiHealth
      .refreshConfiguration()
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe((refresh) => {
        // A reloaded `server.address` changes the symbol, so the panel refetches.
        if (refresh) this.qrReload.update((token) => token + 1);
      });
  }

  /** Reads the log tail again, without waiting for the 30 s poll. */
  reloadLog(): void {
    this.apiHealth.loadLogFile().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
  }

  get healthLabel(): string {
    switch (this.apiHealth.state()) {
      case 'online':
        return 'API conectada';
      case 'degraded':
        return 'API con problemas';
      case 'offline':
        return 'API sin conexión';
      default:
        return 'Conectando API';
    }
  }
}
