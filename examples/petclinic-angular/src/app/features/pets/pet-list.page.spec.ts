import { provideRouter } from '@angular/router';
import { TestBed } from '@angular/core/testing';
import { of } from 'rxjs';
import { PetApiService } from '../../core/pet-api.service';
import { PetListPage } from './pet-list.page';

describe('PetListPage', () => {
  const api = {
    list: vi.fn(() =>
      of([
        { id: 1, name: 'Milo', species: 'cat' },
        { id: 2, name: 'Luna', species: 'dog' },
      ]),
    ),
  };

  beforeEach(async () => {
    api.list.mockClear();
    await TestBed.configureTestingModule({
      imports: [PetListPage],
      providers: [provideRouter([]), { provide: PetApiService, useValue: api }],
    }).compileComponents();
  });

  it('loads and sorts the real API result into patient cards', async () => {
    const fixture = TestBed.createComponent(PetListPage);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    const cards = fixture.nativeElement.querySelectorAll('.pet-card') as NodeListOf<HTMLElement>;
    expect(api.list).toHaveBeenCalledOnce();
    expect(cards).toHaveLength(2);
    expect(cards[0].textContent).toContain('Luna');
    expect(cards[1].textContent).toContain('Milo');
  });

  it('filters cards by species and search input', async () => {
    const fixture = TestBed.createComponent(PetListPage);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    const select = fixture.nativeElement.querySelector('select') as HTMLSelectElement;
    select.value = 'dog';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    fixture.detectChanges();

    const search = fixture.nativeElement.querySelector('input[type="search"]') as HTMLInputElement;
    search.value = '2';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    const cards = fixture.nativeElement.querySelectorAll('.pet-card') as NodeListOf<HTMLElement>;
    expect(cards).toHaveLength(1);
    expect(cards[0].textContent).toContain('Luna');
  });
});
