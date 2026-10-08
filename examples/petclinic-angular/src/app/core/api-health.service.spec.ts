import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { DestroyRef } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ApiHealthService } from './api-health.service';

describe('ApiHealthService', () => {
  let service: ApiHealthService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiHealthService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    http.verify();
    vi.useRealTimers();
  });

  /** Answers the info and metrics requests that accompany every health poll. */
  function flushActuatorDetails(
    info: object = {
      app: { name: 'petclinic-rust', version: '0.1.0' },
      spring: { uptime: '125', profiles: 'dev,local' },
    },
    requestCount: object = {
      name: 'linda_http_requests_total',
      kind: 'counter',
      measurements: [{ statistic: 'COUNT', value: 42.0 }],
      availableTags: [
        { tag: 'uri', values: ['/api/v1/pets'] },
        { tag: 'method', values: ['GET'] },
        { tag: 'application', values: ['petclinic'] },
        { tag: 'status', values: ['200'] },
        { tag: 'instance', values: ['petclinic-rust-1'] },
      ],
    },
    events: object = {
      events: [
        { type: 'PetSaved', listeners: 2, publications: 3 },
        { type: 'PetDeleted', listeners: 1, publications: 1 },
      ],
    },
    jobs: object = {
      jobs: [
        { name: 'heartbeat', executions: 4, failures: 0 },
        { name: 'pet_inventory', executions: 2, failures: 1 },
      ],
    },
    beans: object = {
      beans: [
        { name: 'pet_repository', type: 'String', scope: 'singleton', dependencies: [] },
        { name: 'pet_service', type: 'u8', scope: 'singleton', dependencies: [] },
        { name: 'demo_dataset', type: 'DemoDataset', scope: 'singleton', dependencies: [] },
      ],
    },
    loggers: object = {
      levels: ['TRACE', 'DEBUG', 'INFO', 'WARN', 'ERROR', 'OFF'],
      loggers: {
        ROOT: { configuredLevel: 'DEBUG', effectiveLevel: 'DEBUG' },
        petclinic_rust: { configuredLevel: null, effectiveLevel: 'DEBUG' },
      },
    },
    conditions: object = {
      contexts: {
        application: {
          positiveMatches: {
            'petclinic.audit-trail': [
              { condition: 'profile any(["dev"])', message: 'active profiles are [dev]' },
              {
                condition: 'missing component `petclinic_rust::AuditTrail`',
                message: 'component `petclinic_rust::AuditTrail` is not registered',
              },
            ],
            demo_dataset: [
              { condition: 'profile any(["dev", "!prod"])', message: 'active profiles are [dev]' },
            ],
          },
          negativeMatches: {
            'linda.queue': [{ condition: 'property `queue.url` is set', message: 'unset' }],
          },
          unconditionalClasses: [],
        },
      },
    },
    environment: object = {
      activeProfiles: ['dev', 'local'],
      propertySources: [
        {
          name: 'linda.environment',
          properties: {
            'server.address': { value: '127.0.0.1:9090', origin: 'linda.environment' },
          },
        },
        {
          name: 'application-dev.toml',
          properties: {
            'logging.level': { value: 'debug', origin: 'application-dev.toml' },
          },
        },
        {
          name: 'application.toml',
          properties: {
            'application.name': { value: 'petclinic-rust', origin: 'application.toml' },
            'database.url': { value: 'file.db', origin: 'application.toml' },
          },
        },
      ],
    },
    caches: object = {
      caches: [{ name: 'pets', entries: 1, statistics: { requests: 2, hitRatio: 0.5 } }],
    },
    logFile: object = {
      path: 'logs/petclinic.log',
      size: 128,
      lines: 2,
      returned: 2,
      truncated: false,
      content: 'INFO app one\nINFO app two\n',
    },
  ): void {
    http.expectOne('/actuator/info').flush(info);
    http.expectOne('/actuator/metrics/linda_http_requests_total').flush(requestCount);
    http.expectOne('/actuator/events').flush(events);
    http.expectOne('/actuator/caches').flush(caches);
    http.expectOne('/actuator/jobs').flush(jobs);
    http.expectOne('/actuator/beans').flush(beans);
    http.expectOne('/actuator/loggers').flush(loggers);
    http.expectOne('/actuator/conditions').flush(conditions);
    http.expectOne('/actuator/env').flush(environment);
    http
      .expectOne('/actuator/logfile?format=json&lines=200')
      .flush(logFile, { status: 200, statusText: 'OK' });
  }

  describe('the health probes', () => {
    /** Starts a poll and answers the aggregate report the probes hang from. */
    async function pollWithHealth(health: object): Promise<void> {
      vi.useFakeTimers();
      service.startPolling(TestBed.inject(DestroyRef));
      await vi.advanceTimersByTimeAsync(0);
      http.expectOne('/actuator/health').flush(health);
      flushActuatorDetails();
    }

    it('reads one probe per group the aggregate announces', async () => {
      await pollWithHealth({ status: 'UP', groups: ['liveness', 'database'] });

      http.expectOne('/actuator/health/liveness').flush({ status: 'UP', components: {} });
      http
        .expectOne('/actuator/health/database')
        .flush({ status: 'UP', components: { sqlite: { status: 'UP' } } });

      expect(service.healthGroups()).toEqual([
        { name: 'liveness', status: 'UP', failing: [] },
        { name: 'database', status: 'UP', failing: [] },
      ]);
      expect(service.healthGroupsAvailable()).toBe(true);
    });

    it('reads a probe that is down from the body of its 503', async () => {
      await pollWithHealth({ status: 'DOWN', groups: ['readiness'] });

      // A probe that says no answers `503` with the same document a `200` carries,
      // so the failing component and its detail survive the error channel.
      http.expectOne('/actuator/health/readiness').flush(
        {
          status: 'DOWN',
          components: {
            sqlite: { status: 'UP' },
            cache: { status: 'DOWN', details: 'rebuilding' },
          },
        },
        { status: 503, statusText: 'Service Unavailable' },
      );

      expect(service.healthGroups()).toEqual([
        { name: 'readiness', status: 'DOWN', failing: ['cache: rebuilding'] },
      ]);
    });

    it('reads the probes of a degraded backend, which is where they matter most', async () => {
      vi.useFakeTimers();
      service.startPolling(TestBed.inject(DestroyRef));
      await vi.advanceTimersByTimeAsync(0);
      // The aggregate itself is `503`: the state is degraded and the document says
      // which probes exist.
      http
        .expectOne('/actuator/health')
        .flush(
          { status: 'DOWN', groups: ['database'], components: { database: { status: 'DOWN' } } },
          { status: 503, statusText: 'Service Unavailable' },
        );
      flushActuatorDetails();
      http
        .expectOne('/actuator/health/database')
        .flush(
          { status: 'DOWN', components: { database: { status: 'DOWN', details: 'locked' } } },
          { status: 503, statusText: 'Service Unavailable' },
        );

      expect(service.state()).toBe('degraded');
      expect(service.healthGroups()).toEqual([
        { name: 'database', status: 'DOWN', failing: ['database: locked'] },
      ]);
    });

    it('reports a probe that cannot be read at all as unknown', async () => {
      await pollWithHealth({ status: 'UP', groups: ['database'] });

      http
        .expectOne('/actuator/health/database')
        .flush(
          { detail: 'GET /actuator/health/database is not mapped' },
          { status: 404, statusText: 'Not Found' },
        );

      // A probe without an answer is not a probe that says no.
      expect(service.healthGroups()).toEqual([
        { name: 'database', status: 'UNKNOWN', failing: [] },
      ]);
    });

    it('shows no chips for a backend that announces no groups', async () => {
      await pollWithHealth({ status: 'UP' });

      expect(service.healthGroups()).toEqual([]);
      expect(service.healthGroupsAvailable()).toBe(false);
      http.expectNone('/actuator/health/liveness');
    });

    it('replaces the list whole, so a probe that stopped existing stops showing', async () => {
      await pollWithHealth({ status: 'UP', groups: ['database'] });
      http.expectOne('/actuator/health/database').flush({ status: 'UP', components: {} });
      expect(service.healthGroups()).toHaveLength(1);

      await vi.advanceTimersByTimeAsync(30_000);
      http.expectOne('/actuator/health').flush({ status: 'UP', groups: [] });
      flushActuatorDetails();

      expect(service.healthGroups()).toEqual([]);
    });
  });

  it('polls the same-origin health endpoint and reports an online API', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    const request = http.expectOne('/actuator/health');
    expect(request.request.method).toBe('GET');
    request.flush({ status: 'UP' });
    flushActuatorDetails();

    expect(service.state()).toBe('online');
    // The probes travel with the poll, so the footer chips move with it; this
    // backend announces none, which is a footer without chips and not an error.
    expect(service.healthGroups()).toEqual([]);
  });

  it('publishes the application identity and request counter from the actuator', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    expect(service.applicationName()).toBe('petclinic-rust');
    expect(service.applicationVersion()).toBe('0.1.0');
    expect(service.applicationLabel()).toBe('petclinic-rust 0.1.0');
    expect(service.requestCount()).toBe(42);
    // The labels come sorted, so the footer's tooltip reads the same on every poll
    // whatever order the backend listed them in.
    expect(service.requestTags()).toEqual(['application', 'instance', 'method', 'status', 'uri']);
    expect(service.activeProfiles()).toBe('dev,local');
    expect(service.uptimeSeconds()).toBe(125);
    expect(service.eventCount()).toBe(4);
    expect(service.jobCount()).toBe(2);
    expect(service.jobExecutions()).toBe(6);
    expect(service.beanCount()).toBe(3);
    expect(service.rootLogLevel()).toBe('DEBUG');
    // One evaluation per condition: three positive and one negative in the stub.
    expect(service.conditions()).toEqual({ positive: 3, negative: 1 });
    // Four values spread over three sources, which is what the footer reports.
    expect(service.propertySources()).toEqual({ sources: 3, properties: 4 });
  });

  it('counts condition evaluations per entry and ignores empty reports', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails({}, {}, { events: [] }, { jobs: [] }, { beans: [] }, {}, {});

    expect(service.conditions()).toBeNull();
  });

  it('reads the root log level and ignores unusable loggers payloads', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails(
      {},
      { measurements: [{ statistic: 'COUNT', value: 1 }] },
      { events: [] },
      { jobs: [] },
      { beans: [] },
      { loggers: { ROOT: { effectiveLevel: '' } } },
    );

    expect(service.rootLogLevel()).toBeNull();
  });

  it('counts the beans registered by the profile-gated context', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails(
      {},
      { measurements: [{ statistic: 'COUNT', value: 1 }] },
      { events: [] },
      { jobs: [] },
      { beans: [] },
    );

    expect(service.beanCount()).toBe(0);
    expect(service.eventCount()).toBe(0);
  });

  it('sums job runs and tolerates jobs without counters', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails(
      {},
      { measurements: [{ statistic: 'COUNT', value: 1 }] },
      { events: [] },
      {
        jobs: [
          { name: 'heartbeat', executions: 5 },
          // A job whose cadence the deployment moved, with no counters yet.
          { name: 'idle', overridden: true, timing: 'cron', cron: '0 0 3 * * *', zone: 'UTC' },
        ],
      },
    );

    expect(service.jobCount()).toBe(2);
    expect(service.jobExecutions()).toBe(5);
  });

  it('sums event publications and treats unusable payloads as zero', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    http.expectOne('/actuator/info').flush({ app: { name: 'petclinic-rust' } });
    http
      .expectOne('/actuator/metrics/linda_http_requests_total')
      .flush({ measurements: [{ statistic: 'COUNT', value: 1 }] });
    http.expectOne('/actuator/events').flush({
      events: [
        { type: 'PetSaved', listeners: 2, publications: 7 },
        { type: 'PetDeleted' },
        { listeners: 1 },
      ],
    });
    http.expectOne('/actuator/jobs').flush({ jobs: [] });
    http.expectOne('/actuator/beans').flush({ beans: [] });
    http.expectOne('/actuator/loggers').flush({ loggers: { ROOT: { effectiveLevel: 'INFO' } } });
    http
      .expectOne('/actuator/conditions')
      .flush({ contexts: { application: { positiveMatches: {}, negativeMatches: {} } } });
    http.expectOne('/actuator/env').flush({ activeProfiles: [], propertySources: [] });
    http.expectOne('/actuator/caches').flush({ caches: [] });
    http.expectOne('/actuator/logfile?format=json&lines=200').flush({
      path: 'logs/petclinic.log',
      size: 0,
      lines: 0,
      returned: 0,
      truncated: false,
      content: '',
    });

    expect(service.eventCount()).toBe(7);
    expect(service.conditions()).toEqual({ positive: 0, negative: 0 });
    // An environment without sources leaves the footer without the property chip.
    expect(service.propertySources()).toBeNull();
    expect(service.rootLogLevel()).toBe('INFO');
    expect(service.beanCount()).toBe(0);
    expect(service.jobCount()).toBe(0);
    expect(service.jobExecutions()).toBe(0);
  });

  it('ignores a missing spring section and malformed uptime', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails({ app: { name: 'petclinic-rust' }, spring: { uptime: 'unknown' } });

    expect(service.activeProfiles()).toBeNull();
    expect(service.uptimeSeconds()).toBeNull();
    expect(service.applicationLabel()).toBe('petclinic-rust');
  });

  it('reads the metric count without relying on the statistic order', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails(
      {},
      {
        measurements: [
          { statistic: 'TOTAL_TIME', value: 0.5 },
          { statistic: 'COUNT', value: 7.0 },
        ],
      },
    );

    expect(service.requestCount()).toBe(7);
    expect(service.applicationLabel()).toBeNull();
    expect(service.activeProfiles()).toBeNull();
  });

  it('keeps the last known details when info or metrics are unavailable', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    await vi.advanceTimersByTimeAsync(30_000);
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    http.expectOne('/actuator/info').flush({}, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/metrics/linda_http_requests_total')
      .flush({ error: 'unknown metric' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/events')
      .flush({ error: 'no context' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/jobs')
      .flush({ error: 'no context' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/beans')
      .flush({ error: 'no context' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/loggers')
      .flush({ error: 'no registry' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/conditions')
      .flush({ error: 'no context' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/env')
      .flush({ error: 'no context' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/caches')
      .flush({ error: 'no manager' }, { status: 404, statusText: 'Not Found' });
    http
      .expectOne('/actuator/logfile?format=json&lines=200')
      .flush({ message: 'no log file' }, { status: 404, statusText: 'Not Found' });

    // A backend without `logging.file.name` answers 404, which the panel reports as
    // "not configured", not as a failure.
    expect(service.logFileAvailable()).toBe(false);

    expect(service.state()).toBe('online');
    expect(service.applicationLabel()).toBe('petclinic-rust 0.1.0');
    expect(service.requestCount()).toBe(42);
    expect(service.eventCount()).toBe(4);
    expect(service.jobExecutions()).toBe(6);
    expect(service.beanCount()).toBe(3);
    expect(service.rootLogLevel()).toBe('DEBUG');
    expect(service.conditions()).toEqual({ positive: 3, negative: 1 });
    // A failed request keeps the last known source counts.
    expect(service.propertySources()).toEqual({ sources: 3, properties: 4 });
  });

  it('reads the log tail and asks for a specific number of lines', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    expect(service.logFileAvailable()).toBe(true);
    expect(service.logFile()).toEqual({
      path: 'logs/petclinic.log',
      size: 128,
      lines: 2,
      returned: 2,
      truncated: false,
      content: 'INFO app one\nINFO app two\n',
    });

    // The panel can ask for fewer lines: the endpoint answers the tail and says so.
    let report: unknown;
    service.loadLogFile(50).subscribe((value) => (report = value));
    http.expectOne('/actuator/logfile?format=json&lines=50').flush({
      path: 'logs/petclinic.log',
      size: 512,
      lines: 40,
      returned: 50,
      truncated: true,
      content: 'WARN app last\n',
    });
    expect(report).toMatchObject({ returned: 50, truncated: true });
    expect(service.logFile()?.content).toBe('WARN app last\n');
    expect(service.readingLogFile()).toBe(false);
  });

  it('reports a backend without a log file instead of a stale tail', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();
    expect(service.logFileAvailable()).toBe(true);

    let report: unknown = 'pending';
    service.loadLogFile().subscribe((value) => (report = value));
    http
      .expectOne('/actuator/logfile?format=json&lines=200')
      .flush({ message: 'no log file' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.logFileAvailable()).toBe(false);
    // The last known tail is kept: a 404 says "no file now", not "start over".
    expect(service.logFile()?.path).toBe('logs/petclinic.log');
  });

  it('reads the startup timeline with its steps in order', async () => {
    let report: unknown;
    service.loadStartup().subscribe((value) => (report = value));
    http.expectOne('/actuator/startup').flush({
      capacity: 32,
      recorded: 2,
      dropped: 0,
      startedAt: '2026-10-08T07:31:40.000Z',
      startedAtMillis: 1_759_908_700_000,
      totalDurationMicros: 3_000,
      totalDurationMillis: 3,
      returned: 2,
      steps: [
        {
          index: 0,
          name: 'environment',
          timestamp: '2026-10-08T07:31:40.010Z',
          timestampMillis: 1_759_908_700_010,
          durationMicros: 1_000,
          durationMillis: 1,
          timeTaken: 'PT0.001S',
          details: { profiles: 'dev' },
        },
        {
          index: 1,
          name: 'http',
          timestamp: '2026-10-08T07:31:40.020Z',
          timestampMillis: 1_759_908_700_020,
          durationMicros: 2_000,
          durationMillis: 2,
          timeTaken: 'PT0.002S',
          details: { endpoints: '17' },
        },
      ],
    });

    expect(report).toMatchObject({ recorded: 2, totalDurationMicros: 3_000 });
    expect(service.startupAvailable()).toBe(true);
    expect(service.startup()?.steps.map((step) => step.name)).toEqual(['environment', 'http']);
    expect(service.startup()?.steps[1].details['endpoints']).toBe('17');
    expect(service.loadingStartup()).toBe(false);
  });

  it('reports a backend that does not keep a startup timeline instead of an empty one', async () => {
    let report: unknown = 'pending';
    service.loadStartup().subscribe((value) => (report = value));
    http
      .expectOne('/actuator/startup')
      .flush({ message: 'no startup timeline' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.startupAvailable()).toBe(false);
    expect(service.startup()).toBeNull();
    expect(service.loadingStartup()).toBe(false);
  });

  it('reads the jobs board with a cron cadence and its next run', async () => {
    let report: unknown;
    service.loadJobsBoard().subscribe((value) => (report = value));
    http.expectOne('/actuator/jobs').flush({
      jobs: [
        {
          name: 'heartbeat',
          timing: 'fixedRate',
          intervalMillis: 60_000,
          cron: null,
          zone: null,
          maxAttempts: 1,
          backoffMillis: 0,
          backoffMultiplier: 1,
          nextRun: null,
          nextRunMillis: null,
          initialDelayMillis: 0,
          state: 'running',
          executions: 3,
          failures: 0,
          lastDurationMillis: 0,
          lastError: null,
        },
        {
          name: 'morning_round',
          timing: 'cron',
          intervalMillis: null,
          cron: '0 30 8 * * MON-FRI',
          zone: null,
          nextRun: '2026-10-12T08:30:00.000Z',
          nextRunMillis: 1_791_793_800_000,
          initialDelayMillis: 0,
          state: 'running',
          executions: 0,
          failures: 2,
          lastDurationMillis: null,
          lastError: 'the round failed',
        },
        {
          name: 'local_morning',
          timing: 'cron',
          overridden: true,
          intervalMillis: null,
          cron: '0 30 8 * * MON-FRI',
          zone: '+02:00',
          timeoutMillis: 30_000,
          maxAttempts: 3,
          backoffMillis: 500,
          backoffMultiplier: 2,
          nextRun: '2026-10-12T06:30:00.000Z',
          nextRunMillis: 1_791_786_600_000,
          initialDelayMillis: 0,
          state: 'running',
          executions: 0,
          failures: 0,
          lastDurationMillis: null,
          lastError: null,
        },
      ],
    });

    expect(report).toMatchObject({ executions: 3, failures: 2 });
    expect(service.jobsBoardAvailable()).toBe(true);
    expect(service.jobsBoard()?.jobs.map((job) => job.name)).toEqual([
      'heartbeat',
      'morning_round',
      'local_morning',
    ]);
    expect(service.jobsBoard()?.jobs[0].cadence).toBe('1m');
    // A cron job has no period, so its cadence is the expression itself.
    expect(service.jobsBoard()?.jobs[1].cadence).toBe('cron 0 30 8 * * MON-FRI');
    expect(service.jobsBoard()?.jobs[1].nextRun).toBe('08:30:00');
    expect(service.jobsBoard()?.jobs[1].lastError).toBe('the round failed');
    expect(service.jobsBoard()?.jobs[0].nextRun).toBeNull();
    expect(service.jobsBoard()?.jobs[0].overridden).toBe(false);
    // The zone travels in the cadence and moves the clock the instant is read in:
    // 06:30 UTC is 08:30 in the offset the expression was written for.
    expect(service.jobsBoard()?.jobs[2].cadence).toBe('cron 0 30 8 * * MON-FRI @ +02:00');
    expect(service.jobsBoard()?.jobs[2].nextRun).toBe('08:30:00');
    expect(service.jobsBoard()?.jobs[2].overridden).toBe(true);
    // The policy comes across as what a reader compares: how many attempts and how
    // long the wait between them is.
    expect(service.jobsBoard()?.jobs[0].attempts).toBe(1);
    expect(service.jobsBoard()?.jobs[0].backoff).toBe('');
    expect(service.jobsBoard()?.jobs[2].attempts).toBe(3);
    expect(service.jobsBoard()?.jobs[2].backoff).toBe('500ms');
    // A limit the macro wrote comes across as a duration; a job without one is
    // the empty string, never a fabricated zero.
    expect(service.jobsBoard()?.jobs[2].timeout).toBe('30s');
    expect(service.jobsBoard()?.jobs[0].timeout).toBe('');
    // A job that never ran has nothing in flight and nothing to show on hover.
    expect(service.jobsBoard()?.jobs[0].running).toBe(false);
    expect(service.jobsBoard()?.jobs[0].lastRuns).toBe('');
    expect(service.loadingJobsBoard()).toBe(false);
  });

  it('renders the runs of a job, newest first, with the error of a failed one', async () => {
    service.loadJobsBoard().subscribe();
    http.expectOne('/actuator/jobs').flush({
      jobs: [
        {
          name: 'sweep',
          timing: 'fixedRate',
          intervalMillis: 60_000,
          cron: null,
          zone: null,
          maxAttempts: 1,
          timeoutMillis: null,
          backoffMillis: 0,
          backoffMultiplier: 1,
          nextRun: null,
          initialDelayMillis: 0,
          state: 'running',
          inFlight: true,
          executions: 2,
          failures: 1,
          lastDurationMillis: 0,
          lastError: 'timed out after 30s',
          runs: [
            // The newest run is still going: the endpoint publishes it the moment
            // the attempt starts, and the row says so.
            {
              started: '2026-10-08T06:30:00.000Z',
              startedMillis: 1_791_444_700_000,
              durationMillis: 0,
              error: null,
            },
            {
              started: '2026-10-08T06:29:00.000Z',
              startedMillis: 1_791_444_640_000,
              durationMillis: 1_500,
              error: 'timed out after 30s',
            },
          ],
        },
      ],
    });

    const job = service.jobsBoard()?.jobs[0];
    expect(job?.running).toBe(true);
    // One line per run, newest first: the hour of the instant, how long it took,
    // and what happened — a failed run carries its own error.
    const lines = (job?.lastRuns ?? '').split('\n');
    expect(lines).toHaveLength(2);
    // `1_791_444_700_000` is 2026-10-08T07:31:40Z, which is the hour the row shows.
    expect(lines[0]).toContain('07:31:40');
    // A run still going has no duration yet, and a zero is not rendered as `0h`.
    expect(lines[0]).toContain('0ms');
    expect(lines[0]).toContain('ok');
    // A duration that is not a whole second is not rounded into one: the row says
    // what the backend measured.
    expect(lines[1]).toContain('1500ms');
    expect(lines[1]).toContain('fallo: timed out after 30s');
  });

  it('reads the per-attempt limit of every job, and no chip without one', async () => {
    service.loadJobsBoard().subscribe();
    http.expectOne('/actuator/jobs').flush({
      jobs: [
        {
          name: 'sweep',
          timing: 'fixedRate',
          intervalMillis: 60_000,
          cron: null,
          zone: null,
          maxAttempts: 3,
          // A limit is per attempt, and the panel reads it as a duration.
          timeoutMillis: 20_000,
          backoffMillis: 1000,
          backoffMultiplier: 2,
          nextRun: null,
          initialDelayMillis: 0,
          state: 'running',
          executions: 0,
          failures: 0,
          lastError: null,
        },
        {
          name: 'plain',
          timing: 'fixedRate',
          intervalMillis: 60_000,
          cron: null,
          zone: null,
          maxAttempts: 1,
          // `null` is what the backend publishes for a job with no limit, and the
          // panel must not turn it into a `0ms` chip.
          timeoutMillis: null,
          backoffMillis: 0,
          backoffMultiplier: 1,
          nextRun: null,
          initialDelayMillis: 0,
          state: 'running',
          executions: 0,
          failures: 0,
          lastError: null,
        },
      ],
    });

    expect(service.jobsBoard()?.jobs[0].timeout).toBe('20s');
    expect(service.jobsBoard()?.jobs[1].timeout).toBe('');
  });

  it('parks a job, answers with the job, and reads the board again', async () => {
    let board: unknown;
    service.controlJob('sweep', 'pause').subscribe((value) => (board = value));
    const request = http.expectOne('/actuator/jobs/sweep/pause');
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual({});
    request.flush({
      name: 'sweep',
      timing: 'fixedRate',
      intervalMillis: 60_000,
      cron: null,
      zone: null,
      timeoutMillis: 20_000,
      maxAttempts: 3,
      backoffMillis: 1000,
      backoffMultiplier: 2,
      nextRun: null,
      initialDelayMillis: 0,
      state: 'paused',
      executions: 4,
      failures: 0,
      lastError: null,
    });

    // The sentence is read from the backend's answer, and the board is read again
    // so the table shows the state that followed the action.
    expect(service.jobControlStatus()).toBe('Tarea «sweep» en pausa');
    http.expectOne('/actuator/jobs').flush({
      jobs: [
        {
          name: 'sweep',
          timing: 'fixedRate',
          intervalMillis: 60_000,
          cron: null,
          zone: null,
          timeoutMillis: 20_000,
          maxAttempts: 3,
          backoffMillis: 1000,
          backoffMultiplier: 2,
          nextRun: null,
          initialDelayMillis: 0,
          state: 'paused',
          executions: 4,
          failures: 0,
          lastError: null,
        },
      ],
    });

    expect(service.jobsBoard()?.jobs[0].state).toBe('paused');
    expect(board).toMatchObject({ jobs: [{ name: 'sweep' }] });
    expect(service.controllingJob()).toBeNull();
  });

  it('names the job a control call could not find', async () => {
    let board: unknown = 'pending';
    service.controlJob('ghost', 'resume').subscribe((value) => (board = value));
    http
      .expectOne('/actuator/jobs/ghost/resume')
      .flush(
        { error: 'no job named `ghost` is registered' },
        { status: 404, statusText: 'Not Found' },
      );
    // Even a failed action re-reads the board: the reader still learns what the
    // scheduler holds.
    http.expectOne('/actuator/jobs').flush({ jobs: [] });

    expect(service.jobControlStatus()).toBe('No hay ninguna tarea «ghost» registrada');
    expect(service.jobsBoard()?.jobs).toEqual([]);
    expect(board).toMatchObject({ jobs: [] });
    expect(service.controllingJob()).toBeNull();
  });

  it('repeats the reason a trigger could not be spawned', async () => {
    service.controlJob('sweep', 'run').subscribe();
    http.expectOne('/actuator/jobs/sweep/run').flush(
      // The backend answers `500` with the scheduler's own message, and that
      // message is what the panel shows instead of the status code.
      { error: 'no Tokio runtime is running' },
      { status: 500, statusText: 'Internal Server Error' },
    );
    http.expectOne('/actuator/jobs').flush({ jobs: [] });

    expect(service.jobControlStatus()).toBe(
      'No se pudo actuar sobre «sweep»: no Tokio runtime is running',
    );
  });

  it('reports a backend without a scheduler to control', async () => {
    service.controlJob('sweep', 'pause').subscribe();
    http
      .expectOne('/actuator/jobs/sweep/pause')
      .flush({ error: 'no application context' }, { status: 501, statusText: 'Not Implemented' });
    http.expectOne('/actuator/jobs').flush({ jobs: [] });

    expect(service.jobControlStatus()).toBe(
      'El backend no tiene contexto de aplicación: no hay planificador que controlar',
    );
  });

  it('reports a backend without the jobs board instead of an empty one', async () => {
    let report: unknown = 'pending';
    service.loadJobsBoard().subscribe((value) => (report = value));
    http
      .expectOne('/actuator/jobs')
      .flush({ message: 'unknown endpoint' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.jobsBoardAvailable()).toBe(false);
    expect(service.jobsBoard()).toBeNull();
    expect(service.loadingJobsBoard()).toBe(false);
  });

  it('reads the route table with both publishers and their rows', async () => {
    let report: unknown;
    service.loadMappings().subscribe((value) => (report = value));
    http.expectOne('/actuator/mappings').flush({
      basePath: '/actuator',
      total: 32,
      paths: 27,
      returned: 27,
      routesByOrigin: { application: 7, actuator: 25 },
      origin: null,
      mappings: [
        { path: '/api/v1/pets', methods: ['GET', 'POST'], origin: 'application', endpoint: null },
        { path: '/actuator/health', methods: ['GET'], origin: 'actuator', endpoint: 'health' },
      ],
    });

    expect(report).toMatchObject({ total: 32, paths: 27 });
    expect(service.mappingsAvailable()).toBe(true);
    expect(service.mappings()?.routesByOrigin).toEqual({ application: 7, actuator: 25 });
    expect(service.mappings()?.mappings.map((row) => row.path)).toEqual([
      '/api/v1/pets',
      '/actuator/health',
    ]);
    expect(service.mappings()?.mappings[0].methods).toEqual(['GET', 'POST']);
    expect(service.mappings()?.mappings[1].endpoint).toBe('health');
    expect(service.loadingMappings()).toBe(false);
  });

  it('sends the origin filter to the backend and keeps both totals', async () => {
    let report: unknown;
    service.loadMappings('application').subscribe((value) => (report = value));
    http.expectOne('/actuator/mappings?origin=application').flush({
      basePath: '/actuator',
      total: 7,
      paths: 3,
      returned: 3,
      routesByOrigin: { application: 7, actuator: 25 },
      origin: 'application',
      mappings: [
        { path: '/api/v1/pets', methods: ['GET', 'POST'], origin: 'application', endpoint: null },
      ],
    });

    expect(report).toMatchObject({ origin: 'application', returned: 3 });
    // The response reports both sides even when it carries one: the count of the
    // publisher that was filtered out is what tells the reader what they missed.
    expect(service.mappings()?.routesByOrigin.actuator).toBe(25);
    expect(service.mappingsAvailable()).toBe(true);
  });

  it('reports a backend without the route table instead of an empty one', async () => {
    let report: unknown = 'pending';
    service.loadMappings().subscribe((value) => (report = value));
    http
      .expectOne('/actuator/mappings')
      .flush({ message: 'unknown endpoint' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.mappingsAvailable()).toBe(false);
    expect(service.mappings()).toBeNull();
    expect(service.loadingMappings()).toBe(false);
  });

  it('reads the endpoint index and reports what is published', async () => {
    let report: unknown;
    service.loadEndpoints().subscribe((value) => (report = value));
    http.expectOne('/actuator').flush({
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
          description: 'Aggregate health',
        },
        {
          id: 'metrics',
          path: '/actuator/metrics',
          href: 'http://localhost:8080/actuator/metrics',
          methods: 'GET',
          enabled: false,
          description: 'Metric names',
        },
      ],
    });

    expect(report).toMatchObject({ exposed: 1, total: 2 });
    expect(service.endpointsAvailable()).toBe(true);
    expect(service.endpoints()?.exposure.include).toBe('health');
    expect(service.endpoints()?.endpoints[1].enabled).toBe(false);
    expect(service.loadingEndpoints()).toBe(false);
  });

  it('reports a backend that does not answer at /actuator instead of an empty list', async () => {
    let report: unknown = 'pending';
    service.loadEndpoints().subscribe((value) => (report = value));
    http
      .expectOne('/actuator')
      .flush({ message: 'not found' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.endpointsAvailable()).toBe(false);
    expect(service.endpoints()).toBeNull();
    expect(service.loadingEndpoints()).toBe(false);
  });

  it('reads the recorded exchanges and asks for a bounded number of them', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    // The record is not part of the 30 s poll: it is read when the panel opens.
    expect(service.exchanges()).toBeNull();
    expect(service.exchangesAvailable()).toBeNull();

    let report: unknown;
    service.loadExchanges().subscribe((value) => (report = value));
    http.expectOne('/actuator/httpexchanges?limit=20').flush({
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
          method: 'GET',
          uri: '/api/v1/pets?species=cat',
          status: 404,
          error: true,
          timeTaken: 'PT0.0015S',
          durationMillis: 1.5,
          durationMicros: 1_500,
          requestHeaders: [{ name: 'accept', value: 'application/json' }],
          responseHeaders: [{ name: 'content-type', value: 'application/json' }],
        },
        {
          timestamp: '2026-10-08T07:31:44.120Z',
          timestampMillis: 1_759_908_704_120,
          method: 'GET',
          uri: '/api/v1/pets',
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

    expect(report).toMatchObject({ returned: 2, dropped: 1, errors: 1 });
    expect(service.exchangesAvailable()).toBe(true);
    expect(service.exchanges()?.exchanges[0].status).toBe(404);
    expect(service.loadingExchanges()).toBe(false);

    // A smaller limit is asked for when the panel wants fewer rows.
    service.loadExchanges(5).subscribe();
    http.expectOne('/actuator/httpexchanges?limit=5').flush({
      capacity: 50,
      recorded: 3,
      dropped: 1,
      errors: 1,
      successes: 2,
      returned: 0,
      exchanges: [],
    });
    expect(service.exchanges()?.exchanges).toEqual([]);
  });

  it('reports a backend that does not record exchanges instead of a stale list', async () => {
    let report: unknown = 'pending';
    service.loadExchanges().subscribe((value) => (report = value));
    http
      .expectOne('/actuator/httpexchanges?limit=20')
      .flush({ message: 'no exchange recording' }, { status: 404, statusText: 'Not Found' });

    expect(report).toBeNull();
    expect(service.exchangesAvailable()).toBe(false);
    expect(service.exchanges()).toBeNull();
    expect(service.loadingExchanges()).toBe(false);
  });

  it('reads the symbol and its address from /actuator/qr', () => {
    let url: string | null = 'pending';
    service.loadQrCode().subscribe((value) => (url = value));

    const request = http.expectOne('/actuator/qr?format=json');
    request.flush({ url: 'http://192.168.1.20:8080', svg: '<svg/>' });

    expect(url).toBe('http://192.168.1.20:8080');
    expect(service.qrTarget()).toBe('http://192.168.1.20:8080');
    expect(service.qrAvailable()).toBe(true);
  });

  it('reports a backend without /actuator/qr instead of keeping a stale symbol', () => {
    service.loadQrCode().subscribe();

    http
      .expectOne('/actuator/qr?format=json')
      .flush(
        { message: 'GET /actuator/qr is not mapped' },
        { status: 404, statusText: 'Not Found' },
      );

    expect(service.qrTarget()).toBeNull();
    expect(service.qrAvailable()).toBe(false);
  });

  it('reads every source and bound prefix for the configuration panel', () => {
    let loaded: boolean | null = null;
    service.loadConfiguration().subscribe((value) => (loaded = value));

    http.expectOne('/actuator/env').flush({
      activeProfiles: ['dev', 'local'],
      propertySources: [
        {
          name: 'linda.environment',
          properties: {
            'server.address': { value: '127.0.0.1:9090', origin: 'linda.environment' },
          },
        },
        {
          name: 'application.toml',
          properties: {
            'database.password': { value: '****', origin: 'application.toml' },
            'application.name': { value: 'petclinic-rust', origin: 'application.toml' },
          },
        },
      ],
    });
    http.expectOne('/actuator/configprops').flush({
      prefixes: [{ prefix: 'cors', type: 'CorsProperties', properties: { 'cors.origins': '' } }],
    });

    expect(loaded).toBe(true);
    expect(service.environmentProfiles()).toEqual(['dev', 'local']);
    // Values inside a source are ordered by key, whatever order arrives.
    expect(service.sources().map((source) => source.name)).toEqual([
      'linda.environment',
      'application.toml',
    ]);
    expect(service.sources()[1].properties.map((property) => property.key)).toEqual([
      'application.name',
      'database.password',
    ]);
    expect(service.boundPrefixes()).toEqual([
      { prefix: 'cors', type: 'CorsProperties', properties: [{ key: 'cors.origins', value: '' }] },
    ]);
  });

  it('keeps the environment when the backend has no configprops endpoint', () => {
    let loaded: boolean | null = null;
    service.loadConfiguration().subscribe((value) => (loaded = value));

    http.expectOne('/actuator/env').flush({
      activeProfiles: ['dev'],
      propertySources: [
        { name: 'application.toml', properties: { 'server.port': { value: '8080' } } },
      ],
    });
    http
      .expectOne('/actuator/configprops')
      .flush({ message: 'not mapped' }, { status: 404, statusText: 'Not Found' });

    // A backend without the Linda extension still fills what it can.
    expect(loaded).toBe(true);
    expect(service.sources().length).toBe(1);
    expect(service.boundPrefixes()).toEqual([]);
  });

  it('summarises the caches with a weighted hit ratio', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    http.expectOne('/actuator/health').flush({ status: 'UP' });
    http.expectOne('/actuator/info').flush({});
    http
      .expectOne('/actuator/metrics/linda_http_requests_total')
      .flush({ measurements: [{ statistic: 'COUNT', value: 1 }] });
    http.expectOne('/actuator/events').flush({ events: [] });
    http.expectOne('/actuator/jobs').flush({ jobs: [] });
    http.expectOne('/actuator/beans').flush({ beans: [] });
    http.expectOne('/actuator/loggers').flush({ loggers: {} });
    http
      .expectOne('/actuator/conditions')
      .flush({ contexts: { application: { positiveMatches: {}, negativeMatches: {} } } });
    http.expectOne('/actuator/env').flush({ activeProfiles: [], propertySources: [] });
    http.expectOne('/actuator/caches').flush({
      caches: [
        // Ten lookups at 50% weigh ten times as much as one, so the ratio the
        // footer shows is the overall one, not an average of averages.
        { name: 'pets', entries: 3, statistics: { requests: 10, hitRatio: 0.5 } },
        // A cache nobody looked at yet has no ratio and must not skew the rest.
        { name: 'pets-by-species', entries: 2, statistics: { requests: 0, hitRatio: null } },
      ],
    });
    http.expectOne('/actuator/logfile?format=json&lines=200').flush({
      path: 'logs/petclinic.log',
      size: 0,
      lines: 0,
      returned: 0,
      truncated: false,
      content: '',
    });

    expect(service.caches()).toEqual({ caches: 2, entries: 5, hitRatio: 0.5 });
  });

  it('empties every cache named by the backend and re-polls', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    let cleared: number | null = null;
    service.clearCaches().subscribe((count) => (cleared = count));
    expect(service.clearingCaches()).toBe(true);

    http.expectOne('/actuator/caches').flush({
      caches: [{ name: 'pets' }, { name: 'pets by species' }],
    });
    // Names are percent-encoded, so a space in a cache name is still one segment.
    http.expectOne({ method: 'DELETE', url: '/actuator/caches/pets' }).flush(null);
    http.expectOne({ method: 'DELETE', url: '/actuator/caches/pets%20by%20species' }).flush(null);

    expect(cleared).toBe(2);
    expect(service.cacheClearStatus()).toBe('2 cachés vaciadas');
    expect(service.clearingCaches()).toBe(false);
    // The clear triggers an immediate poll instead of waiting for the tick.
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();
  });

  it('reports a backend without the cache endpoint without failing', () => {
    let cleared: number | null = null;
    service.clearCaches().subscribe((count) => (cleared = count));

    http
      .expectOne('/actuator/caches')
      .flush({ message: 'not mapped' }, { status: 501, statusText: 'Not Implemented' });

    expect(cleared).toBe(0);
    expect(service.cacheClearStatus()).toBe(
      'No se pudo vaciar: el backend no expone /actuator/caches',
    );
    expect(service.clearingCaches()).toBe(false);
  });

  it('treats an empty manager as a successful no-op', () => {
    let cleared: number | null = null;
    service.clearCaches().subscribe((count) => (cleared = count));

    http.expectOne('/actuator/caches').flush({ caches: [] });

    expect(cleared).toBe(0);
    expect(service.cacheClearStatus()).toBe('No hay cachés que vaciar');
    // Nothing was emptied, so no clear request was sent at all.
    http.expectNone({ method: 'DELETE' });
  });

  it('posts a refresh and re-polls so the footer sees the reloaded values', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    service.refreshConfiguration().subscribe();
    expect(service.refreshing()).toBe(true);
    const refresh = http.expectOne({ method: 'POST', url: '/actuator/refresh' });
    expect(refresh.request.body).toEqual({});
    refresh.flush({
      refreshed: true,
      changedKeys: ['cache.enabled', 'server.port'],
      profilesChanged: false,
      rebound: ['PetclinicProperties'],
      rebindErrors: { QueueProperties: 'missing configuration property `queue.url`' },
    });

    expect(service.lastRefresh()).toEqual({
      changedKeys: ['cache.enabled', 'server.port'],
      profilesChanged: false,
      rebound: ['PetclinicProperties'],
      failedRebinds: 1,
    });
    expect(service.refreshError()).toBeNull();
    expect(service.refreshing()).toBe(false);

    // The reload triggers an immediate poll instead of waiting for the 30 s tick.
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();
    expect(service.propertySources()).toEqual({ sources: 3, properties: 4 });
  });

  it('reports a backend without the refresh endpoint without losing its values', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http.expectOne('/actuator/health').flush({ status: 'UP' });
    flushActuatorDetails();

    service.refreshConfiguration().subscribe();
    http
      .expectOne({ method: 'POST', url: '/actuator/refresh' })
      .flush(
        { message: 'no configuration sources are attached to the actuator' },
        { status: 501, statusText: 'Not Implemented' },
      );

    expect(service.refreshError()).toBe('el backend no expone /actuator/refresh');
    expect(service.refreshing()).toBe(false);
    expect(service.lastRefresh()).toBeNull();
    // The last known configuration survives a failed reload.
    expect(service.propertySources()).toEqual({ sources: 3, properties: 4 });
  });

  it('marks a degraded response and treats network errors as offline', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http
      .expectOne('/actuator/health')
      .flush({}, { status: 503, statusText: 'Service Unavailable' });
    flushActuatorDetails();
    expect(service.state()).toBe('degraded');

    await vi.advanceTimersByTimeAsync(30_000);
    http.expectOne('/actuator/health').error(new ProgressEvent('error'));
    flushActuatorDetails();
    expect(service.state()).toBe('offline');
  });

  it('only treats HTTP 503 as degraded', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http
      .expectOne('/actuator/health')
      .flush({}, { status: 500, statusText: 'Internal Server Error' });
    flushActuatorDetails();

    expect(service.state()).toBe('offline');
    expect(service.state()).not.toBe('checking');
  });
});
