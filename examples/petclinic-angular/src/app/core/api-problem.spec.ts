import { HttpErrorResponse } from '@angular/common/http';
import { apiErrorMessage, readApiProblem } from './api-problem';

describe('API Problem Details', () => {
  it('reads Linda validation violations without losing machine-readable fields', () => {
    const error = new HttpErrorResponse({
      status: 422,
      error: {
        type: 'about:blank',
        title: 'Unprocessable Content',
        status: 422,
        detail: 'La solicitud contiene errores de validación',
        errors: [{ field: 'name', code: 'required', message: 'es obligatorio' }],
      },
    });

    expect(readApiProblem(error)?.errors).toEqual([
      { field: 'name', code: 'required', message: 'es obligatorio' },
    ]);
    expect(apiErrorMessage(error)).toBe('La solicitud contiene errores de validación');
  });

  it('turns network failures into an actionable local development hint', () => {
    const error = new HttpErrorResponse({ status: 0, statusText: 'Unknown Error' });

    expect(apiErrorMessage(error)).toContain('puerto 8080');
  });
});
