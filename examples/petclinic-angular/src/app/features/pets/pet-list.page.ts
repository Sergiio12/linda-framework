import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { RouterLink } from '@angular/router';
import { apiErrorMessage } from '../../core/api-problem';
import { Pet, speciesEmoji, speciesLabel, speciesTone } from '../../core/pet';
import { PetApiService } from '../../core/pet-api.service';

@Component({
  selector: 'app-pet-list-page',
  imports: [RouterLink],
  templateUrl: './pet-list.page.html',
  styleUrl: './pet-list.page.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PetListPage {
  private readonly api = inject(PetApiService);

  readonly pets = signal<Pet[]>([]);
  readonly loading = signal(true);
  readonly error = signal('');
  readonly searchQuery = signal('');
  readonly speciesFilter = signal('all');
  readonly filteredPets = computed(() => {
    const query = this.searchQuery().trim().toLocaleLowerCase();
    const selectedSpecies = this.speciesFilter();

    return [...this.pets()]
      .filter((pet) => {
        const matchesSpecies = selectedSpecies === 'all' || pet.species === selectedSpecies;
        const matchesSearch =
          !query || `${pet.name} ${pet.species} ${pet.id}`.toLocaleLowerCase().includes(query);
        return matchesSpecies && matchesSearch;
      })
      .sort((left, right) => left.name.localeCompare(right.name, 'es'));
  });
  readonly speciesOptions = computed(() =>
    [...new Set(this.pets().map((pet) => pet.species))].sort((left, right) =>
      speciesLabel(left).localeCompare(speciesLabel(right), 'es'),
    ),
  );
  readonly hasFilters = computed(
    () => this.searchQuery().trim().length > 0 || this.speciesFilter() !== 'all',
  );

  constructor() {
    void this.loadPets();
  }

  async loadPets(): Promise<void> {
    this.loading.set(true);
    this.error.set('');
    try {
      this.pets.set(await firstValueFrom(this.api.list()));
    } catch (error: unknown) {
      this.error.set(apiErrorMessage(error));
    } finally {
      this.loading.set(false);
    }
  }

  onSearch(event: Event): void {
    this.searchQuery.set((event.target as HTMLInputElement).value);
  }

  onSpeciesChange(event: Event): void {
    this.speciesFilter.set((event.target as HTMLSelectElement).value);
  }

  clearFilters(): void {
    this.searchQuery.set('');
    this.speciesFilter.set('all');
  }

  readonly emoji = speciesEmoji;
  readonly label = speciesLabel;
  readonly tone = speciesTone;
}
