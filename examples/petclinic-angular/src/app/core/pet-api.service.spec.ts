import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { PetApiService } from './pet-api.service';

const API = '/api/v1/pets';

describe('PetApiService', () => {
  let api: PetApiService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    api = TestBed.inject(PetApiService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => http.verify());

  it('lists pets through the relative Linda API path', () => {
    const pets = [{ id: 7, name: 'Milo', species: 'cat' }];
    api.list().subscribe((result) => expect(result).toEqual(pets));

    const request = http.expectOne(API);
    expect(request.request.method).toBe('GET');
    request.flush(pets);
  });

  it('creates a pet and sends only the public request fields', () => {
    const input = { name: 'Luna', species: 'dog' };
    api.create(input).subscribe((result) => expect(result.id).toBe(8));

    const request = http.expectOne(API);
    expect(request.request.method).toBe('POST');
    expect(request.request.body).toEqual(input);
    request.flush({ id: 8, ...input });
  });

  it('uses the matching REST verbs for detail, update, patch, and delete', () => {
    api.get(12).subscribe();
    http
      .expectOne({ url: `${API}/12`, method: 'GET' })
      .flush({ id: 12, name: 'Milo', species: 'cat' });

    api.replace(12, { name: 'Milo II', species: 'cat' }).subscribe();
    http
      .expectOne({ url: `${API}/12`, method: 'PUT' })
      .flush({ id: 12, name: 'Milo II', species: 'cat' });

    api.patch(12, { name: 'Milo III' }).subscribe();
    http
      .expectOne({ url: `${API}/12`, method: 'PATCH' })
      .flush({ id: 12, name: 'Milo III', species: 'cat' });

    api.delete(12).subscribe();
    http.expectOne({ url: `${API}/12`, method: 'DELETE' }).flush(null);
  });
});
