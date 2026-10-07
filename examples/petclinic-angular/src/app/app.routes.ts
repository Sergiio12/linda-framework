import { Routes } from '@angular/router';
import { PetDetailPage } from './features/pets/pet-detail.page';
import { PetFormPage } from './features/pets/pet-form.page';
import { PetListPage } from './features/pets/pet-list.page';
import { NotFoundPage } from './features/shared/not-found.page';

export const routes: Routes = [
  { path: '', pathMatch: 'full', redirectTo: 'pets' },
  { path: 'pets', component: PetListPage, title: 'Mascotas · Petclinic' },
  { path: 'pets/new', component: PetFormPage, title: 'Nueva mascota · Petclinic' },
  { path: 'pets/:id/edit', component: PetFormPage, title: 'Editar mascota · Petclinic' },
  { path: 'pets/:id', component: PetDetailPage, title: 'Ficha de mascota · Petclinic' },
  { path: '**', component: NotFoundPage, title: 'Página no encontrada · Petclinic' },
];
