import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { FormControl, FormGroup, ReactiveFormsModule, Validators } from '@angular/forms';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { apiErrorMessage, readApiProblem } from '../../core/api-problem';
import { NewPet } from '../../core/pet';
import { PetApiService } from '../../core/pet-api.service';

@Component({
  selector: 'app-pet-form-page',
  imports: [ReactiveFormsModule, RouterLink],
  templateUrl: './pet-form.page.html',
  styleUrl: './pet-form.page.scss',
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PetFormPage {
  private readonly api = inject(PetApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly router = inject(Router);

  readonly petId = signal<number | null>(null);
  readonly loading = signal(false);
  readonly ready = signal(false);
  readonly saving = signal(false);
  readonly error = signal('');
  readonly form = new FormGroup({
    name: new FormControl('', {
      nonNullable: true,
      validators: [Validators.required, Validators.pattern(/\S/), Validators.maxLength(80)],
    }),
    species: new FormControl('cat', {
      nonNullable: true,
      validators: [Validators.required, Validators.pattern(/\S/), Validators.maxLength(40)],
    }),
  });

  get isEditing(): boolean {
    return this.petId() !== null;
  }

  constructor() {
    const routeId = this.route.snapshot.paramMap.get('id');
    if (!routeId) {
      this.ready.set(true);
      return;
    }

    const id = Number(routeId);
    if (!Number.isSafeInteger(id) || id < 1) {
      this.error.set('El identificador de mascota no es válido.');
      return;
    }

    this.petId.set(id);
    void this.loadPet(id);
  }

  async loadPet(id: number): Promise<void> {
    this.loading.set(true);
    this.error.set('');
    try {
      const pet = await firstValueFrom(this.api.get(id));
      this.form.setValue({ name: pet.name, species: pet.species });
      this.ready.set(true);
    } catch (error: unknown) {
      this.error.set(apiErrorMessage(error));
    } finally {
      this.loading.set(false);
    }
  }

  fieldError(field: 'name' | 'species'): string | null {
    const control = this.form.controls[field];
    if (!control.touched) return null;
    if (control.hasError('server')) return control.getError('server') as string;
    if (control.hasError('required')) return 'Este campo es obligatorio.';
    if (control.hasError('pattern')) return 'Escribe al menos un carácter que no sea un espacio.';
    if (control.hasError('maxlength')) {
      return field === 'name'
        ? 'El nombre no puede superar los 80 caracteres.'
        : 'La especie no puede superar los 40 caracteres.';
    }
    return null;
  }

  async save(): Promise<void> {
    this.error.set('');
    if (!this.ready()) return;
    if (this.form.invalid) {
      this.form.markAllAsTouched();
      return;
    }

    const payload: NewPet = this.form.getRawValue();
    const id = this.petId();
    this.saving.set(true);
    try {
      const pet =
        id === null
          ? await firstValueFrom(this.api.create(payload))
          : await firstValueFrom(this.api.replace(id, payload));
      await this.router.navigate(['/pets', pet.id]);
    } catch (error: unknown) {
      this.applyApiError(error);
    } finally {
      this.saving.set(false);
    }
  }

  private applyApiError(error: unknown): void {
    this.error.set(apiErrorMessage(error));
    const problem = readApiProblem(error);
    for (const violation of problem?.errors ?? []) {
      if (violation.field !== 'name' && violation.field !== 'species') continue;
      const control = this.form.controls[violation.field];
      control.setErrors({ ...control.errors, server: violation.message });
      control.markAsTouched();
    }
  }

  cancel(): void {
    const id = this.petId();
    void this.router.navigate(id === null ? ['/pets'] : ['/pets', id]);
  }
}
