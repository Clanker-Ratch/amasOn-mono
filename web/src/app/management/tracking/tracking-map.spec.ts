import { TestBed } from '@angular/core/testing';
import { Alert, AlertList, AlertsService } from '../alerts/alerts.service';
import { CANCELLATIONS_REFRESH_MS, TrackingMap } from './tracking-map';
import { TRACKING_CONFIG } from './tracking.service';

/** Minimal WebSocket the test drives by hand. */
class FakeSocket {
  static latest: FakeSocket;
  onopen?: () => void;
  onmessage?: (event: { data: string }) => void;
  onclose?: (event: { code: number }) => void;

  constructor() {
    FakeSocket.latest = this;
  }

  send() {}
  close() {}
}

function position(vehicle: string, lat: number, speed = 30) {
  return JSON.stringify({
    type: 'position',
    vehicle,
    lat,
    lon: -4.42,
    speed,
    timestamp: '2026-12-11T11:46:00+01:00',
  });
}

function deviation(vehicle: string, distance_m = 2350) {
  return JSON.stringify({
    type: 'deviation',
    vehicle,
    route_id: 7,
    distance_m,
    threshold_m: 2000,
    timestamp: '2026-12-11T11:48:00+01:00',
  });
}

function alert(id: number, type: string, message: string, is_read = false): Alert {
  return {
    id,
    type,
    entity: type === 'route_deviation' ? 'route' : 'shipment',
    entity_id: id,
    message,
    is_read,
    created_at: '2026-12-11T11:50:00+01:00',
  };
}

class FakeAlerts extends AlertsService {
  response: AlertList | Error = { unread: 0, alerts: [] };
  calls = 0;

  async list(): Promise<AlertList> {
    this.calls++;
    if (this.response instanceof Error) throw this.response;
    return this.response;
  }

  async markRead(): Promise<void> {}
}

describe('TrackingMap', () => {
  let alerts: FakeAlerts;

  beforeEach(() => {
    alerts = new FakeAlerts();
    vi.stubGlobal('WebSocket', FakeSocket);
    TestBed.configureTestingModule({
      providers: [
        { provide: AlertsService, useValue: alerts },
        {
          provide: TRACKING_CONFIG,
          useValue: { url: 'ws://test', token: () => 'dev', renew: async () => false },
        },
      ],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  async function render() {
    const fixture = TestBed.createComponent(TrackingMap);
    await fixture.whenStable();
    FakeSocket.latest.onopen!();
    return { fixture, element: fixture.nativeElement as HTMLElement };
  }

  async function receive(fixture: { whenStable(): Promise<unknown> }, data: string) {
    FakeSocket.latest.onmessage!({ data });
    await fixture.whenStable();
  }

  function labels(element: HTMLElement): string[] {
    return Array.from(element.querySelectorAll('.leaflet-tooltip')).map((t) => t.textContent!);
  }

  it('shows one marker per vehicle and moves it with each position', async () => {
    const { fixture, element } = await render();

    await receive(fixture, position('van-1', 36.72));
    await receive(fixture, position('van-2', 36.71));
    await receive(fixture, position('van-1', 36.73));

    expect(labels(element)).toEqual(['van-1', 'van-2']);
    expect(element.querySelectorAll('path.leaflet-interactive')).toHaveLength(2);
    expect(element.querySelector('[role=status]')!.textContent).toContain('Live · 2 vehicles');
  });

  it('never renders a vehicle id as HTML', async () => {
    const { fixture, element } = await render();

    await receive(fixture, position('<img src=x onerror=alert(1)>', 36.72));

    expect(element.querySelector('.leaflet-tooltip img')).toBeNull();
    expect(labels(element)).toEqual(['<img src=x onerror=alert(1)>']);
  });

  it('warns that positions may be old while reconnecting', async () => {
    const { fixture, element } = await render();

    FakeSocket.latest.onclose!({ code: 1006 });
    await fixture.whenStable();

    expect(element.querySelector('[role=status]')!.textContent).toContain('Reconnecting');
  });

  it('paints a vehicle red and lists the alarm when it leaves its route', async () => {
    const { fixture, element } = await render();

    await receive(fixture, position('van-1', 36.72));
    await receive(fixture, position('van-2', 36.71));
    await receive(fixture, deviation('van-2'));

    const deviated = element.querySelectorAll('path.leaflet-interactive.deviated');
    expect(deviated).toHaveLength(1);
    expect(deviated[0].getAttribute('stroke')).toBe('#b3261e');
    const items = Array.from(element.querySelectorAll('li.deviation')).map((li) => li.textContent);
    expect(items).toHaveLength(1);
    expect(items[0]).toContain('van-2 is 2.4 km off route 7 (limit 2.0 km)');
  });

  it('lists only the urgent cancellations among the alerts', async () => {
    alerts.response = {
      unread: 2,
      alerts: [
        alert(3, 'delivery_cancellation', 'Shipment 41 was cancelled while out for delivery'),
        alert(2, 'route_deviation', 'Vehicle van-2 is 2350 m off route 7'),
        alert(1, 'delivery_cancellation', 'Shipment 12 was cancelled while out for delivery', true),
      ],
    };
    const { fixture, element } = await render();
    await fixture.whenStable();

    const items = Array.from(element.querySelectorAll('li.cancellation'));
    expect(items.map((li) => li.textContent)).toEqual([
      expect.stringContaining('Shipment 41'),
      expect.stringContaining('Shipment 12'),
    ]);
    expect(items.map((li) => li.classList.contains('unread'))).toEqual([true, false]);
  });

  it('reads the cancellations again while the map is open', async () => {
    // Only the refresh timer: Angular's own scheduling keeps real timers.
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const { fixture, element } = await render();
    expect(alerts.calls).toBe(1);

    alerts.response = {
      unread: 1,
      alerts: [
        alert(5, 'delivery_cancellation', 'Shipment 77 was cancelled while out for delivery'),
      ],
    };
    await vi.advanceTimersByTimeAsync(CANCELLATIONS_REFRESH_MS);
    await fixture.whenStable();

    expect(alerts.calls).toBe(2);
    expect(element.querySelector('li.cancellation')!.textContent).toContain('Shipment 77');
  });

  it('warns when the cancellations cannot be loaded', async () => {
    alerts.response = new Error('offline');
    const { fixture, element } = await render();
    await fixture.whenStable();

    expect(element.querySelector('[role=alert]')!.textContent).toContain(
      'Could not load the cancellations',
    );
  });
});
