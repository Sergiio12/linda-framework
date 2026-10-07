import { HttpClient } from '@angular/common/http';
import { inject, Injectable } from '@angular/core';
import { Observable } from 'rxjs';
import { environment } from '../../environments/environment';
import { NewPet, Pet, PetPatch } from './pet';

@Injectable({ providedIn: 'root' })
export class PetApiService {
  private readonly http = inject(HttpClient);
  private readonly apiBaseUrl = environment.apiBaseUrl.replace(/\/+$/, '');
  private readonly petsUrl = `${this.apiBaseUrl}/pets`;

  list(): Observable<Pet[]> {
    return this.http.get<Pet[]>(this.petsUrl);
  }

  get(id: number): Observable<Pet> {
    return this.http.get<Pet>(`${this.petsUrl}/${id}`);
  }

  create(pet: NewPet): Observable<Pet> {
    return this.http.post<Pet>(this.petsUrl, pet);
  }

  replace(id: number, pet: NewPet): Observable<Pet> {
    return this.http.put<Pet>(`${this.petsUrl}/${id}`, pet);
  }

  patch(id: number, changes: PetPatch): Observable<Pet> {
    return this.http.patch<Pet>(`${this.petsUrl}/${id}`, changes);
  }

  delete(id: number): Observable<void> {
    return this.http.delete<void>(`${this.petsUrl}/${id}`);
  }
}
