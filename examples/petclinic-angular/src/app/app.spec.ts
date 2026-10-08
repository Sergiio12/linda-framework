import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { computed, signal } from '@angular/core';
import { Observable, of } from 'rxjs';
import { App, formatUptime } from './app';
import { ApiHealthService, ApiHealthState, JobAction } from './core/api-health.service';

const applicationName = signal<string | null>('petclinic-rust');
const applicationVersion = signal<string | null>('0.1.0');
const requestCount = signal<number | null>(42);
const requestTags = signal<string[]>([]);
const activeProfiles = signal<string | null>('dev');
const uptimeSeconds = signal<number | null>(125);
const eventCount = signal<number | null>(3);
const jobCount = signal<number | null>(2);
const jobExecutions = signal<number | null>(12);
const beanCount = signal<number | null>(7);
const rootLogLevel = signal<string | null>('INFO');
const conditions = signal<{ positive: number; negative: number } | null>({
  positive: 3,
  negative: 1,
});
const propertySources = signal<{ sources: number; properties: number } | null>({
  sources: 3,
  properties: 8,
});
const refreshing = signal(false);
const lastRefresh = signal<{
  changedKeys: string[];
  profilesChanged: boolean;
  rebound: string[];
  failedRebinds: number;
} | null>(null);
const refreshError = signal<string | null>(null);
const qrTarget = signal<string | null>(null);
const qrAvailable = signal<boolean | null>(null);
const sources = signal<
  { name: string; properties: { key: string; value: string; origin: string }[] }[]
>([]);
const boundPrefixes = signal<
  { prefix: string; type: string; properties: { key: string; value: string }[] }[]
>([]);
const environmentProfiles = signal<string[]>([]);
const caches = signal<{ caches: number; entries: number; hitRatio: number | null } | null>(null);
const clearingCaches = signal(false);
const cacheClearStatus = signal<string | null>(null);
const startup = signal<{
  capacity: number;
  recorded: number;
  dropped: number;
  startedAt: string;
  startedAtMillis: number;
  totalDurationMicros: number;
  totalDurationMillis: number;
  returned: number;
  steps: {
    index: number;
    name: string;
    timestamp: string;
    timestampMillis: number;
    durationMicros: number;
    durationMillis: number;
    timeTaken: string;
    details: Record<string, string>;
  }[];
} | null>(null);
const startupAvailable = signal<boolean | null>(null);
const loadingStartup = signal(false);
const mappings = signal<{
  basePath: string;
  total: number;
  paths: number;
  returned: number;
  routesByOrigin: { application: number; actuator: number };
  origin: string | null;
  mappings: {
    path: string;
    methods: string[];
    origin: 'application' | 'actuator';
    endpoint: string | null;
  }[];
} | null>(null);
const mappingsAvailable = signal<boolean | null>(null);
const loadingMappings = signal(false);
const jobsBoard = signal<{
  jobs: {
    name: string;
    timing: string;
    cadence: string;
    overridden: boolean;
    attempts: number;
    backoff: string;
    timeout: string;
    running: boolean;
    lastRuns: string;
    state: string;
    executions: number;
    failures: number;
    lastError: string | null;
    nextRun: string | null;
  }[];
  executions: number;
  failures: number;
} | null>(null);
const jobsBoardAvailable = signal<boolean | null>(null);
const loadingJobsBoard = signal(false);
const controllingJob = signal<string | null>(null);
const jobControlStatus = signal<string | null>(null);
const endpoints = signal<{
  basePath: string;
  exposed: number;
  total: number;
  exposure: { include: string | null; exclude: string | null };
  endpoints: {
    id: string;
    path: string;
    href: string;
    methods: string;
    enabled: boolean;
    description: string;
  }[];
} | null>(null);
const endpointsAvailable = signal<boolean | null>(null);
const loadingEndpoints = signal(false);
const exchanges = signal<{
  capacity: number;
  recorded: number;
  dropped: number;
  errors: number;
  successes: number;
  returned: number;
  exchanges: {
    timestamp: string;
    timestampMillis: number;
    method: string;
    uri: string;
    status: number;
    error: boolean;
    timeTaken: string;
    durationMillis: number;
    durationMicros: number;
    requestHeaders: { name: string; value: string }[];
    responseHeaders: { name: string; value: string }[];
  }[];
} | null>(null);
const exchangesAvailable = signal<boolean | null>(null);
const loadingExchanges = signal(false);
const logFile = signal<{
  path: string;
  size: number;
  lines: number;
  returned: number;
  truncated: boolean;
  content: string;
} | null>(null);
const logFileAvailable = signal<boolean | null>(null);
const readingLogFile = signal(false);
const healthGroups = signal<
  { name: string; status: 'UP' | 'DOWN' | 'UNKNOWN'; failing: string[] }[]
>([]);
const healthGroupsAvailable = signal<boolean | null>(null);

