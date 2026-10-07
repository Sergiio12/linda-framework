import { ChangeDetectionStrategy, Component, computed, DestroyRef, inject } from '@angular/core';
import { RouterLink, RouterLinkActive, RouterOutlet } from '@angular/router';
import { ApiHealthService } from './core/api-health.service';

@Component({
  selector: 'app-root',
  imports: [RouterLink, RouterLinkActive, RouterOutlet],
  templateUrl: './app.html',
  styleUrl: './app.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class App {
  readonly apiHealth = inject(ApiHealthService);
  /** `name version · N peticiones`, empty while the actuator has no data. */
  readonly backendLabel = computed(() => {
    const parts: string[] = [];
    const application = this.apiHealth.applicationLabel();
    const requests = this.apiHealth.requestCount();
    if (application) parts.push(application);
    if (requests !== null) parts.push(`${requests} peticiones`);
    return parts.join(' · ');
  });
  private readonly destroyRef = inject(DestroyRef);

  constructor() {
    this.apiHealth.startPolling(this.destroyRef);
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
