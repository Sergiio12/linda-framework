import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { DestroyRef, inject, Injectable, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { catchError, map, of, switchMap, timer } from 'rxjs';
import { environment } from '../../environments/environment';

export type ApiHealthState = 'checking' | 'online' | 'degraded' | 'offline';

interface HealthReport {
  status: 'UP' | 'DOWN';
}

@Injectable({ providedIn: 'root' })
export class ApiHealthService {
  readonly state = signal<ApiHealthState>('checking');
  private readonly http = inject(HttpClient);
  private readonly actuatorBaseUrl = environment.actuatorBaseUrl.replace(/\/+$/, '');
  private started = false;

  startPolling(destroyRef: DestroyRef): void {
    if (this.started) return;
    this.started = true;

    timer(0, 30_000)
      .pipe(
        switchMap(() =>
          this.http.get<HealthReport>(`${this.actuatorBaseUrl}/actuator/health`).pipe(
            map((report): ApiHealthState => (report.status === 'UP' ? 'online' : 'degraded')),
            catchError((error: unknown) =>
              of<ApiHealthState>(
                error instanceof HttpErrorResponse && error.status === 503 ? 'degraded' : 'offline',
              ),
            ),
          ),
        ),
        takeUntilDestroyed(destroyRef),
      )
      .subscribe((state) => this.state.set(state));
  }
}
