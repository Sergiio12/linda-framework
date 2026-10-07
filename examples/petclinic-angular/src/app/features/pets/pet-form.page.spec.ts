import { HttpErrorResponse } from '@angular/common/http';
import { TestBed } from '@angular/core/testing';
import { ActivatedRoute, provideRouter, Router } from '@angular/router';
import { of, throwError } from 'rxjs';
import { PetApiService } from '../../core/pet-api.service';
import { PetFormPage } from './pet-form.page';

describe('PetFormPage', () => {
  const api = {
    create: vi.fn(),
    get: vi.fn(),
    replace: vi.fn(),
  };
  const router = { navigate: vi.fn(() => Promise.resolve(true)) };

  beforeEach(async () => {
    api.create.mockReset();
    api.get.mockReset();
    api.replace.mockReset();
    router.navigate.mockClear();
    await TestBed.configureTestingModule({
      imports: [PetFormPage],
      providers: [
        provideRouter([]),
        {
          provide: ActivatedRoute,
          useValue: { snapshot: { paramMap: { get: () => null } } },
        },
        { provide: PetApiService, useValue: api },
        { provide: Router, useValue: router },
      ],
    }).compileComponents();
  });

  it('blocks an empty form and marks its fields for correction', async () => {
    const fixture = TestBed.createComponent(PetFormPage);
    const page = fixture.componentInstance;

    await page.save();

    expect(page.form.invalid).toBe(true);
    expect(page.form.controls.name.touched).toBe(true);
    expect(api.create).not.toHaveBeenCalled();
  });

  it('creates a pet with the public fields and navigates to its detail', async () => {
    api.create.mockReturnValue(of({ id: 8, name: 'Luna', species: 'dog' }));
    const page = TestBed.createComponent(PetFormPage).componentInstance;
    page.form.setValue({ name: 'Luna', species: 'dog' });

    await page.save();

    expect(api.create).toHaveBeenCalledWith({ name: 'Luna', species: 'dog' });
    expect(router.navigate).toHaveBeenCalledWith(['/pets', 8]);
  });

  it('maps RFC 9457 validation details onto the matching field', async () => {
    api.create.mockReturnValue(
      throwError(
        () =>
          new HttpErrorResponse({
            status: 422,
            error: {
              title: 'Unprocessable Content',
              detail: 'Corrige el nombre de la mascota.',
              errors: [{ field: 'name', code: 'length', message: 'No puede estar vacío.' }],
            },
          }),
      ),
    );
    const page = TestBed.createComponent(PetFormPage).componentInstance;
    page.form.setValue({ name: 'Luna', species: 'dog' });

    await page.save();

    expect(page.error()).toBe('Corrige el nombre de la mascota.');
    expect(page.fieldError('name')).toBe('No puede estar vacío.');
    expect(page.fieldError('species')).toBeNull();
  });
});
