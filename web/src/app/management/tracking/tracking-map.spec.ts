import { TestBed } from '@angular/core/testing';
import { TrackingMap } from './tracking-map';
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

describe('TrackingMap', () => {
  beforeEach(() => {
    vi.stubGlobal('WebSocket', FakeSocket);
    TestBed.configureTestingModule({
      providers: [
        {
          provide: TRACKING_CONFIG,
          useValue: { url: 'ws://test', token: () => 'dev', renew: async () => false },
        },
      ],
    });
  });

  afterEach(() => vi.unstubAllGlobals());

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
});
