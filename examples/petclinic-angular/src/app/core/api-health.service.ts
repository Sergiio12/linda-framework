import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { computed, DestroyRef, inject, Injectable, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { catchError, forkJoin, map, Observable, of, switchMap, timer } from 'rxjs';
import { environment } from '../../environments/environment';

export type ApiHealthState = 'checking' | 'online' | 'degraded' | 'offline';

interface HealthReport {
  status: 'UP' | 'DOWN';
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

/**
 * Polls the Linda actuator and exposes the REST API status, the application
 * identity, and the backend request counter to the UI.
 *
 * Health failures drive `state`; `/actuator/info`, `/actuator/metrics`, and the
 * Linda extension `/actuator/events` are best-effort, so a backend built without
 * those endpoints still reports its status instead of going offline.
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
  /** Active backend profiles reported as `spring.profiles`, or `null`. */
  readonly activeProfiles = signal<string | null>(null);
  /** Whole seconds the backend has been running, or `null` when unknown. */
  readonly uptimeSeconds = signal<number | null>(null);
  /** Publications summed over every event type, or `null` when unknown. */
  readonly eventCount = signal<number | null>(null);
  /** `name version` label for headers and footers. */
  readonly applicationLabel = computed(() => {
    const name = this.applicationName();
    const version = this.applicationVersion();
    if (name && version) return `${name} ${version}`;
    return name ?? version;
  });
  private readonly http = inject(HttpClient);
  private readonly actuatorBaseUrl = environment.actuatorBaseUrl.replace(/\/+$/, '');
  private started = false;

  startPolling(destroyRef: DestroyRef): void {
    if (this.started) return;
    this.started = true;

    timer(0, 30_000)
      .pipe(
        switchMap(() =>
          forkJoin({
            health: this.healthState(),
            info: this.http
              .get<InfoReport>(`${this.actuatorBaseUrl}/actuator/info`)
              .pipe(catchError(() => of(null))),
            requestCount: this.http
              .get<MetricSnapshot>(
                `${this.actuatorBaseUrl}/actuator/metrics/linda_http_requests_total`,
              )
              .pipe(
                map((snapshot) => requestCountOf(snapshot)),
                catchError(() => of(null)),
              ),
            events: this.http.get<EventsReport>(`${this.actuatorBaseUrl}/actuator/events`).pipe(
              map((report) => eventCountOf(report)),
              catchError(() => of(null)),
            ),
          }),
        ),
        takeUntilDestroyed(destroyRef),
      )
      .subscribe(({ health, info, requestCount, events }) => {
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
          this.requestCount.set(requestCount);
        }
        // A backend without the Linda extension keeps the last known total.
        if (events !== null) {
          this.eventCount.set(events);
        }
      });
  }

  private healthState(): Observable<ApiHealthState> {
    return this.http.get<HealthReport>(`${this.actuatorBaseUrl}/actuator/health`).pipe(
      map((report): ApiHealthState => (report.status === 'UP' ? 'online' : 'degraded')),
      catchError((error: unknown) =>
        of<ApiHealthState>(
          error instanceof HttpErrorResponse && error.status === 503 ? 'degraded' : 'offline',
        ),
      ),
    );
  }
}

function eventCountOf(report: EventsReport): number {
  return (report.events ?? []).reduce(
    (total, event) => total + (typeof event.publications === 'number' ? event.publications : 0),
    0,
  );
}

function requestCountOf(snapshot: MetricSnapshot): number | null {
  const measurements = snapshot.measurements ?? [];
  const count =
    measurements.find((measurement) => measurement.statistic === 'COUNT') ?? measurements[0];
  return typeof count?.value === 'number' ? count.value : null;
}
