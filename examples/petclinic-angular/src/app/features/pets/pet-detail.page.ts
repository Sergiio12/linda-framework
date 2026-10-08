import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { apiErrorMessage } from '../../core/api-problem';
import { Pet, speciesEmoji, speciesLabel, speciesTone } from '../../core/pet';
import { PetApiService } from '../../core/pet-api.service';

@Component({
  selector: 'app-pet-detail-page',
  imports: [RouterLink],
  templateUrl: './pet-detail.page.html',
  styleUrl: './pet-detail.page.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PetDetailPage {
  private readonly api = inject(PetApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);

  readonly pet = signal<Pet | null>(null);
  readonly loading = signal(true);
  readonly deleting = signal(false);
  readonly error = signal('');
  readonly emoji = speciesEmoji;
  readonly label = speciesLabel;
  readonly tone = speciesTone;
  private readonly id = Number(this.route.snapshot.paramMap.get('id'));

  constructor() {
    void this.loadPet();
  }

  async loadPet(): Promise<void> {
    if (!Number.isSafeInteger(this.id) || this.id < 1) {
      this.error.set('El identificador de mascota no es válido.');
      this.loading.set(false);
      return;
    }

    this.loading.set(true);
    this.error.set('');
    try {
      this.pet.set(await firstValueFrom(this.api.get(this.id)));
    } catch (error: unknown) {
      this.error.set(apiErrorMessage(error));
    } finally {
      this.loading.set(false);
    }
  }

  async deletePet(): Promise<void> {
    const pet = this.pet();
    if (!pet || this.deleting()) return;
    if (!window.confirm(`¿Eliminar la ficha de ${pet.name}? Esta acción no se puede deshacer.`)) {
      return;
    }

    this.deleting.set(true);
    this.error.set('');
    try {
      await firstValueFrom(this.api.delete(pet.id));
      await this.router.navigate(['/pets']);
    } catch (error: unknown) {
      this.error.set(apiErrorMessage(error));
      this.deleting.set(false);
    }
  }
}
