import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { signal } from '@angular/core';
import { App } from './app';
import { ApiHealthService, ApiHealthState } from './core/api-health.service';

const healthStub = {
  state: signal<ApiHealthState>('online'),
  startPolling: vi.fn(),
};

describe('App', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [App],
      providers: [provideRouter([]), { provide: ApiHealthService, useValue: healthStub }],
    }).compileComponents();
  });

  it('renders the clinic shell and API status', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.brand-copy strong')?.textContent).toContain('petclinic');
    expect(html.querySelector('.api-indicator')?.textContent).toContain('API conectada');
  });
});