const healthStub = {
  state: signal<ApiHealthState>('online'),
  applicationName,
  applicationVersion,
  requestCount,
  requestTags,
  activeProfiles,
  uptimeSeconds,
  eventCount,
  jobCount,
  jobExecutions,
  beanCount,
  rootLogLevel,
  conditions,
  propertySources,
  refreshing,
  lastRefresh,
  refreshError,
  qrTarget,
  qrAvailable,
  sources,
  boundPrefixes,
  environmentProfiles,
  caches,
  clearingCaches,
  cacheClearStatus,
  logFile,
  logFileAvailable,
  readingLogFile,
  healthGroups,
  healthGroupsAvailable,
  exchanges,
  exchangesAvailable,
  loadingExchanges,
  endpoints,
  endpointsAvailable,
  loadingEndpoints,
  startup,
  startupAvailable,
  loadingStartup,
  mappings,
  mappingsAvailable,
  loadingMappings,
  jobsBoard,
  jobsBoardAvailable,
  loadingJobsBoard,
  controllingJob,
  jobControlStatus,
  actuatorBaseUrl: '',
  loadQrCode: vi.fn(() => of(null)),
  loadLogFile: vi.fn(() => of(null)),
  loadExchanges: vi.fn(() => of(null)),
  loadEndpoints: vi.fn(() => of(null)),
  loadStartup: vi.fn(() => of(null)),
  loadMappings: vi.fn(() => of(null)),
  loadJobsBoard: vi.fn(() => of(null)),
  // The control call answers with the board read behind it, so the mock is typed
  // for what the method really returns rather than for the empty `null`.
  controlJob: vi.fn<(name: string, action: JobAction) => Observable<unknown>>(() => of(null)),
  loadConfiguration: vi.fn(() => of(true)),
  clearCaches: vi.fn(() => of(1)),
  refreshConfiguration: vi.fn(() => of(null)),
  applicationLabel: computed(() => {
    const name = applicationName();
    const version = applicationVersion();
    if (name && version) return `${name} ${version}`;
    return name ?? version;
  }),
  startPolling: vi.fn(),
};

