import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { computed, DestroyRef, inject, Injectable, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import {
  catchError,
  finalize,
  forkJoin,
  map,
  merge,
  Observable,
  of,
  shareReplay,
  Subject,
  switchMap,
  tap,
  timer,
} from 'rxjs';
import { environment } from '../../environments/environment';

export type ApiHealthState = 'checking' | 'online' | 'degraded' | 'offline';

interface HealthReport {
  status: 'UP' | 'DOWN';
  /** One entry per indicator, present unless the endpoint hides them. */
  components?: Record<string, HealthComponentReport>;
  /**
   * Names of the probes the backend serves under `/health/<name>`.
   *
   * The aggregate publishes them so a reader does not have to guess the routes;
   * an older backend leaves the field out, which is the same as having none.
   */
  groups?: string[];
}

/** One indicator of a health report: its state and, when it travels, why. */
interface HealthComponentReport {
  status?: 'UP' | 'DOWN';
  details?: string | null;
}

/**
 * One probe under `/actuator/health/<group>`.
 *
 * The aggregate report names its groups and each of them is then requested, so the
 * footer shows what the backend really serves instead of a list kept here. A group
 * answers `503` when one of its indicators is down, which is a reading and not a
 * failure — the probe reports the components that failed, with their detail when
 * the endpoint shows it.
 */
export interface HealthGroupProbeReport {
  /** Group name, as it appears in the route. */
  name: string;
  status: 'UP' | 'DOWN' | 'UNKNOWN';
  /** Components the group reported as down: `name` or `name: detail`. */
  failing: string[];
}

/** Nested `/actuator/info` document published by Linda. */
interface InfoReport {
  app?: {
    name?: string;
    version?: string;
  };
  spring?: {
    uptime?: string;
    profiles?: string;
  };
}

/** One statistic of a Spring Boot-style `/actuator/metrics/{name}` snapshot. */
interface MetricMeasurement {
  statistic: string;
  value: number;
}

interface MetricSnapshot {
  measurements?: MetricMeasurement[];
  /** Labels the series of this metric carry, with the values seen for each. */
  availableTags?: MetricTag[];
}

/** One `availableTags` entry of `/actuator/metrics/{name}`. */
interface MetricTag {
  tag?: string;
  values?: string[];
}

/** One entry of the Linda extension `/actuator/events`. */
interface EventDescription {
  type?: string;
  listeners?: number;
  publications?: number;
}

interface EventsReport {
  events?: EventDescription[];
}

/** One entry of the Linda extension `/actuator/jobs`. */
interface JobDescription {
  name?: string;
  /** `fixedRate`, `fixedDelay`, or `cron`. */
  timing?: string;
  /** The period of a fixed timing; `null` for a cron job, which has none. */
  intervalMillis?: number | null;
  /** The expression of a cron job, as it was written. */
  cron?: string | null;
  /** The clock of a cron job as `+HH:MM`; `null` when it reads UTC. */
  zone?: string | null;
  /** `true` when the cadence in force is not the one the job was registered with. */
  overridden?: boolean;
  /**
   * Limit of one attempt, in milliseconds; `null` when the job has none.
   *
   * The limit is per attempt, not per cycle: a run that outstays it is cut,
   * counted as a failure, and — if the job is retried — tried again.
   */
  timeoutMillis?: number | null;
  /** Attempts one cycle is allowed; `1` means a failing run is not tried again. */
  maxAttempts?: number;
  /** Wait before the second attempt, in milliseconds; `0` when there is none. */
  backoffMillis?: number;
  /** Factor the wait grows by; `1` keeps it fixed. */
  backoffMultiplier?: number;
  /** Next instant a cron job fires, ISO-8601; `null` for the fixed timings. */
  nextRun?: string | null;
  nextRunMillis?: number | null;
  initialDelayMillis?: number;
  state?: string;
  /** Whether an attempt of this job is executing right now. */
  inFlight?: boolean;
  executions?: number;
  failures?: number;
  lastDurationMillis?: number | null;
  lastError?: string | null;
  /** Most recent runs, newest first; at most `JobScheduler::RUNS_KEPT` of them. */
  runs?: JobRunPayload[];
}

/** One finished run of `/actuator/jobs`, as the row renders it. */
interface JobRunPayload {
  started?: string;
  startedMillis?: number;
  durationMillis?: number;
  error?: string | null;
}

interface JobsReport {
  jobs?: JobDescription[];
}

/** The three actions the scheduler answers one job at a time. */
export type JobAction = 'run' | 'pause' | 'resume';

/**
 * What the backend answers when the job vanished between the action and the read.
 *
 * `202 Accepted` with a `state` of `removed`: the action did happen, and the
 * panel says so instead of claiming the job is there.
 */
interface RemovedJob {
  name?: string;
  state?: 'removed';
}

/** One job of `/actuator/jobs`, as the tasks panel lists it. */
export interface JobReport {
  name: string;
  timing: string;
  /** `10s`, `2m 30s`, or `cron 0 30 8 * * MON-FRI @ +02:00`. */
  cadence: string;
  /** Whether the cadence in force was moved after registration. */
  overridden: boolean;
  /** Attempts per cycle; `1` when the job is not retried. */
  attempts: number;
  /** Formatted wait before the second attempt (`500ms`, `2s`); empty when none. */
  backoff: string;
  /** Formatted limit of one attempt (`30s`); empty when the job has none. */
  timeout: string;
  /** Whether an attempt is executing right now. */
  running: boolean;
  /** The runs the backend remembers, newest first, already rendered for a title. */
  lastRuns: string;
  state: string;
  executions: number;
  failures: number;
  lastError: string | null;
  /** Next run of a cron job, `HH:MM:SS`; `null` for the fixed timings. */
  nextRun: string | null;
}

/** `/actuator/jobs`: the jobs the context scheduler holds, sorted by name. */
export interface JobsBoardReport {
  jobs: JobReport[];
  executions: number;
  failures: number;
}

/** Formats a duration in milliseconds the way a reader compares cadences. */
function formatInterval(millis: number): string {
  // Nothing is not an hour: a zero duration is its own answer, and a period of
  // zero is a backend bug rather than a cadence of `0h`.
  if (millis <= 0) return '0ms';
  if (millis % 3_600_000 === 0) return `${millis / 3_600_000}h`;
  if (millis % 60_000 === 0) return `${millis / 60_000}m`;
  if (millis % 1_000 === 0) return `${millis / 1_000}s`;
  return `${millis}ms`;
}

/** The offset of a `+HH:MM` zone in minutes; `null` when it is not one. */
function zoneMinutes(zone: string | null | undefined): number | null {
  const match = /^([+-])(\d{2}):(\d{2})$/.exec(zone ?? '');
  if (!match) return null;
  const minutes = Number(match[2]) * 60 + Number(match[3]);
  return match[1] === '-' ? -minutes : minutes;
}

/**
 * The wall-clock time of an instant in the job's zone.
 *
 * `nextRun` is published as an absolute instant in UTC; a reader of
 * `cron 0 30 8 * * MON-FRI @ +02:00` expects `08:30`, not `06:30`, so the offset
 * is added before slicing the clock. Without a zone — or with one the backend
 * could not have produced — the instant is shown as UTC.
 */
function clockOf(instant: string, zone: string | null | undefined): string {
  const parsed = Date.parse(instant);
  if (Number.isNaN(parsed)) return '';
  const shifted = new Date(parsed + (zoneMinutes(zone) ?? 0) * 60_000);
  const pad = (part: number) => String(part).padStart(2, '0');
  return `${pad(shifted.getUTCHours())}:${pad(shifted.getUTCMinutes())}:${pad(
    shifted.getUTCSeconds(),
  )}`;
}

/**
 * Turns the last runs of a job into the sentence a row shows on hover.
 *
 * The endpoint publishes the instant and the duration in both spellings, like every
 * other timestamp of the actuator; the panel shows the hour of the instant and how
 * long the run took, and names the error of a run that failed — which is what a
 * reader asking «is this job healthy?» wants, rather than the newest error again.
 */
function runsSummaryOf(runs: JobRunPayload[]): string {
  const lines: string[] = [];
  for (const run of runs.slice(0, 5)) {
    const millis = typeof run.startedMillis === 'number' ? run.startedMillis : null;
    const when = millis === null ? '' : new Date(millis).toISOString().slice(11, 19);
    const duration =
      typeof run.durationMillis === 'number' ? formatInterval(Math.max(run.durationMillis, 0)) : '';
    const outcome = run.error ? `fallo: ${run.error}` : 'ok';
    lines.push([when, duration, outcome].filter((part) => part.length > 0).join(' · '));
  }
  return lines.join('\n');
}

/** Reads one job of the payload into the shape the panel renders. */
function jobOf(job: JobDescription): JobReport {
  const timing = job.timing ?? 'fixedRate';
  const cadence =
    timing === 'cron'
      ? `cron ${job.cron ?? ''}${job.zone ? ` @ ${job.zone}` : ''}`.trim()
      : // A period-less fixed job would be a bug in the backend, so the fallback
        // is the raw number rather than a fabricated cadence.
        formatInterval(job.intervalMillis ?? 0);
  return {
    name: job.name ?? 'unnamed',
    timing,
    cadence,
    overridden: job.overridden === true,
    attempts: job.maxAttempts ?? 1,
    backoff: job.backoffMillis ? formatInterval(job.backoffMillis) : '',
    timeout: job.timeoutMillis ? formatInterval(job.timeoutMillis) : '',
    running: job.inFlight === true,
    lastRuns: runsSummaryOf(job.runs ?? []),
    state: job.state ?? 'unknown',
    executions: job.executions ?? 0,
    failures: job.failures ?? 0,
    lastError: job.lastError ?? null,
    // The backend publishes the instant, not the rendered hour: the panel shows
    // the clock time of that instant, which is what someone waiting for a job
    // wants to read.
    nextRun:
      typeof job.nextRun === 'string' && job.nextRun.length >= 19
        ? clockOf(job.nextRun, job.zone)
        : null,
  };
}

function jobsBoardOf(report: JobsReport): JobsBoardReport {
  const jobs = (report.jobs ?? []).map(jobOf);
  return {
    jobs,
    executions: jobs.reduce((total, job) => total + job.executions, 0),
    failures: jobs.reduce((total, job) => total + job.failures, 0),
  };
}

/** `/actuator/beans`: the conditional wiring is visible as a bean count. */
interface BeansReport {
  beans?: unknown[];
}

/** `/actuator/conditions`: how many conditional configurations applied. */
interface ConditionsReport {
  contexts?: Record<
    string,
    {
      positiveMatches?: Record<string, unknown[]>;
      negativeMatches?: Record<string, unknown[]>;
    }
  >;
}

/** Positive and negative condition evaluations of one context. */
export interface ConditionCounts {
  positive: number;
  negative: number;
}

/** `/actuator/env`: where the effective configuration comes from. */
interface EnvironmentReport {
  activeProfiles?: string[];
  propertySources?: {
    name?: string;
    properties?: Record<string, { value?: string; origin?: string }>;
  }[];
}

/** `/actuator/caches`: the caches of the backend manager. */
interface CachesReport {
  caches?: {
    name?: string;
    entries?: number;
    statistics?: { requests?: number; hitRatio?: number | null };
  }[];
}

/** What the footer reports about the backend caches. */
export interface CacheSummary {
  /** Caches the backend registered. */
  caches: number;
  /** Entries stored across every cache. */
  entries: number;
  /** Share of cache lookups answered with a value, or `null` before the first. */
  hitRatio: number | null;
}

/** `/actuator/configprops`: one bound configuration struct. */
interface ConfigPropsReport {
  prefixes?: {
    prefix?: string;
    type?: string;
    properties?: Record<string, string>;
  }[];
}

/** One configuration struct bound with `#[configuration_properties]`. */
export interface BoundPrefix {
  /** Key prefix the struct owns, e.g. `cors`. */
  prefix: string;
  /** Rust type the prefix is bound to. */
  type: string;
  /** Values the prefix provides, already masked by the backend. */
  properties: { key: string; value: string }[];
}

/** One layer of the effective configuration, highest precedence first. */
export interface PropertySource {
  /** `application.toml`, `linda.environment`, … */
  name: string;
  /** Values the layer provides, already masked by the backend. */
  properties: { key: string; value: string; origin: string }[];
}

/** Sources a configuration key was read from, and how many values they hold. */
export interface PropertySourceCounts {
  sources: number;
  properties: number;
}

/** `/actuator/refresh`: what a manual configuration reload changed. */
interface RefreshReport {
  changedKeys?: string[];
  profilesChanged?: boolean;
  rebound?: string[];
  rebindErrors?: Record<string, string>;
}

/** Outcome of the last `/actuator/refresh` call made from the UI. */
export interface ConfigurationRefresh {
  /** Properties whose winning value changed, ordered by name. */
  changedKeys: string[];
  /** Whether the reload changed the active profile list. */
  profilesChanged: boolean;
  /** Configuration structs the backend re-bound from the new files. */
  rebound: string[];
  /** Configuration structs that could not be re-bound. */
  failedRebinds: number;
}

/** `/actuator/qr?format=json`: the address drawn by the backend and its SVG. */
interface QrReport {
  url?: string;
  svg?: string;
}

/**
 * One row of `/actuator/httpexchanges`: a request the backend served.
 *
 * `timestamp` and `timeTaken` come from the backend as strings — ISO-8601
 * timestamp and ISO-8601 duration — while the millisecond and microsecond numbers
 * are there for a client that would rather not parse them.
 */
export interface HttpExchangeReport {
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
}

/** One entry of `/actuator`: an endpoint the backend publishes. */
export interface EndpointReport {
  id: string;
  path: string;
  href: string;
  methods: string;
  enabled: boolean;
  description: string;
}

/**
 * `/actuator`: the endpoint index.
 *
 * Every endpoint the backend knows is listed, including the ones the exposure
 * policy turned off (`enabled: false`), so the dashboard can tell "this backend
 * does not publish that" apart from "this backend does not exist".
 */
export interface EndpointsReport {
  basePath: string;
  exposed: number;
  total: number;
  exposure: { include: string | null; exclude: string | null };
  endpoints: EndpointReport[];
}

/** One step of `/actuator/startup`: what the backend did on the way up. */
export interface StartupStepReport {
  index: number;
  name: string;
  timestamp: string;
  timestampMillis: number;
  durationMicros: number;
  durationMillis: number;
  timeTaken: string;
  details: Record<string, string>;
}

/**
 * `/actuator/startup`: the startup timeline.
 *
 * `totalDurationMillis` is the sum of the recorded steps, not the time the process
 * took to come up; the difference is the work nobody measured, which is why the
 * panel shows it as "recorded" rather than "startup took".
 */
export interface StartupReport {
  capacity: number;
  recorded: number;
  dropped: number;
  startedAt: string;
  startedAtMillis: number;
  totalDurationMicros: number;
  totalDurationMillis: number;
  returned: number;
  steps: StartupStepReport[];
}

/**
 * What a readable health report says about the API.
 *
 * Anything that is not `UP` is degraded, which is what a backend with a failing
 * indicator answers.
 */
function healthStateOf(report: HealthReport): ApiHealthState {
  return report.status === 'UP' ? 'online' : 'degraded';
}

/**
 * What a health read that failed means.
 *
 * A degraded backend answers `503` with the same document a healthy one carries,
 * so the body is still usable: it is where the probes come from. A network error,
 * or any other status, leaves the API without a reading at all.
 */
function healthReadFailure(error: unknown): { report: HealthReport | null; state: ApiHealthState } {
  if (error instanceof HttpErrorResponse && error.status === 503) {
    const body =
      typeof error.error === 'object' && error.error !== null
        ? (error.error as HealthReport)
        : null;
    return { report: body, state: 'degraded' };
  }
  return { report: null, state: 'offline' };
}

/** The components of a report that are down, `name: detail` when there is one. */
function failingComponents(report: HealthReport): string[] {
  return Object.entries(report.components ?? {})
    .filter(([, component]) => component?.status === 'DOWN')
    .map(([name, component]) => (component?.details ? `${name}: ${component.details}` : name));
}

/** One row of `/actuator/mappings`: a path and the methods it accepts. */
export interface MappingRowReport {
  path: string;
  methods: string[];
  origin: 'application' | 'actuator';
  /** Endpoint id that published the row, `null` for the application's own routes. */
  endpoint: string | null;
}

/**
 * `/actuator/mappings`: every path the backend answers.
 *
 * `total` counts routes (path and method) and `paths` counts rows; `returned` is
 * how many rows this response carries, which is smaller than `paths` when the
 * panel asked for one publisher, because `routesByOrigin` always reports both.
 */
export interface MappingsReport {
  basePath: string;
  total: number;
  paths: number;
  returned: number;
  routesByOrigin: { application: number; actuator: number };
  origin: string | null;
  mappings: MappingRowReport[];
}

/** Which publisher the mappings panel asks for; `all` leaves the query out. */
export type MappingOriginFilter = 'all' | 'application' | 'actuator';

/** `/actuator/httpexchanges`: the recorded exchanges plus the recorder's state. */
export interface HttpExchangesReport {
  capacity: number;
  recorded: number;
  dropped: number;
  errors: number;
  successes: number;
  returned: number;
  exchanges: HttpExchangeReport[];
}

/**
 * `/actuator/logfile?format=json`: the tail of the file the backend writes.
 *
 * `lines` is what the file holds, `returned` what `content` carries, and
 * `truncated` says whether older lines were left out (by `lines=` or by the size
 * cap of the endpoint), so the panel never claims to show a whole file it did not
 * receive.
 */
export interface LogFileReport {
  path: string;
  size: number;
  lines: number;
  returned: number;
  truncated: boolean;
  content: string;
}

/** `/actuator/loggers`: the root logger drives the level chip in the footer. */
interface LoggersReport {
  loggers?: Record<string, { configuredLevel?: string | null; effectiveLevel?: string }>;
}

/**
 * Polls the Linda actuator and exposes the REST API status, the application
 * identity, and the backend request counter to the UI.
 *
 * Health failures drive `state`; `/actuator/info`, `/actuator/metrics`, and the
 * Linda extensions `/actuator/events` and `/actuator/jobs` are best-effort, so a
 * backend built without those endpoints still reports its status instead of
 * going offline.
 */
@Injectable({ providedIn: 'root' })
export class ApiHealthService {
  readonly state = signal<ApiHealthState>('checking');
  /** Application name registered with `/actuator/info`; `null` when absent. */
  readonly applicationName = signal<string | null>(null);
  /** Application version registered with `/actuator/info`; `null` when absent. */
  readonly applicationVersion = signal<string | null>(null);
  /** Latest `linda_http_requests_total` counter value, or `null` when unknown. */
  readonly requestCount = signal<number | null>(null);
  /**
   * Labels the counter carries — `application`, `instance`, `method`, `status`,
   * `uri` — so the footer can say that `?tag=key:value` narrows the read. Empty
   * before the first answer, and for a backend that tags nothing.
   */
  readonly requestTags = signal<string[]>([]);
  /** Active backend profiles reported as `spring.profiles`, or `null`. */
  readonly activeProfiles = signal<string | null>(null);
  /** Whole seconds the backend has been running, or `null` when unknown. */
  readonly uptimeSeconds = signal<number | null>(null);
  /** Publications summed over every event type, or `null` when unknown. */
  readonly eventCount = signal<number | null>(null);
  /** Scheduled jobs registered in the backend; `null` when unknown. */
  readonly jobCount = signal<number | null>(null);
  /** Runs started across every job, or `null` when unknown. */
  readonly jobExecutions = signal<number | null>(null);
  /** Beans registered in the backend context; `null` when unknown. */
  readonly beanCount = signal<number | null>(null);
  /** Effective level of the `ROOT` logger, e.g. `INFO`; `null` when unknown. */
  readonly rootLogLevel = signal<string | null>(null);
  /** Condition evaluations of the application context; `null` when unknown. */
  readonly conditions = signal<ConditionCounts | null>(null);
  /** Configuration sources and the values they provide; `null` when unknown. */
  readonly propertySources = signal<PropertySourceCounts | null>(null);
  /** Every source with its values, for the configuration panel; `[]` until read. */
  readonly sources = signal<PropertySource[]>([]);
  /** Prefixes bound with `#[configuration_properties]`; `[]` until read. */
  readonly boundPrefixes = signal<BoundPrefix[]>([]);
  /** Active backend profiles from `/actuator/env`, for the panel header. */
  readonly environmentProfiles = signal<string[]>([]);
  /** Cache counters of `/actuator/caches`; `null` when the backend has none. */
  readonly caches = signal<CacheSummary | null>(null);
  /** Whether a cache-clear request is in flight. */
  readonly clearingCaches = signal(false);
  /** Outcome of the last clear: how many caches were emptied, or why it failed. */
  readonly cacheClearStatus = signal<string | null>(null);
  /** Whether a manual `/actuator/refresh` call is in flight. */
  readonly refreshing = signal(false);
  /** Summary of the last successful reload; `null` before the first one. */
  readonly lastRefresh = signal<ConfigurationRefresh | null>(null);
  /** Why the last reload failed, or `null` when it did not. */
  readonly refreshError = signal<string | null>(null);
  /** Address the backend draws with `/actuator/qr`; `null` while unknown. */
  readonly qrTarget = signal<string | null>(null);
  /** Tail of the backend log file, read from `/actuator/logfile`; `null` if none. */
  readonly logFile = signal<LogFileReport | null>(null);
  /** Whether the backend has a log file configured; `null` before the first look. */
  readonly logFileAvailable = signal<boolean | null>(null);
  /** Whether a manual read of the log file is in flight. */
  readonly readingLogFile = signal(false);
  /** Last timeline read from `/actuator/startup`; `null` if no recorder is installed. */
  readonly startup = signal<StartupReport | null>(null);
  /** Whether the backend keeps a startup timeline; `null` before the first look. */
  readonly startupAvailable = signal<boolean | null>(null);
  /** Whether a read of the timeline is in flight. */
  readonly loadingStartup = signal(false);
  /** Last table read from `/actuator/mappings`; `null` before the first look. */
  readonly mappings = signal<MappingsReport | null>(null);
  /** Whether the backend publishes `/actuator/mappings`; `null` before the first look. */
  readonly mappingsAvailable = signal<boolean | null>(null);
  /** Whether a read of the route table is in flight. */
  readonly loadingMappings = signal(false);
  /** Last board read from `/actuator/jobs`; `null` before the first look. */
  readonly jobsBoard = signal<JobsBoardReport | null>(null);
  /** Whether the backend publishes `/actuator/jobs`; `null` before the first look. */
  readonly jobsBoardAvailable = signal<boolean | null>(null);
  /** Whether a read of the jobs board is in flight. */
  readonly loadingJobsBoard = signal(false);
  /** Health probes the backend serves; empty before the route table is read. */
  readonly healthGroups = signal<HealthGroupProbeReport[]>([]);
  /**
   * Whether the backend serves any health group; `null` before the first look.
   *
   * `false` means the route table carries nothing under `/health/`, which is an
   * older backend or one whose exposure policy left the groups out — not an error.
   */
  readonly healthGroupsAvailable = signal<boolean | null>(null);
  /** `name/action` of the control call in flight; `null` when none is. */
  readonly controllingJob = signal<string | null>(null);
  /** Outcome of the last control call, in one sentence; `null` before the first. */
  readonly jobControlStatus = signal<string | null>(null);
  /** Last index read from `/actuator`; `null` before the first look. */
  readonly endpoints = signal<EndpointsReport | null>(null);
  /** Whether the backend answers at `/actuator`; `null` before the first look. */
  readonly endpointsAvailable = signal<boolean | null>(null);
  /** Whether a read of the index is in flight. */
  readonly loadingEndpoints = signal(false);
  /** Last exchanges read from `/actuator/httpexchanges`; `null` if recording is off. */
  readonly exchanges = signal<HttpExchangesReport | null>(null);
  /** Whether the backend records exchanges; `null` before the first look. */
  readonly exchangesAvailable = signal<boolean | null>(null);
  /** Whether a read of the exchange record is in flight. */
  readonly loadingExchanges = signal(false);
  /** Whether the backend exposes `/actuator/qr`; `null` before the first look. */
  readonly qrAvailable = signal<boolean | null>(null);
  /** `name version` label for headers and footers. */
  readonly applicationLabel = computed(() => {
    const name = this.applicationName();
    const version = this.applicationVersion();
    if (name && version) return `${name} ${version}`;
    return name ?? version;
  });
  private readonly http = inject(HttpClient);
  /** Origin serving the actuator, empty for same-origin deployments. */
  readonly actuatorBaseUrl = environment.actuatorBaseUrl.replace(/\/+$/, '');
  private started = false;
  /** Triggers an immediate poll after a reload, without waiting for the timer. */
  private readonly refreshRequests = new Subject<void>();

  startPolling(destroyRef: DestroyRef): void {
    if (this.started) return;
    this.started = true;

    merge(timer(0, 30_000), this.refreshRequests)
      .pipe(
        switchMap(() => {
          // One read of the aggregate answers both what the API state is and which
          // probes it publishes, so the two questions share a request.
          const healthRead = this.http
            .get<HealthReport>(`${this.actuatorBaseUrl}/actuator/health`)
            .pipe(
              map((report) => ({ report, state: healthStateOf(report) })),
              // A degraded backend answers `503` with the same document a healthy
              // one carries, so the body is still usable.
              catchError((error: unknown) => of(healthReadFailure(error))),
              shareReplay(1),
            );
          return forkJoin({
            health: healthRead.pipe(map((read) => read.state)),
            info: this.http
              .get<InfoReport>(`${this.actuatorBaseUrl}/actuator/info`)
              .pipe(catchError(() => of(null))),
            requestCount: this.http
              .get<MetricSnapshot>(
                `${this.actuatorBaseUrl}/actuator/metrics/linda_http_requests_total`,
              )
              .pipe(
                // One read answers both what the counter says and which labels it
                // carries, so the footer's tooltip costs no extra request.
                map((snapshot) => ({
                  count: requestCountOf(snapshot),
                  tags: metricTagKeysOf(snapshot),
                })),
                catchError(() => of(null)),
              ),
            events: this.http.get<EventsReport>(`${this.actuatorBaseUrl}/actuator/events`).pipe(
              map((report) => eventCountOf(report)),
              catchError(() => of(null)),
            ),
            jobs: this.http.get<JobsReport>(`${this.actuatorBaseUrl}/actuator/jobs`).pipe(
              map((report) => jobSummaryOf(report)),
              catchError(() => of(null)),
            ),
            beans: this.http.get<BeansReport>(`${this.actuatorBaseUrl}/actuator/beans`).pipe(
              map((report) => beansOf(report)),
              catchError(() => of(null)),
            ),
            loggers: this.http.get<LoggersReport>(`${this.actuatorBaseUrl}/actuator/loggers`).pipe(
              map((report) => rootLevelOf(report)),
              catchError(() => of(null)),
            ),
            conditions: this.http
              .get<ConditionsReport>(`${this.actuatorBaseUrl}/actuator/conditions`)
              .pipe(
                map((report) => conditionCounts(report)),
                catchError(() => of(null)),
              ),
            environment: this.http
              .get<EnvironmentReport>(`${this.actuatorBaseUrl}/actuator/env`)
              .pipe(
                map((report) => propertySourceCounts(report)),
                catchError(() => of(null)),
              ),
            caches: this.http.get<CachesReport>(`${this.actuatorBaseUrl}/actuator/caches`).pipe(
              map((report) => cacheSummaryOf(report)),
              catchError(() => of(null)),
            ),
            // The probes move with the poll, so a dependency that goes down shows
            // up in the footer without reloading the page. They hang from the same
            // aggregate read as the state, which is one request and not two.
            healthGroups: healthRead.pipe(
              switchMap((read) =>
                read.report === null
                  ? of<HealthGroupProbeReport[]>([])
                  : this.probeHealthGroups(read.report),
              ),
              catchError(() => of<HealthGroupProbeReport[]>([])),
            ),
            // The tail, not the file: a log grows without bound and the panel only
            // shows the end of it anyway.
            logFile: this.http
              .get<LogFileReport>(`${this.actuatorBaseUrl}/actuator/logfile?format=json&lines=200`)
              .pipe(catchError(() => of(null))),
          });
        }),
        takeUntilDestroyed(destroyRef),
      )
      .subscribe(
        ({
          health,
          info,
          requestCount,
          events,
          jobs,
          beans,
          loggers,
          conditions,
          environment,
          caches,
          healthGroups,
          logFile,
        }) => {
          this.state.set(health);
          if (info) {
            this.applicationName.set(info.app?.name ?? null);
            this.applicationVersion.set(info.app?.version ?? null);
            const profiles = info.spring?.profiles?.trim();
            this.activeProfiles.set(profiles ? profiles : null);
            const uptime = Number.parseInt(info.spring?.uptime ?? '', 10);
            this.uptimeSeconds.set(Number.isFinite(uptime) && uptime >= 0 ? uptime : null);
          }
          if (requestCount !== null) {
            this.requestCount.set(requestCount.count);
            this.requestTags.set(requestCount.tags);
          }
          // A backend without the Linda extension keeps the last known total.
          if (events !== null) {
            this.eventCount.set(events);
          }
          if (jobs !== null) {
            this.jobCount.set(jobs.count);
            this.jobExecutions.set(jobs.executions);
          }
          if (beans !== null) {
            this.beanCount.set(beans);
          }
          if (loggers !== null) {
            this.rootLogLevel.set(loggers);
          }
          if (conditions !== null) {
            this.conditions.set(conditions);
          }
          // Sources without values are not worth reporting in the footer.
          if (environment !== null && environment.sources > 0) {
            this.propertySources.set(environment);
          }
          // A backend without a log file answers `404`, which the panel reports as
          // "not configured" instead of as a failure: only a report updates the
          // tail, and the very first answer also settles `logFileAvailable`.
          this.logFileAvailable.set(logFile !== null);
          if (logFile !== null) {
            this.logFile.set(logFile);
          }
          // A backend without a cache manager answers with an empty list, which
          // is the same as not having the extension: keep the last known stats.
          if (caches !== null && caches.caches > 0) {
            this.caches.set(caches);
          }
          // The probe list is replaced whole, so a group that disappeared from a
          // configuration reload stops being a footer chip.
          this.healthGroups.set(healthGroups);
        },
      );
  }

  /**
   * Empties every cache the backend reports through `DELETE /actuator/caches/{name}`.
   *
   * The names come from a fresh `/actuator/caches` read, so the action uses what
   * the backend actually has instead of a hard-coded list; an empty manager is a
   * successful no-op. A successful clear triggers an immediate poll, so the
   * footer shows the counters reset instead of waiting for the 30 s tick.
   */
  clearCaches(): Observable<number> {
    this.clearingCaches.set(true);
    this.cacheClearStatus.set(null);
    return this.http.get<CachesReport>(`${this.actuatorBaseUrl}/actuator/caches`).pipe(
      map((report) => (report.caches ?? []).map((cache) => cache.name).filter(isName)),
      switchMap((names) =>
        names.length === 0
          ? of(0)
          : forkJoin(
              names.map((name) =>
                this.http.delete<void>(
                  `${this.actuatorBaseUrl}/actuator/caches/${encodeURIComponent(name)}`,
                ),
              ),
            ).pipe(map(() => names.length)),
      ),
      tap((count) => {
        this.cacheClearStatus.set(
          count === 0
            ? 'No hay cachés que vaciar'
            : count === 1
              ? '1 caché vaciada'
              : `${count} cachés vaciadas`,
        );
        this.refreshRequests.next();
      }),
      catchError((error: unknown) => {
        this.cacheClearStatus.set(`No se pudo vaciar: ${clearErrorMessage(error)}`);
        return of(0);
      }),
      finalize(() => this.clearingCaches.set(false)),
    );
  }

  /**
   * Reads the whole effective configuration for the panel.
   *
   * `/actuator/env` names every source and the values it provides — masked by the
   * backend — while `/actuator/configprops` lists the structs the application
   * actually bound, which is the part a key/value table cannot show. Both are
   * best-effort: a backend without one of them still fills the other.
   */
  loadConfiguration(): Observable<boolean> {
    return forkJoin({
      environment: this.http
        .get<EnvironmentReport>(`${this.actuatorBaseUrl}/actuator/env`)
        .pipe(catchError(() => of(null))),
      configprops: this.http
        .get<ConfigPropsReport>(`${this.actuatorBaseUrl}/actuator/configprops`)
        .pipe(catchError(() => of(null))),
    }).pipe(
      map(({ environment, configprops }) => {
        this.sources.set(propertySourcesOf(environment));
        this.environmentProfiles.set(environment?.activeProfiles ?? []);
        this.boundPrefixes.set(boundPrefixesOf(configprops));
        return environment !== null || configprops !== null;
      }),
    );
  }

  /**
   * Asks the backend for the symbol of `GET /actuator/qr`.
   *
   * The JSON variant carries both the address and the SVG document, so the panel
   * can label the image with what it actually encodes and tell an older backend
   * (one without the endpoint) from an unreachable one.
   */
  loadQrCode(): Observable<string | null> {
    return this.http.get<QrReport>(`${this.actuatorBaseUrl}/actuator/qr?format=json`).pipe(
      map((report) => (typeof report.url === 'string' ? report.url : null)),
      tap((url) => {
        this.qrTarget.set(url);
        this.qrAvailable.set(url !== null);
      }),
      catchError(() => {
        this.qrTarget.set(null);
        this.qrAvailable.set(false);
        return of<string | null>(null);
      }),
    );
  }

  /**
   * Reads the tail of the backend log file for the panel.
   *
   * `lines` bounds the answer, so opening the panel on a busy service does not
   * pull a whole file through the browser. A backend without `logging.file.name`
   * answers `404`, which is `logFileAvailable === false`, not an error: the panel
   * explains that the file is off instead of showing a network failure.
   */
  loadLogFile(lines = 200): Observable<LogFileReport | null> {
    this.readingLogFile.set(true);
    return this.http
      .get<LogFileReport>(`${this.actuatorBaseUrl}/actuator/logfile?format=json&lines=${lines}`)
      .pipe(
        tap((report) => {
          this.logFile.set(report);
          this.logFileAvailable.set(true);
        }),
        catchError((error: unknown) => {
          if (error instanceof HttpErrorResponse && error.status === 404) {
            this.logFileAvailable.set(false);
          }
          return of<LogFileReport | null>(null);
        }),
        finalize(() => this.readingLogFile.set(false)),
      );
  }

  /**
   * Reads the startup timeline for the panel.
   *
   * Unlike the other panels this one is read **once per session**, on the first
   * open: a startup timeline is a fact about the past, and re-reading it on every
   * open would only spend a request to get the same answer. A `404` means the
   * backend started without `with_startup_recording`, which is
   * `startupAvailable === false`, not an error.
   */
  loadStartup(): Observable<StartupReport | null> {
    this.loadingStartup.set(true);
    return this.http.get<StartupReport>(`${this.actuatorBaseUrl}/actuator/startup`).pipe(
      tap((report) => {
        this.startup.set(report);
        this.startupAvailable.set(true);
      }),
      catchError((error: unknown) => {
        if (error instanceof HttpErrorResponse && error.status === 404) {
          this.startupAvailable.set(false);
        }
        return of<StartupReport | null>(null);
      }),
      finalize(() => this.loadingStartup.set(false)),
    );
  }

  /**
   * Reads the jobs board for the panel.
   *
   * The scheduler's counters move with every run, so the panel reads when it opens
   * and when its button asks. A `404` means the backend does not publish the
   * endpoint — an exposure policy that turned it off — which is
   * `jobsBoardAvailable === false`, not an error.
   */
  loadJobsBoard(): Observable<JobsBoardReport | null> {
    this.loadingJobsBoard.set(true);
    return this.http.get<JobsReport>(`${this.actuatorBaseUrl}/actuator/jobs`).pipe(
      map((report) => {
        const board = jobsBoardOf(report);
        this.jobsBoard.set(board);
        this.jobsBoardAvailable.set(true);
        return board;
      }),
      catchError((error: unknown) => {
        if (error instanceof HttpErrorResponse && error.status === 404) {
          this.jobsBoardAvailable.set(false);
        }
        return of<JobsBoardReport | null>(null);
      }),
      finalize(() => this.loadingJobsBoard.set(false)),
    );
  }

  /**
   * Asks the scheduler to run, park, or resume one job.
   *
   * `POST /actuator/jobs/{name}/{action}` answers with the job as it stands after
   * the action, so the sentence the panel shows is read from the backend's own
   * answer and never invented: `run` on a parked job runs it without unparking it,
   * and `resume` on a job that was never parked is a no-op. A `404` names the job
   * that is not registered, a `501` says the backend has no application context to
   * act on, and a `500` carries the reason a trigger could not be spawned — for
   * instance a missing runtime. Every branch re-reads the board so the panel shows
   * the state that followed the action instead of the one before it.
   */
  controlJob(name: string, action: JobAction): Observable<JobsBoardReport | null> {
    this.controllingJob.set(`${name}/${action}`);
    this.jobControlStatus.set(null);
    return this.http
      .post<JobDescription | RemovedJob>(
        `${this.actuatorBaseUrl}/actuator/jobs/${encodeURIComponent(name)}/${action}`,
        {},
      )
      .pipe(
        map((answer) => jobControlStatusOf(name, action, answer)),
        tap((status) => this.jobControlStatus.set(status)),
        catchError((error: unknown) => {
          this.jobControlStatus.set(jobControlErrorMessage(name, error));
          return of(null);
        }),
        // The board is read again whatever happened: a failed action still tells
        // the reader what the scheduler holds.
        switchMap(() => this.loadJobsBoard()),
        finalize(() => this.controllingJob.set(null)),
      );
  }

  /**
   * Reads the route table for the panel.
   *
   * `origin` is sent to the backend instead of being filtered here: the endpoint
   * narrows the rows with `?origin=`, and the document still reports the totals of
   * both publishers, so the panel can say "3 of 27 rows" without a second read. A
   * `404` means the backend does not publish the endpoint — an older build, or an
   * exposure policy that turned it off — which is `mappingsAvailable === false`,
   * not an error.
   */
  loadMappings(origin: MappingOriginFilter = 'all'): Observable<MappingsReport | null> {
    this.loadingMappings.set(true);
    const query = origin === 'all' ? '' : `?origin=${origin}`;
    return this.http.get<MappingsReport>(`${this.actuatorBaseUrl}/actuator/mappings${query}`).pipe(
      tap((report) => {
        this.mappings.set(report);
        this.mappingsAvailable.set(true);
      }),
      catchError((error: unknown) => {
        if (error instanceof HttpErrorResponse && error.status === 404) {
          this.mappingsAvailable.set(false);
        }
        return of<MappingsReport | null>(null);
      }),
      finalize(() => this.loadingMappings.set(false)),
    );
  }

  /**
   * Reads the health probes a report announces, one per group, in report order.
   *
   * The aggregate names its groups, so the probes are the routes the backend says
   * it serves and not a list kept on this side. A probe that answers `503` is
   * reported with the components that failed instead of as an error, and one that
   * cannot be reached at all is `UNKNOWN`: a probe with no answer is not the same
   * as a probe that says no.
   */
  private probeHealthGroups(report: HealthReport): Observable<HealthGroupProbeReport[]> {
    const groups = (report.groups ?? []).filter((name) => name.trim().length > 0);
    this.healthGroupsAvailable.set(groups.length > 0);
    return groups.length === 0
      ? of<HealthGroupProbeReport[]>([])
      : forkJoin(groups.map((group) => this.probeHealthGroup(group)));
  }

  /** One probe: the group's answer, or the failed components behind a `503`. */
  private probeHealthGroup(name: string): Observable<HealthGroupProbeReport> {
    return this.http.get<HealthReport>(this.healthGroupUrl(name)).pipe(
      map((report): HealthGroupProbeReport => ({
        name,
        status: report.status,
        failing: failingComponents(report),
      })),
      catchError((error: unknown) => {
        // A probe that is down answers `503` with the same document, so the body
        // is what names the components; anything else — a `404` for a route that
        // moved, a connection error — leaves the probe without an answer.
        const body =
          error instanceof HttpErrorResponse && typeof error.error === 'object'
            ? (error.error as HealthReport | null)
            : null;
        if (body?.status === 'DOWN') {
          return of<HealthGroupProbeReport>({
            name,
            status: 'DOWN',
            failing: failingComponents(body),
          });
        }
        if (body?.status === 'UP') {
          return of<HealthGroupProbeReport>({ name, status: 'UP', failing: [] });
        }
        return of<HealthGroupProbeReport>({ name, status: 'UNKNOWN', failing: [] });
      }),
    );
  }

  /**
   * Reads the endpoint index for the panel.
   *
   * The index is the discovery document: it says what the backend publishes, at
   * which path, and which endpoints its exposure policy turned off. `404` means
   * the backend does not answer at `/actuator` — usually because
   * `management.endpoints.web.base-path` moved the endpoints — and the panel says
   * so instead of showing an empty table.
   */
  loadEndpoints(): Observable<EndpointsReport | null> {
    this.loadingEndpoints.set(true);
    return this.http.get<EndpointsReport>(`${this.actuatorBaseUrl}/actuator`).pipe(
      tap((report) => {
        this.endpoints.set(report);
        this.endpointsAvailable.set(true);
      }),
      catchError((error: unknown) => {
        if (error instanceof HttpErrorResponse && error.status === 404) {
          this.endpointsAvailable.set(false);
        }
        return of<EndpointsReport | null>(null);
      }),
      finalize(() => this.loadingEndpoints.set(false)),
    );
  }

  /**
   * Reads the recorded exchanges for the panel.
   *
   * `limit` bounds the answer; the backend reports its own capacity and how many
   * exchanges it had to drop, so the panel never implies it is showing everything.
   * Recording is off unless the application asked for it, and that backend answers
   * `404` — which is `exchangesAvailable === false`, not an error.
   */
  loadExchanges(limit = 20): Observable<HttpExchangesReport | null> {
    this.loadingExchanges.set(true);
    return this.http
      .get<HttpExchangesReport>(`${this.actuatorBaseUrl}/actuator/httpexchanges?limit=${limit}`)
      .pipe(
        tap((report) => {
          this.exchanges.set(report);
          this.exchangesAvailable.set(true);
        }),
        catchError((error: unknown) => {
          if (error instanceof HttpErrorResponse && error.status === 404) {
            this.exchangesAvailable.set(false);
          }
          return of<HttpExchangesReport | null>(null);
        }),
        finalize(() => this.loadingExchanges.set(false)),
      );
  }

  /**
   * Reloads the backend configuration through `POST /actuator/refresh`.
   *
   * The endpoint re-reads the files the application started with, re-binds its
   * configuration structs, and reports what changed. A successful call triggers
   * an immediate poll, so the footer reflects the new configuration without
   * waiting for the 30 s tick; a failed one (a backend without the endpoint, or a
   * file that no longer parses) is reported through `refreshError` and leaves the
   * last known values in place.
   */
  refreshConfiguration(): Observable<ConfigurationRefresh | null> {
    this.refreshing.set(true);
    this.refreshError.set(null);
    return this.http.post<RefreshReport>(`${this.actuatorBaseUrl}/actuator/refresh`, {}).pipe(
      map((report) => configurationRefreshOf(report)),
      tap((refresh) => {
        this.lastRefresh.set(refresh);
        this.refreshRequests.next();
      }),
      catchError((error: unknown) => {
        this.refreshError.set(refreshErrorMessage(error));
        return of<ConfigurationRefresh | null>(null);
      }),
      finalize(() => this.refreshing.set(false)),
    );
  }

  /**
   * A probe path, with the group name encoded: names are path segments and may not
   * need encoding, but a name with a space would be a broken URL otherwise.
   */
  private healthGroupUrl(name: string): string {
    return `${this.actuatorBaseUrl}/actuator/health/${encodeURIComponent(name)}`;
  }
}

/** Reads the refresh payload, tolerating a backend that omits optional fields. */
function configurationRefreshOf(report: RefreshReport): ConfigurationRefresh {
  const changedKeys = Array.isArray(report.changedKeys) ? report.changedKeys : [];
  return {
    changedKeys,
    profilesChanged: report.profilesChanged === true,
    rebound: Array.isArray(report.rebound) ? report.rebound : [],
    failedRebinds: Object.keys(report.rebindErrors ?? {}).length,
  };
}

/**
 * Turns one control answer into the sentence the panel shows.
 *
 * The action is what the panel asked for; the state is what the scheduler did,
 * and the two are not always the same word — `run` on a parked job leaves it
 * parked, and `resume` on a job that was never parked leaves it scheduled.
 */
function jobControlStatusOf(
  name: string,
  action: JobAction,
  answer: JobDescription | RemovedJob,
): string {
  if ((answer as RemovedJob).state === 'removed') {
    return `La tarea «${name}» ya no está registrada`;
  }
  const state = (answer as JobDescription).state ?? '';
  const verb =
    action === 'run'
      ? 'lanzada ahora'
      : action === 'pause'
        ? 'en pausa'
        : state === 'scheduled' || state === 'stopped'
          ? 'reanudada cuando el planificador arranque'
          : 'reanudada';
  return `Tarea «${name}» ${verb}`;
}

/** Turns a failed control call into a sentence naming the reason. */
function jobControlErrorMessage(name: string, error: unknown): string {
  if (error instanceof HttpErrorResponse) {
    if (error.status === 404) {
      return `No hay ninguna tarea «${name}» registrada`;
    }
    if (error.status === 501) {
      return 'El backend no tiene contexto de aplicación: no hay planificador que controlar';
    }
    if (error.status === 0) {
      return 'Sin conexión con el backend';
    }
    // A `500` carries the scheduler's own message — a missing runtime, say —, and
    // that message is worth more than the status code it came with.
    const reason = (error.error as { error?: string } | null)?.error;
    return typeof reason === 'string' && reason.length > 0
      ? `No se pudo actuar sobre «${name}»: ${reason}`
      : `No se pudo actuar sobre «${name}»: error ${error.status}`;
  }
  return `No se pudo actuar sobre «${name}»: error inesperado`;
}

/** Turns a failed reload into a sentence for the footer. */
function refreshErrorMessage(error: unknown): string {
  if (error instanceof HttpErrorResponse) {
    if (error.status === 501) {
      return 'el backend no expone /actuator/refresh';
    }
    if (error.status === 0) {
      return 'sin conexión con el backend';
    }
    return `error ${error.status}`;
  }
  return 'error inesperado';
}

/** Reads the sources of `/actuator/env`, dropping the ones without values. */
function propertySourcesOf(report: EnvironmentReport | null): PropertySource[] {
  const sources = report?.propertySources;
  if (!Array.isArray(sources)) {
    return [];
  }
  const parsed: PropertySource[] = [];
  for (const source of sources) {
    const name = typeof source?.name === 'string' ? source.name : '';
    const properties = Object.entries(source?.properties ?? {})
      .map(([key, entry]) => ({
        key,
        value: entry?.value ?? '',
        origin: entry?.origin ?? name,
      }))
      .sort((left, right) => left.key.localeCompare(right.key));
    if (name && properties.length > 0) {
      parsed.push({ name, properties });
    }
  }
  return parsed;
}

/** Reads the bound structs of `/actuator/configprops`, in backend order. */
function boundPrefixesOf(report: ConfigPropsReport | null): BoundPrefix[] {
  const prefixes = report?.prefixes;
  if (!Array.isArray(prefixes)) {
    return [];
  }
  return prefixes
    .filter((entry) => typeof entry?.prefix === 'string' && entry.prefix.length > 0)
    .map((entry) => ({
      prefix: entry.prefix as string,
      type: entry.type ?? '',
      properties: Object.entries(entry.properties ?? {})
        .map(([key, value]) => ({ key, value: String(value) }))
        .sort((left, right) => left.key.localeCompare(right.key)),
    }));
}

/** Narrows an optional cache name to a usable one. */
function isName(name: string | undefined): name is string {
  return typeof name === 'string' && name.length > 0;
}

/** Reads `/actuator/caches` into the two numbers the footer shows. */
function cacheSummaryOf(report: CachesReport): CacheSummary | null {
  const caches = report?.caches;
  if (!Array.isArray(caches)) {
    return null;
  }
  const entries = caches.reduce(
    (total, cache) => total + (typeof cache?.entries === 'number' ? cache.entries : 0),
    0,
  );
  let hits = 0;
  let requests = 0;
  for (const cache of caches) {
    const ratio = cache?.statistics?.hitRatio;
    const lookups = cache?.statistics?.requests;
    if (typeof ratio === 'number' && typeof lookups === 'number' && lookups > 0) {
      hits += ratio * lookups;
      requests += lookups;
    }
  }
  return {
    caches: caches.length,
    entries,
    hitRatio: requests > 0 ? hits / requests : null,
  };
}

/** Turns a failed clear into a sentence for the footer. */
function clearErrorMessage(error: unknown): string {
  if (error instanceof HttpErrorResponse) {
    if (error.status === 501) {
      return 'el backend no expone /actuator/caches';
    }
    if (error.status === 0) {
      return 'sin conexión con el backend';
    }
    return `error ${error.status}`;
  }
  return 'error inesperado';
}

function propertySourceCounts(report: EnvironmentReport): PropertySourceCounts | null {
  const sources = report.propertySources;
  if (!Array.isArray(sources)) {
    return null;
  }
  const properties = sources.reduce(
    (total, source) => total + Object.keys(source?.properties ?? {}).length,
    0,
  );
  return { sources: sources.length, properties };
}

function conditionCounts(report: ConditionsReport): ConditionCounts | null {
  const context = report.contexts?.['application'];
  if (!context) {
    return null;
  }
  return {
    positive: matchedNames(context.positiveMatches),
    negative: matchedNames(context.negativeMatches),
  };
}

/** Each condition is recorded per evaluation, so entries count, not keys. */
function matchedNames(matches: Record<string, unknown[]> | undefined): number {
  return Object.values(matches ?? {}).reduce(
    (total, evaluations) => total + (evaluations?.length ?? 0),
    0,
  );
}

function rootLevelOf(report: LoggersReport): string | null {
  const level = report.loggers?.['ROOT']?.effectiveLevel;
  return typeof level === 'string' && level.length > 0 ? level : null;
}

function beansOf(report: BeansReport): number {
  return (report.beans ?? []).length;
}

function jobSummaryOf(report: JobsReport): { count: number; executions: number } {
  const jobs = report.jobs ?? [];
  return {
    count: jobs.length,
    executions: jobs.reduce(
      (total, job) => total + (typeof job.executions === 'number' ? job.executions : 0),
      0,
    ),
  };
}

function eventCountOf(report: EventsReport): number {
  return (report.events ?? []).reduce(
    (total, event) => total + (typeof event.publications === 'number' ? event.publications : 0),
    0,
  );
}

/** The tag keys a metric read describes, sorted; `[]` when it is untagged. */
function metricTagKeysOf(snapshot: MetricSnapshot): string[] {
  return (snapshot.availableTags ?? [])
    .map((tag) => tag.tag)
    .filter((tag): tag is string => typeof tag === 'string')
    .sort();
}

function requestCountOf(snapshot: MetricSnapshot): number | null {
  const measurements = snapshot.measurements ?? [];
  const count =
    measurements.find((measurement) => measurement.statistic === 'COUNT') ?? measurements[0];
  return typeof count?.value === 'number' ? count.value : null;
}
