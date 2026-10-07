import { ChangeDetectionStrategy, Component, computed, DestroyRef, inject } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { ApiHealthService } from './core/api-health.service';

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
  private readonly destroyRef = inject(DestroyRef);

  constructor() {
    this.apiHealth.startPolling(this.destroyRef);
  }

  /** Reloads the backend configuration without restarting it. */
  reloadConfiguration(): void {
    this.apiHealth.refreshConfiguration().pipe(takeUntilDestroyed(this.destroyRef)).subscribe();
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