describe('App', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [App],
      providers: [provideRouter([]), { provide: ApiHealthService, useValue: healthStub }],
    }).compileComponents();
  });

  beforeEach(() => {
    applicationName.set('petclinic-rust');
    applicationVersion.set('0.1.0');
    requestCount.set(42);
    requestTags.set([]);
    activeProfiles.set('dev');
    uptimeSeconds.set(125);
    eventCount.set(3);
    jobCount.set(2);
    jobExecutions.set(12);
    beanCount.set(7);
    rootLogLevel.set('INFO');
    conditions.set({ positive: 3, negative: 1 });
    propertySources.set({ sources: 3, properties: 8 });
    refreshing.set(false);
    lastRefresh.set(null);
    refreshError.set(null);
    qrTarget.set(null);
    qrAvailable.set(null);
    sources.set([]);
    boundPrefixes.set([]);
    environmentProfiles.set([]);
    caches.set(null);
    clearingCaches.set(false);
    cacheClearStatus.set(null);
    logFile.set(null);
    logFileAvailable.set(null);
    readingLogFile.set(false);
    exchanges.set(null);
    exchangesAvailable.set(null);
    loadingExchanges.set(false);
    endpoints.set(null);
    endpointsAvailable.set(null);
    loadingEndpoints.set(false);
    startup.set(null);
    startupAvailable.set(null);
    loadingStartup.set(false);
    mappings.set(null);
    mappingsAvailable.set(null);
    healthGroups.set([]);
    healthGroupsAvailable.set(null);
    loadingMappings.set(false);
    jobsBoard.set(null);
    jobsBoardAvailable.set(null);
    controllingJob.set(null);
    jobControlStatus.set(null);
    loadingJobsBoard.set(false);
    vi.clearAllMocks();
  });

  it('opens the startup panel, reads the timeline once and shows where the time went', () => {
    startupAvailable.set(true);
    startup.set({
      capacity: 32,
      recorded: 3,
      dropped: 0,
      startedAt: '2026-10-08T07:31:40.000Z',
      startedAtMillis: 1_759_908_700_000,
      totalDurationMicros: 12_000,
      totalDurationMillis: 12,
      returned: 3,
      steps: [
        {
          index: 0,
          name: 'environment',
          timestamp: '2026-10-08T07:31:40.010Z',
          timestampMillis: 1_759_908_700_010,
          durationMicros: 2_000,
          durationMillis: 2,
          timeTaken: 'PT0.002S',
          details: { profiles: 'dev' },
        },
        {
          index: 1,
          name: 'database',
          timestamp: '2026-10-08T07:31:40.020Z',
          timestampMillis: 1_759_908_700_020,
          durationMicros: 9_000,
          durationMillis: 9,
          timeTaken: 'PT0.009S',
          details: { engine: 'sqlite', url: 'sqlite://petclinic.db?mode=rwc' },
        },
        {
          index: 2,
          name: 'http',
          timestamp: '2026-10-08T07:31:40.030Z',
          timestampMillis: 1_759_908_700_030,
          durationMicros: 1_000,
          durationMillis: 1,
          timeTaken: 'PT0.001S',
          details: { endpoints: '17' },
        },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.startup-toggle') as HTMLButtonElement;
    expect(html.querySelector('#backend-startup')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadStartup).toHaveBeenCalledTimes(1);
    expect(toggle.textContent).toContain('Ocultar arranque');
    const summary = html.querySelector('#backend-startup .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('3 pasos');
    expect(summary.textContent).toContain('12.00 ms grabados');
    expect(summary.textContent).toContain('07:31:40');
    // The slowest step is named in the header: it is the one worth looking at.
    expect(summary.textContent).toContain('el más lento: database');

    const rows = Array.from(html.querySelectorAll('.startup-table tbody tr'));
    expect(rows.length).toBe(3);
    expect(rows[0].textContent).toContain('environment');
    expect(rows[1].textContent).toContain('9.00 ms');
    expect(rows[1].textContent).toContain('75 %');
    expect(rows[1].textContent).toContain('engine=sqlite');
    expect(rows[2].textContent).toContain('endpoints=17');

    // Closing and opening again shows what was read: the timeline already
    // happened, so the panel does not ask the backend the same question twice.
    toggle.click();
    fixture.detectChanges();
    toggle.click();
    fixture.detectChanges();
    expect(healthStub.loadStartup).toHaveBeenCalledTimes(1);
  });

  it('explains a backend that does not record its startup', () => {
    startupAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.startup-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.startup-table')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('with_startup_recording(32)');
    const summary = html.querySelector('#backend-startup .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('sin grabar su arranque');
  });

  it('opens the tasks panel and shows a cron cadence with its next run', () => {
    jobsBoardAvailable.set(true);
    jobsBoard.set({
      executions: 12,
      failures: 1,
      jobs: [
        {
          name: 'heartbeat',
          timing: 'fixedRate',
          cadence: '30s',
          overridden: true,
          attempts: 1,
          backoff: '',
          timeout: '',
          running: true,
          lastRuns: '06:30:00 · 1ms · ok',
          state: 'running',
          executions: 12,
          failures: 0,
          lastError: null,
          nextRun: null,
        },
        {
          name: 'morning_round',
          timing: 'cron',
          cadence: 'cron 0 30 8 * * MON-FRI @ +02:00',
          overridden: false,
          attempts: 3,
          backoff: '1m',
          timeout: '30s',
          running: false,
          lastRuns: '',
          state: 'running',
          executions: 0,
          failures: 1,
          lastError: 'the round failed',
          nextRun: '08:30:00',
        },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.jobs-toggle') as HTMLButtonElement;
    expect(html.querySelector('#backend-jobs')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadJobsBoard).toHaveBeenCalledTimes(1);
    expect(toggle.textContent).toContain('Ocultar tareas');
    const summary = html.querySelector('#backend-jobs .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('2 tareas');
    expect(summary.textContent).toContain('12 ejecuciones');
    expect(summary.textContent).toContain('1 en el calendario');
    expect(summary.textContent).toContain('1 reprogramada por configuración');
    expect(summary.textContent).toContain('1 con reintentos');
    expect(summary.textContent).toContain('1 con límite por intento');

    const rows = Array.from(html.querySelectorAll('.jobs-table tbody tr'));
    expect(rows.length).toBe(2);
    expect(rows[0].textContent).toContain('heartbeat');
    expect(rows[0].textContent).toContain('30s');
    // A cadence the deployment moved says so; the one the code registered does not.
    expect(rows[0].querySelector('.job-override')?.textContent).toContain('reprogramada');
    expect(rows[1].querySelector('.job-override')).toBeNull();
    // A job that is retried says how many attempts it gets, and the chip explains
    // the wait when the pointer rests on it; a job that is not has no chip.
    expect(rows[0].querySelector('.job-retry')).toBeNull();
    const retry = rows[1].querySelector('.job-retry') as HTMLElement;
    expect(retry.textContent).toContain('×3');
    expect(retry.getAttribute('title')).toContain('3 intentos');
    expect(retry.getAttribute('title')).toContain('1m');
    // The per-attempt limit is a chip of its own, with the explanation on it; a
    // job without one shows nothing rather than a zero.
    expect(rows[0].querySelector('.job-timeout')).toBeNull();
    const limit = rows[1].querySelector('.job-timeout') as HTMLElement;
    expect(limit.textContent).toContain('30s');
    expect(limit.getAttribute('title')).toContain('Cada intento se corta a los 30s');
    // The executions cell answers with the runs the backend remembers, and marks
    // the attempt that is in flight — a job cycling is not the same as an attempt
    // running.
    const executions = rows[0].querySelectorAll('td')[4] as HTMLElement;
    expect(executions.getAttribute('title')).toContain('Últimas ejecuciones:');
    expect(executions.getAttribute('title')).toContain('06:30:00 · 1ms · ok');
    expect(executions.querySelector('.job-running')?.textContent).toContain('en curso');
    expect(rows[1].querySelector('.job-running')).toBeNull();
    expect((rows[1].querySelectorAll('td')[4] as HTMLElement).getAttribute('title')).toContain(
      'Sin ejecuciones registradas',
    );
    // A fixed timing publishes no next run: a dash says so without inventing one.
    expect(rows[0].textContent).toContain('—');
    expect(rows[1].textContent).toContain('cron 0 30 8 * * MON-FRI @ +02:00');
    expect(rows[1].textContent).toContain('08:30:00');
    expect(rows[1].textContent).toContain('1 fallos');
    expect(rows[1].querySelector('.job-cadence--cron')).not.toBeNull();
    // Opening again reads again: the counters move with every run.
    toggle.click();
    fixture.detectChanges();
    toggle.click();
    fixture.detectChanges();
    expect(healthStub.loadJobsBoard).toHaveBeenCalledTimes(2);
  });

  it('parks a job from the panel and offers the way back', () => {
    jobsBoardAvailable.set(true);
    const row = (state: string) => ({
      name: 'heartbeat',
      timing: 'fixedRate',
      cadence: '30s',
      overridden: false,
      attempts: 1,
      backoff: '',
      timeout: '15s',
      running: false,
      lastRuns: '',
      state,
      executions: 7,
      failures: 0,
      lastError: null,
      nextRun: null,
    });
    jobsBoard.set({ executions: 7, failures: 0, jobs: [row('running')] });
    // The stub answers the way the backend does: with the job after the action,
    // and with the board read again behind it.
    healthStub.controlJob.mockImplementation((_name: string, action: string) => {
      jobControlStatus.set(action === 'pause' ? 'Tarea «heartbeat» en pausa' : null);
      jobsBoard.set({
        executions: 7,
        failures: 0,
        jobs: [row(action === 'pause' ? 'paused' : 'running')],
      });
      return of(jobsBoard());
    });

    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    (html.querySelector('.jobs-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    const buttons = () =>
      Array.from(html.querySelectorAll('#backend-jobs .job-action')).map((button) =>
        (button as HTMLButtonElement).textContent?.trim(),
      );
    expect(buttons()).toEqual(['Ejecutar', 'Pausar']);
    expect(html.querySelector('.job-state--paused')).toBeNull();

    (html.querySelectorAll('#backend-jobs .job-action')[1] as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(healthStub.controlJob).toHaveBeenCalledWith('heartbeat', 'pause');
    expect(html.querySelector('.job-control-status')?.textContent).toContain('en pausa');
    // A parked job is not a broken one: the row says which state it is in and the
    // button that remains is the way back to the cadence.
    expect(html.querySelector('.job-state--paused')?.textContent).toContain('paused');
    expect(buttons()).toEqual(['Ejecutar', 'Reanudar']);

    (html.querySelectorAll('#backend-jobs .job-action')[1] as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(healthStub.controlJob).toHaveBeenLastCalledWith('heartbeat', 'resume');
    expect(html.querySelector('.job-state--paused')).toBeNull();
    expect(buttons()).toEqual(['Ejecutar', 'Pausar']);
  });

  it('offers to run a job now without taking it out of its cadence', () => {
    jobsBoardAvailable.set(true);
    jobsBoard.set({
      executions: 3,
      failures: 0,
      jobs: [
        {
          name: 'pet_inventory',
          timing: 'fixedDelay',
          cadence: '30s',
          overridden: true,
          attempts: 3,
          backoff: '2s',
          timeout: '15s',
          running: false,
          lastRuns: '06:29:00 · 1ms · ok',
          state: 'paused',
          executions: 3,
          failures: 0,
          lastError: null,
          nextRun: null,
        },
      ],
    });
    healthStub.controlJob.mockImplementation(() => of(jobsBoard()));

    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    (html.querySelector('.jobs-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    // A parked job can still be run once: `run` leaves the state exactly as it
    // found it, which is why the same row offers both actions.
    const summary = html.querySelector('#backend-jobs .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('1 en pausa');
    (html.querySelector('#backend-jobs .job-action') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(healthStub.controlJob).toHaveBeenCalledWith('pet_inventory', 'run');
  });

  it('explains a backend that does not publish its jobs', () => {
    jobsBoardAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.jobs-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.jobs-table')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('/actuator/jobs');
    const summary = html.querySelector('#backend-jobs .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('no publica /actuator/jobs');
  });

  it('opens the route table and shows which side publishes every path', () => {
    mappingsAvailable.set(true);
    mappings.set({
      basePath: '/actuator',
      total: 32,
      paths: 27,
      returned: 27,
      routesByOrigin: { application: 7, actuator: 25 },
      origin: null,
      mappings: [
        { path: '/api/v1/pets', methods: ['GET', 'POST'], origin: 'application', endpoint: null },
        {
          path: '/actuator/health',
          methods: ['GET'],
          origin: 'actuator',
          endpoint: 'health',
        },
        {
          path: '/actuator/caches/:name',
          methods: ['DELETE'],
          origin: 'actuator',
          endpoint: 'caches',
        },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.mappings-toggle') as HTMLButtonElement;
    expect(html.querySelector('#backend-mappings')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadMappings).toHaveBeenCalledWith('all');
    expect(toggle.textContent).toContain('Ocultar rutas');
    const summary = html.querySelector('#backend-mappings .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('27 rutas');
    expect(summary.textContent).toContain('32 métodos');
    expect(summary.textContent).toContain('7 de la aplicación');
    expect(summary.textContent).toContain('25 del actuator');

    const rows = Array.from(html.querySelectorAll('.mappings-table tbody tr'));
    expect(rows.length).toBe(3);
    expect(rows[0].textContent).toContain('/api/v1/pets');
    expect(rows[0].textContent).toContain('GET, POST');
    expect(rows[0].textContent).toContain('app');
    expect(rows[1].textContent).toContain('health');
    // A parameterized route keeps its `:name`, so the table shows the path the
    // router registered instead of the one a client would build.
    expect(rows[2].textContent).toContain('/actuator/caches/:name');
    expect(rows[2].querySelector('.mapping-origin--app')).toBeNull();
  });

  it('asks the backend for one publisher when the filter changes', () => {
    mappingsAvailable.set(true);
    mappings.set({
      basePath: '/actuator',
      total: 32,
      paths: 27,
      returned: 3,
      routesByOrigin: { application: 7, actuator: 25 },
      origin: 'application',
      mappings: [
        { path: '/api/v1/pets', methods: ['GET', 'POST'], origin: 'application', endpoint: null },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    (html.querySelector('.mappings-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    const filters = Array.from(
      html.querySelectorAll('.mappings-filter button'),
    ) as HTMLButtonElement[];
    const actuatorFilter = filters.find((button) => button.textContent.includes('Actuator'));
    expect(actuatorFilter).toBeDefined();
    actuatorFilter?.click();
    fixture.detectChanges();

    // The filter is the backend's `?origin=` query, not a local hide.
    expect(healthStub.loadMappings).toHaveBeenLastCalledWith('actuator');
    const summary = html.querySelector('#backend-mappings .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('filtrado por application');
    expect(summary.textContent).toContain('3 filas');
    expect(actuatorFilter?.getAttribute('aria-pressed')).toBe('true');
  });

  it('explains a backend that does not publish its route table', () => {
    mappingsAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.mappings-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.mappings-table')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('/actuator/mappings');
    expect(empty.textContent).toContain('exposure.include');
    const summary = html.querySelector('#backend-mappings .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('no publica /actuator/mappings');
  });

  it('opens the endpoints panel and marks what the backend turned off', () => {
    endpointsAvailable.set(true);
    endpoints.set({
      basePath: '/actuator',
      exposed: 1,
      total: 2,
      exposure: { include: 'health', exclude: null },
      endpoints: [
        {
          id: 'health',
          path: '/actuator/health',
          href: 'http://localhost:8080/actuator/health',
          methods: 'GET',
          enabled: true,
          description: 'Aggregate health, with liveness and readiness probes under it.',
        },
        {
          id: 'metrics',
          path: '/actuator/metrics',
          href: 'http://localhost:8080/actuator/metrics',
          methods: 'GET',
          enabled: false,
          description: 'Metric names, and a snapshot per metric.',
        },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.endpoints-toggle') as HTMLButtonElement;
    expect(html.querySelector('#backend-endpoints')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadEndpoints).toHaveBeenCalled();
    expect(toggle.textContent).toContain('Ocultar endpoints');
    const summary = html.querySelector('#backend-endpoints .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('1 de 2 endpoints');
    expect(summary.textContent).toContain('base /actuator');
    expect(summary.textContent).toContain('include health');

    const rows = Array.from(html.querySelectorAll('.endpoint-table tbody tr'));
    expect(rows.length).toBe(2);
    expect(rows[0].textContent).toContain('health');
    expect(rows[0].textContent).toContain('/actuator/health');
    expect(rows[0].classList).not.toContain('endpoint-disabled');
    expect(rows[1].textContent).toContain('desactivado');
    expect(rows[1].classList).toContain('endpoint-disabled');
    // Every row describes what the endpoint serves, which is why the index
    // publishes a description at all.
    expect(rows[1].textContent).toContain('Metric names');
  });

  it('explains a backend whose endpoints live somewhere else', () => {
    endpointsAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.endpoints-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.endpoint-table')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('management.endpoints.web.base-path');
    const summary = html.querySelector('#backend-endpoints .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('base-path está movido');
  });

  it('opens the requests panel and shows one row per exchange', () => {
    exchangesAvailable.set(true);
    exchanges.set({
      capacity: 50,
      recorded: 3,
      dropped: 1,
      errors: 1,
      successes: 2,
      returned: 2,
      exchanges: [
        {
          timestamp: '2026-10-08T07:31:44.123Z',
          timestampMillis: 1_759_908_704_123,
          method: 'DELETE',
          uri: '/api/v1/pets/9',
          status: 404,
          error: true,
          timeTaken: 'PT0.0015S',
          durationMillis: 1.5,
          durationMicros: 1_500,
          requestHeaders: [],
          responseHeaders: [],
        },
        {
          timestamp: '2026-10-08T07:31:44.120Z',
          timestampMillis: 1_759_908_704_120,
          method: 'GET',
          uri: '/api/v1/pets?species=cat',
          status: 200,
          error: false,
          timeTaken: 'PT0.0009S',
          durationMillis: 0.9,
          durationMicros: 900,
          requestHeaders: [],
          responseHeaders: [],
        },
      ],
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.exchanges-toggle') as HTMLButtonElement;
    expect(html.querySelector('#backend-exchanges')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadExchanges).toHaveBeenCalled();
    expect(toggle.textContent).toContain('Ocultar peticiones');
    const summary = html.querySelector('#backend-exchanges .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('2 de 3 peticiones');
    expect(summary.textContent).toContain('50 en memoria');
    expect(summary.textContent).toContain('1 error');
    expect(summary.textContent).toContain('1 descartadas');

    const rows = Array.from(html.querySelectorAll('.exchange-table tbody tr'));
    expect(rows.length).toBe(2);
    expect(rows[0].textContent).toContain('DELETE');
    expect(rows[0].textContent).toContain('/api/v1/pets/9');
    expect(rows[0].textContent).toContain('404');
    expect(rows[0].textContent).toContain('1.50 ms');
    expect(rows[0].classList).toContain('exchange-error');
    expect(rows[0].textContent).toContain('07:31:44.123');
    expect(rows[1].classList).not.toContain('exchange-error');
  });

  it('explains a backend that does not record exchanges', () => {
    exchangesAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.exchanges-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.exchange-table')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('with_exchange_recording(50)');
    const summary = html.querySelector('#backend-exchanges .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('no graba peticiones');
  });

  it('opens the log panel, reads the tail and lists it line by line', () => {
    logFileAvailable.set(true);
    logFile.set({
      path: 'logs/petclinic.log',
      size: 64,
      lines: 3,
      returned: 2,
      truncated: true,
      content: 'INFO app one\nWARN app two\n',
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.log-toggle') as HTMLButtonElement;
    expect(html.querySelector('.log-panel')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadLogFile).toHaveBeenCalled();
    expect(toggle.textContent).toContain('Ocultar log');
    const summary = html.querySelector('#backend-log .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('2 de 3 líneas');
    expect(summary.textContent).toContain('logs/petclinic.log');
    expect(summary.textContent).toContain('solo la cola');
    const lines = html.querySelector('.log-lines') as HTMLElement;
    // One row per record: the trailing newline of the file is not a line.
    expect(lines.textContent).toBe('INFO app one\nWARN app two');
  });

  it('explains a backend without a log file instead of showing an empty panel', () => {
    logFileAvailable.set(false);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.log-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    expect(html.querySelector('.log-lines')).toBeNull();
    const empty = html.querySelector('.log-empty') as HTMLElement;
    expect(empty.textContent).toContain('logging.file.name');
    expect(empty.textContent).toContain('404');
    const summary = html.querySelector('#backend-log .config-summary') as HTMLElement;
    expect(summary.textContent).toContain('no escribe archivo de log');
  });

  it('opens the QR panel and asks the backend for the symbol', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.qr-toggle') as HTMLButtonElement;
    expect(html.querySelector('.qr-panel')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    const image = html.querySelector('.qr-image') as HTMLImageElement;
    // Actuator lives on the same origin, so the source is relative.
    expect(image.getAttribute('src')).toBe('/actuator/qr?t=1');
    expect(healthStub.loadQrCode).toHaveBeenCalled();
    expect(toggle.textContent).toContain('Ocultar QR');
    // The same symbol is offered as a raster image for printing.
    const links = Array.from(html.querySelectorAll('.qr-link')).map((link) =>
      link.getAttribute('href'),
    );
    expect(links).toEqual(['/actuator/qr?t=1', '/actuator/qr?format=png&t=1']);
  });

  it('labels the symbol with the address the backend reports and refetches on reopen', () => {
    qrTarget.set('http://192.168.1.20:8080');
    qrAvailable.set(true);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.qr-toggle') as HTMLButtonElement;

    toggle.click();
    fixture.detectChanges();
    expect((html.querySelector('.qr-address') as HTMLElement).textContent).toContain(
      'http://192.168.1.20:8080',
    );

    // Closing and reopening bumps the token, so the browser cannot reuse a
    // cached symbol for an address that a reload may have changed.
    toggle.click();
    fixture.detectChanges();
    expect(html.querySelector('.qr-panel')).toBeNull();
    toggle.click();
    fixture.detectChanges();
    expect((html.querySelector('.qr-image') as HTMLImageElement).getAttribute('src')).toBe(
      '/actuator/qr?t=2',
    );
  });

  it('tells an older backend from a pending answer and closes on demand', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    (html.querySelector('.qr-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    // Before the JSON answer arrives the panel explains what it is waiting for.
    expect((html.querySelector('.qr-address') as HTMLElement).textContent).toContain(
      '/actuator/qr',
    );

    qrAvailable.set(false);
    fixture.detectChanges();
    expect((html.querySelector('.qr-address') as HTMLElement).textContent).toContain(
      'El backend no expone /actuator/qr',
    );

    (html.querySelector('.qr-close') as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(html.querySelector('.qr-panel')).toBeNull();
  });

  it('opens the configuration panel and reads both actuator endpoints', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const toggle = html.querySelector('.config-toggle') as HTMLButtonElement;
    expect(html.querySelector('.config-panel')).toBeNull();

    toggle.click();
    fixture.detectChanges();

    expect(healthStub.loadConfiguration).toHaveBeenCalled();
    expect(html.querySelector('.config-panel')).not.toBeNull();
    expect((html.querySelector('.config-summary') as HTMLElement).textContent).toContain(
      'no expone configuración',
    );
  });

  it('lists every source with its values and the bound prefixes', () => {
    sources.set([
      {
        name: 'application-dev.toml',
        properties: [{ key: 'server.port', value: '8080', origin: 'application-dev.toml' }],
      },
      {
        name: 'application.toml',
        properties: [{ key: 'database.password', value: '****', origin: 'application.toml' }],
      },
    ]);
    boundPrefixes.set([
      {
        prefix: 'cors',
        type: 'petclinic_rust::CorsProperties',
        properties: [{ key: 'cors.origins', value: '' }],
      },
    ]);
    environmentProfiles.set(['dev']);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;

    (html.querySelector('.config-toggle') as HTMLButtonElement).click();
    fixture.detectChanges();

    const summary = (html.querySelector('.config-summary') as HTMLElement).textContent;
    expect(summary).toContain('2 valores en 2 fuentes');
    expect(summary).toContain('1 prefijo enlazados');
    expect(summary).toContain('perfiles [dev]');

    const cards = html.querySelectorAll('.config-card');
    expect(cards.length).toBe(3);
    expect(cards[0].textContent).toContain('application-dev.toml');
    expect(cards[0].textContent).toContain('server.port');
    expect(html.textContent).toContain('database.password');
    // Credentials arrive masked from the backend and stay masked on screen.
    expect(html.textContent).not.toContain('s3cret');
    expect(html.textContent).toContain('cors.origins');
    expect(html.textContent).toContain('petclinic_rust::CorsProperties');
  });

  it('names the labels of the request counter in the footer tooltip', () => {
    requestTags.set(['application', 'method', 'status', 'uri']);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const stats = (fixture.nativeElement as HTMLElement).querySelector('.backend-stats');

    // The counter is narrowable by tag, and the footer says by which ones instead of
    // leaving the reader to guess the label names.
    expect(stats?.getAttribute('title')).toContain('application, method, status, uri');
    expect(stats?.getAttribute('title')).toContain('?tag=key:value');
  });

  it('shows no tooltip for a counter that carries no label', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const stats = (fixture.nativeElement as HTMLElement).querySelector('.backend-stats');

    expect(stats?.getAttribute('title')).toBe('');
  });

  it('counts the backend caches in the footer', () => {
    caches.set({ caches: 1, entries: 1, hitRatio: 0.5 });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const stats = (fixture.nativeElement as HTMLElement).querySelector(
      '.backend-stats',
    )?.textContent;

    expect(stats).toContain('1 entrada en caché');
    expect(stats).toContain('50% aciertos');
  });

  it('shows one chip per health probe the backend announces', () => {
    healthGroups.set([
      { name: 'liveness', status: 'UP', failing: [] },
      { name: 'database', status: 'DOWN', failing: ['sqlite: locked'] },
      { name: 'cache', status: 'UNKNOWN', failing: [] },
    ]);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const chips = Array.from(
      (fixture.nativeElement as HTMLElement).querySelectorAll('.probe-chip'),
    );

    expect(chips.map((chip) => chip.textContent)).toEqual(['liveness', 'database', 'cache']);
    // The colour is the answer: healthy, failing, or without a reading at all.
    expect(chips.map((chip) => chip.className)).toEqual([
      'probe-chip probe-chip--up',
      'probe-chip probe-chip--down',
      'probe-chip probe-chip--unknown',
    ]);
    // The chip is a name and a colour; the sentence behind it says what failed.
    expect(chips[1].getAttribute('title')).toBe('Sonda database: no sana — sqlite: locked');
    expect(chips[2].getAttribute('title')).toContain('sin respuesta');
  });

  it('leaves the footer without chips when the backend announces no probes', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();

    expect((fixture.nativeElement as HTMLElement).querySelector('.probe-chips')).toBeNull();
  });

  it('offers to empty the caches and shows the outcome', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    const button = html.querySelector('.clear-cache-button') as HTMLButtonElement;

    button.click();
    fixture.detectChanges();

    expect(healthStub.clearCaches).toHaveBeenCalled();

    // The service reports the outcome; the footer shows it verbatim.
    cacheClearStatus.set('1 caché vaciada');
    fixture.detectChanges();
    expect((html.querySelector('.cache-status') as HTMLElement).textContent).toContain(
      '1 caché vaciada',
    );

    // While the request is in flight the button says so and is disabled.
    clearingCaches.set(true);
    fixture.detectChanges();
    expect(button.disabled).toBe(true);
    expect(button.textContent).toContain('Vaciando…');
  });

  it('renders the clinic shell and API status', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.brand-copy strong')?.textContent).toContain('petclinic');
    expect(html.querySelector('.api-indicator')?.textContent).toContain('API conectada');
  });

  it('shows the backend identity, profiles, request counter, and uptime', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const stats = (fixture.nativeElement as HTMLElement).querySelector(
      '.backend-stats',
    )?.textContent;
    expect(stats).toContain('petclinic-rust 0.1.0');
    expect(stats).toContain('dev');
    expect(stats).toContain('42 peticiones');
    expect(stats).toContain('3 eventos');
    expect(stats).toContain('12 ejecuciones');
    expect(stats).toContain('7 beans');
    expect(stats).toContain('log INFO');
    expect(stats).toContain('3/4 reglas');
    expect(stats).toContain('8 propiedades en 3 fuentes');
    expect(stats).toContain('2m 05s');
  });

  it('omits the backend statistics until the actuator answers', () => {
    applicationName.set(null);
    applicationVersion.set(null);
    requestCount.set(null);
    activeProfiles.set(null);
    uptimeSeconds.set(null);
    eventCount.set(null);
    jobCount.set(null);
    jobExecutions.set(null);
    beanCount.set(null);
    rootLogLevel.set(null);
    conditions.set(null);
    propertySources.set(null);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.backend-stats')).toBeNull();
  });

  it('hides the job counter when no job is registered', () => {
    jobCount.set(0);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const stats = (fixture.nativeElement as HTMLElement).querySelector(
      '.backend-stats',
    )?.textContent;
    expect(stats).not.toContain('ejecuciones');
    expect(stats).toContain('42 peticiones');
  });

  it('asks the backend to reload the configuration from the footer', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const button = (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(
      '.refresh-button',
    );
    expect(button?.textContent).toContain('Recargar configuración');

    button?.click();
    fixture.detectChanges();

    expect(healthStub.refreshConfiguration).toHaveBeenCalledTimes(1);
  });

  it('summarises the last reload next to the reload button', () => {
    lastRefresh.set({
      changedKeys: ['cache.enabled', 'server.port'],
      profilesChanged: true,
      rebound: ['PetclinicProperties', 'DatabaseProperties'],
      failedRebinds: 1,
    });
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const status = (fixture.nativeElement as HTMLElement).querySelector(
      '.refresh-status',
    )?.textContent;

    expect(status).toContain('Configuración recargada: 2 propiedades');
    expect(status).toContain('perfiles actualizados');
    expect(status).toContain('2 re-bindeados');
    expect(status).toContain('1 sin re-bindear');
  });

  it('reports a reload without changes and a failed reload', () => {
    lastRefresh.set({
      changedKeys: [],
      profilesChanged: false,
      rebound: [],
      failedRebinds: 0,
    });
    let fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    let status = (fixture.nativeElement as HTMLElement).querySelector(
      '.refresh-status',
    )?.textContent;
    expect(status).toContain('sin cambios');

    refreshError.set('el backend no expone /actuator/refresh');
    fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    status = (fixture.nativeElement as HTMLElement).querySelector('.refresh-status')?.textContent;
    expect(status).toContain('Recarga fallida: el backend no expone /actuator/refresh');
  });

  it('disables the reload button while a reload is in flight', () => {
    refreshing.set(true);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const button = (fixture.nativeElement as HTMLElement).querySelector<HTMLButtonElement>(
      '.refresh-button',
    );
    expect(button?.disabled).toBe(true);
    expect(button?.textContent).toContain('Recargando');
  });

  it('formats uptime for minutes, hours, and days', () => {
    expect(formatUptime(0)).toBe('0s');
    expect(formatUptime(59)).toBe('59s');
    expect(formatUptime(125)).toBe('2m 05s');
    expect(formatUptime(3 * 3600 + 7 * 60)).toBe('3h 07m');
    expect(formatUptime(86_400 + 2 * 3600)).toBe('1d 02h');
  });
});
