import { ChangeDetectionStrategy, Component, DestroyRef, inject } from '@angular/core';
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
