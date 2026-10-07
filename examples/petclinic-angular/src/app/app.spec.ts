import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { computed, signal } from '@angular/core';
import { App } from './app';
import { ApiHealthService, ApiHealthState } from './core/api-health.service';

const applicationName = signal<string | null>('petclinic-rust');
const applicationVersion = signal<string | null>('0.1.0');
const requestCount = signal<number | null>(42);

const healthStub = {
  state: signal<ApiHealthState>('online'),
  applicationName,
  applicationVersion,
  requestCount,
  applicationLabel: computed(() => {
    const name = applicationName();
    const version = applicationVersion();
    if (name && version) return `${name} ${version}`;
    return name ?? version;
  }),
  startPolling: vi.fn(),
};

describe('App', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [App],
      providers: [provideRouter([]), { provide: ApiHealthService, useValue: healthStub }],
    }).compileComponents();
  });

  beforeEach(() => {
    applicationName.set('petclinic-rust');
    applicationVersion.set('0.1.0');
    requestCount.set(42);
  });

  it('renders the clinic shell and API status', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.brand-copy strong')?.textContent).toContain('petclinic');
    expect(html.querySelector('.api-indicator')?.textContent).toContain('API conectada');
  });

  it('shows the backend identity and request counter from the actuator', () => {
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.backend-stats')?.textContent).toContain('petclinic-rust 0.1.0');
    expect(html.querySelector('.backend-stats')?.textContent).toContain('42 peticiones');
  });

  it('omits the backend statistics until the actuator answers', () => {
    applicationName.set(null);
    applicationVersion.set(null);
    requestCount.set(null);
    const fixture = TestBed.createComponent(App);
    fixture.detectChanges();
    const html = fixture.nativeElement as HTMLElement;
    expect(html.querySelector('.backend-stats')).toBeNull();
  });
});
