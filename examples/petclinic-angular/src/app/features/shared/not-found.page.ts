import { ChangeDetectionStrategy, Component } from '@angular/core';
import { RouterLink } from '@angular/router';

@Component({
  selector: 'app-not-found-page',
  imports: [RouterLink],
  template: `
    <section class="not-found">
      <span class="not-found-icon" aria-hidden="true">🐾</span>
      <p class="eyebrow">ERROR 404 · PÁGINA NO ENCONTRADA</p>
      <h1>Esta huella<br /><em>se perdió.</em></h1>
      <p>La página que buscas ya no está aquí. Volvamos con los pacientes.</p>
      <a class="button button--dark" routerLink="/pets"
        >Volver a la clínica <span aria-hidden="true">↗</span></a
      >
    </section>
  `,
  styles: `
    .not-found {
      width: min(680px, calc(100% - 3rem));
      margin: 0 auto;
      padding: 8rem 0;
      text-align: center;
    }
    .not-found-icon {
      display: grid;
      width: 72px;
      height: 72px;
      place-items: center;
      margin: 0 auto 1.4rem;
      border-radius: 24px;
      background: #eaf0e6;
      font-size: 2.3rem;
    }
    .eyebrow {
      color: #718073;
      font-size: 0.68rem;
      font-weight: 800;
      letter-spacing: 0.13em;
    }
    h1 {
      margin: 0.6rem 0;
      font-family: var(--font-display);
      font-size: clamp(3rem, 8vw, 5rem);
      font-weight: 600;
      letter-spacing: -0.08em;
      line-height: 1;
    }
    h1 em {
      color: #c87559;
      font-family: Georgia, serif;
      font-weight: 400;
    }
    p:not(.eyebrow) {
      max-width: 390px;
      margin: 0 auto 1.5rem;
      color: var(--muted);
      font-size: 0.9rem;
      line-height: 1.7;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class NotFoundPage {}
