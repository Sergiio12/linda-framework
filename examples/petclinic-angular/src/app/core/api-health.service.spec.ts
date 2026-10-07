import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { DestroyRef } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ApiHealthService } from './api-health.service';

describe('ApiHealthService', () => {
  let service: ApiHealthService;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    service = TestBed.inject(ApiHealthService);
    http = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    http.verify();
    vi.useRealTimers();
  });

  it('polls the same-origin health endpoint and reports an online API', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);

    const request = http.expectOne('/actuator/health');
    expect(request.request.method).toBe('GET');
    request.flush({ status: 'UP' });

    expect(service.state()).toBe('online');
  });

  it('marks a degraded response and treats network errors as offline', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http
      .expectOne('/actuator/health')
      .flush({}, { status: 503, statusText: 'Service Unavailable' });
    expect(service.state()).toBe('degraded');

    await vi.advanceTimersByTimeAsync(30_000);
    http.expectOne('/actuator/health').error(new ProgressEvent('error'));
    expect(service.state()).toBe('offline');
  });

  it('only treats HTTP 503 as degraded', async () => {
    vi.useFakeTimers();
    service.startPolling(TestBed.inject(DestroyRef));
    await vi.advanceTimersByTimeAsync(0);
    http
      .expectOne('/actuator/health')
      .flush({}, { status: 500, statusText: 'Internal Server Error' });

    expect(service.state()).toBe('offline');
    expect(service.state()).not.toBe('checking');
  });
});
