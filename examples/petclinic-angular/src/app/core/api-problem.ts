import { HttpErrorResponse } from '@angular/common/http';

export interface ApiViolation {
  field: string;
  code: string;
  message: string;
}

export interface ApiProblem {
  type?: string;
  title?: string;
  status?: number;
  detail?: string;
  instance?: string;
  errors?: ApiViolation[];
}

export function readApiProblem(error: unknown): ApiProblem | null {
  if (!(error instanceof HttpErrorResponse)) return null;

  const body: unknown = error.error;
  if (!body || typeof body !== 'object' || Array.isArray(body)) return null;

  const candidate = body as Record<string, unknown>;
  const errors = Array.isArray(candidate['errors'])
    ? candidate['errors'].filter(isApiViolation)
    : undefined;

  return {
    type: typeof candidate['type'] === 'string' ? candidate['type'] : undefined,
    title: typeof candidate['title'] === 'string' ? candidate['title'] : undefined,
    status: typeof candidate['status'] === 'number' ? candidate['status'] : error.status,
    detail: typeof candidate['detail'] === 'string' ? candidate['detail'] : undefined,
    instance: typeof candidate['instance'] === 'string' ? candidate['instance'] : undefined,
    errors,
  };
}

export function apiErrorMessage(error: unknown): string {
  const problem = readApiProblem(error);
  if (problem?.detail) return problem.detail;
  if (problem?.title) return problem.title;

  if (error instanceof HttpErrorResponse) {
    if (error.status === 0) {
      return 'No se pudo conectar con Petclinic. Comprueba que la API Linda esté ejecutándose en el puerto 8080.';
    }
    if (error.status === 404) return 'No encontramos esa mascota. Puede que se haya eliminado.';
    if (error.status === 422) return 'Revisa los datos del formulario e inténtalo de nuevo.';
  }

  return 'Ha ocurrido un error inesperado. Inténtalo de nuevo.';
}

function isApiViolation(value: unknown): value is ApiViolation {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const candidate = value as Record<string, unknown>;
  return (
    typeof candidate['field'] === 'string' &&
    typeof candidate['code'] === 'string' &&
    typeof candidate['message'] === 'string'
  );
}
