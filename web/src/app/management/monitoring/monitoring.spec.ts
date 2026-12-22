import { TestBed } from '@angular/core/testing';
import { ApiError } from '../../api/api-error';
import { Monitoring, MONITORING_REFRESH_MS } from './monitoring';
import { MonitoringService, MonitoringStatus } from './monitoring.service';

const HEALTHY: MonitoringStatus = {
  environment: 'dev',
  started_at: '2026-12-21T10:00:00+01:00',
  problems: [],
  services: [
    {
      name: 'api',
      health: 'up',
      since: '2026-12-21T10:00:00+01:00',
      checked_at: '2026-12-21T10:05:00+01:00',
      latency_ms: 12,
      failures: 0,
      reason: null,
    },
  ],
  broker: { configured: true, connected: true },
  events: {
    total: 3,
    by_type: [{ name: 'user.logged_in', count: 3, last_at: '2026-12-21T10:04:00+01:00' }],
    dead_letters: [],
  },
};

const BROKEN: MonitoringStatus = {
  ...HEALTHY,
  problems: ['api is down', '1 dead-letter message(s) on api-alerts.shipment.cancelled'],
  services: [{ ...HEALTHY.services[0], health: 'down', latency_ms: null, reason: 'not reachable' }],
  events: {
    ...HEALTHY.events,
    dead_letters: [{ name: 'api-alerts.shipment.cancelled', count: 1, last_at: null }],
  },
};

describe('Monitoring', () => {
  let next: () => Promise<MonitoringStatus>;
  let calls: number;

  beforeEach(() => {
    vi.useFakeTimers();
    calls = 0;
    next = async () => HEALTHY;
    TestBed.configureTestingModule({
      providers: [
        {
          provide: MonitoringService,
          useValue: {
            status: () => {
              calls++;
              return next();
            },
          },
        },
      ],
    });
  });

  afterEach(() => vi.useRealTimers());

  async function render() {
    const fixture = TestBed.createComponent(Monitoring);
    await vi.advanceTimersByTimeAsync(0);
    fixture.detectChanges();
    return fixture;
  }

  it('shows that everything works, with each service and event', async () => {
    const fixture = await render();
    const text = fixture.nativeElement.textContent as string;

    expect(text).toContain('Everything is working.');
    expect(text).toMatch(/broker\s+connected/);
    expect(text).toContain('12 ms');
    expect(text).toContain('Events (3)');
    expect(text).toContain('user.logged_in');
    expect(fixture.nativeElement.querySelector('.health.up')).not.toBeNull();
  });

  it('lists the problems and the dead letters', async () => {
    next = async () => BROKEN;
    const fixture = await render();
    const problems = Array.from(
      fixture.nativeElement.querySelectorAll('.problems li') as NodeListOf<HTMLElement>,
    ).map((item) => item.textContent!.trim());

    expect(problems).toEqual(BROKEN.problems);
    expect(fixture.nativeElement.querySelector('.health.down')).not.toBeNull();
    expect(fixture.nativeElement.textContent).toContain('not reachable');
    expect(fixture.nativeElement.querySelector('.dead-letters')!.textContent).toContain(
      'api-alerts.shipment.cancelled',
    );
  });

  it('refreshes on its own and stops when left', async () => {
    const fixture = await render();
    next = async () => BROKEN;
    await vi.advanceTimersByTimeAsync(MONITORING_REFRESH_MS);
    fixture.detectChanges();
    expect(calls).toBe(2);
    expect(fixture.nativeElement.textContent).toContain('api is down');

    fixture.destroy();
    await vi.advanceTimersByTimeAsync(MONITORING_REFRESH_MS * 2);
    expect(calls).toBe(2);
  });

  it('keeps the last status and says when it cannot be read', async () => {
    const fixture = await render();
    next = async () => {
      throw new ApiError(503, 'MONITORING_UNAVAILABLE', 'the monitoring service is not available');
    };
    await vi.advanceTimersByTimeAsync(MONITORING_REFRESH_MS);
    fixture.detectChanges();

    expect(fixture.nativeElement.querySelector('[role="alert"]').textContent).toContain(
      'the monitoring service is not available',
    );
    expect(fixture.nativeElement.textContent).toContain('user.logged_in');
  });
});
